/**
 * Reconnecting after a lost link (C ABI 33), as the library decides it: when each try starts, when
 * one that overran is given up, when to stop; and what to send once the link is back. No I/O and no
 * timers, as everywhere in the core. `ReconnectingSession` runs it over a `ShimmerSession`
 * (bindings/HOST.md, the session's reconnect).
 *
 *     const r = lib.reconnector(monotonicMs());      // the link was lost now
 *     r.tick(monotonicMs());                         // at r.nextDeadline: [{ kind: "start", attempt: 1 }]
 *     r.attemptSucceeded(1, monotonicMs());          // [{ kind: "finished", outcome: "connected" }]
 *     r.close();
 */

import {
  check,
  RECONNECT_ABANDONED_CANCELLED,
  RECONNECT_ABANDONED_TIMEOUT,
  RECONNECT_ACTION_ABANDON_ATTEMPT,
  RECONNECT_ACTION_ATTEMPT_FAILED,
  RECONNECT_ACTION_CLOSE_LATE_LINK,
  RECONNECT_ACTION_FINISHED,
  RECONNECT_ACTION_NONE,
  RECONNECT_ACTION_START_ATTEMPT,
  RECONNECT_OUTCOME_CANCELLED,
  RECONNECT_OUTCOME_CONNECTED,
  RECONNECT_OUTCOME_GAVE_UP,
  STREAM_RESUME_NONE,
  STREAM_RESUME_START_STREAMING,
  STREAM_RESUME_START_STREAMING_AND_LOGGING,
  type Core,
  type Handle,
} from "./core.ts";
import type { LogAndStream } from "./library.ts";

/**
 * When to try, and when to stop, in milliseconds. What is not given is the library's default: the
 * first try 1 s after the loss, then 2, 4, 8 and at most 15 s apart, each allowed 30 s, 5 s for an
 * abandoned try to unwind, until cancelled. The library replaces what it cannot use: a factor that
 * is not finite or is below 1, or a try timeout of 0, takes the default's.
 */
export interface ReconnectPolicy {
  /** Before the first try. */
  initialDelayMs?: number;
  /** Before the second try; each later wait is the one before times `backoffFactor`. */
  retryDelayMs?: number;
  backoffFactor?: number;
  /** The longest wait between tries. */
  maxDelayMs?: number;
  /** How long one try may take before it is abandoned. */
  attemptTimeoutMs?: number;
  /** After abandoning a try, how long it is given to unwind before the next is due. */
  settleMs?: number;
  /** Stop after this many tries; null, or 0, for no limit. */
  maxAttempts?: number | null;
  /** Stop once the next try would start later than this after the loss; null, or 0, for no limit. */
  maxDurationMs?: number | null;
}

/** The library's own policy (`ReconnectPolicy::default`): what `lib.reconnector()` uses unless given
 * another. */
export const DEFAULT_RECONNECT_POLICY: Readonly<Required<ReconnectPolicy>> = Object.freeze({
  initialDelayMs: 1000,
  retryDelayMs: 2000,
  backoffFactor: 2,
  maxDelayMs: 15000,
  attemptTimeoutMs: 30000,
  settleMs: 5000,
  maxAttempts: null,
  maxDurationMs: null,
});

/** Why a try was abandoned: it overran its time, or the reconnect was cancelled. */
export type ReconnectAbandonReason = "timeout" | "cancelled";

/** How a reconnect ended. */
export type ReconnectOutcome = "connected" | "cancelled" | "gaveUp";

/** What the host does next, in order. */
export type ReconnectAction =
  /** Start try `attempt`: open a new link to the same device and run the handshake, then report
   * `attemptSucceeded` or `attemptFailed` with this attempt. */
  | { readonly kind: "start"; readonly attempt: number }
  /** Stop try `attempt` and release what it holds (its link closed, which ends a connect still
   * pending); report it with `attemptFailed` once it has unwound. */
  | { readonly kind: "abandon"; readonly attempt: number; readonly reason: ReconnectAbandonReason }
  /** Try `attempt` failed: `timedOut` if it was abandoned for overrunning; the next try comes
   * `nextDelayMs` later, or never (null: the reconnect gives up, and `finished` follows). */
  | { readonly kind: "failed"; readonly attempt: number; readonly timedOut: boolean; readonly nextDelayMs: number | null }
  /** Try `attempt`, abandoned, connected anyway: close that link. */
  | { readonly kind: "closeLate"; readonly attempt: number }
  /** The reconnect is over. */
  | { readonly kind: "finished"; readonly outcome: ReconnectOutcome };

/** What the device was doing for the host when the link was lost. */
export interface ActivityAtDrop {
  /** Streaming to this host. */
  readonly streaming: boolean;
  /** Logging to its SD card, as its last status said. */
  readonly sdLogging: boolean;
}

/** What the status read once the link is back says; null or left out for what it does not. */
export interface StatusAfter {
  readonly streaming?: boolean | null;
  readonly sdLogging?: boolean | null;
}

/** What to send once the link is back: nothing, a stream start, or a start of streaming and logging
 * together. */
export type StreamResume = "none" | "startStreaming" | "startStreamingAndLogging";

const wholeMs = (value: number, what: string): number => {
  if (!Number.isInteger(value) || value < 0) throw new RangeError(`a reconnect's ${what} is a whole number of ms, not ${value}`);
  return value;
};

/** A limit as the C ABI takes it: -1 for none. */
const limit = (value: number | null | undefined, what: string): number =>
  value === null || value === undefined ? -1 : wholeMs(value, what);

const ABANDON_REASONS: Record<number, ReconnectAbandonReason> = {
  [RECONNECT_ABANDONED_TIMEOUT]: "timeout",
  [RECONNECT_ABANDONED_CANCELLED]: "cancelled",
};

const OUTCOMES: Record<number, ReconnectOutcome> = {
  [RECONNECT_OUTCOME_CONNECTED]: "connected",
  [RECONNECT_OUTCOME_CANCELLED]: "cancelled",
  [RECONNECT_OUTCOME_GAVE_UP]: "gaveUp",
};

/**
 * One reconnect, from the lost link to its outcome, as the library runs it (C ABI 33,
 * `reconnector_*`). Made when the link is lost (`LogAndStream.reconnector()`); its first try is due
 * at `nextDeadline`. The host passes its monotonic time to every call, calls `tick` when
 * `nextDeadline` is due, reports how each try it started ended, and carries out the actions each
 * call returns, in order. A report about a try that is not the current one is ignored, but for one
 * abandoned that connected anyway, which is answered with `closeLate`. Close it when done.
 */
export class Reconnector {
  private readonly core: Core;
  private r: Handle;

  /** @internal Use `LogAndStream.reconnector()`. */
  constructor(core: Core, nowMs: number, policy?: ReconnectPolicy) {
    this.core = core;
    if (policy === undefined) {
      this.r = core.reconnectorNew(wholeMs(nowMs, "time"));
    } else {
      const p = { ...DEFAULT_RECONNECT_POLICY, ...policy };
      this.r = core.reconnectorNewWithPolicy(
        wholeMs(p.initialDelayMs, "initial delay"),
        wholeMs(p.retryDelayMs, "retry delay"),
        p.backoffFactor,
        wholeMs(p.maxDelayMs, "longest delay"),
        wholeMs(p.attemptTimeoutMs, "try timeout"),
        wholeMs(p.settleMs, "settle time"),
        limit(p.maxAttempts, "limit on tries"),
        limit(p.maxDurationMs, "limit on time"),
        wholeMs(nowMs, "time"),
      );
    }
    if (!this.r) throw new Error("the shimmer-logandstream library could not make a reconnector");
  }

  /** The monotonic time has reached `nextDeadline`: a try due starts, one that overran is abandoned,
   * one abandoned that never reported back is counted failed. */
  tick(nowMs: number): ReconnectAction[] {
    return this.call(this.core.reconnectorTick(this.handle(), wholeMs(nowMs, "time")));
  }

  /** Try `attempt` connected, and its handshake is done. */
  attemptSucceeded(attempt: number, nowMs: number): ReconnectAction[] {
    return this.call(this.core.reconnectorAttemptSucceeded(this.handle(), attempt, wholeMs(nowMs, "time")));
  }

  /** Try `attempt` failed, or, once abandoned, has unwound. */
  attemptFailed(attempt: number, nowMs: number): ReconnectAction[] {
    return this.call(this.core.reconnectorAttemptFailed(this.handle(), attempt, wholeMs(nowMs, "time")));
  }

  /** Stops reconnecting: a try under way is abandoned, and the reconnect ends cancelled. */
  cancel(): ReconnectAction[] {
    return this.call(this.core.reconnectorCancel(this.handle()));
  }

  /** When to `tick`, on the monotonic clock; null when nothing is due (a try under way that has not
   * overrun, or the reconnect over). */
  get nextDeadline(): number | null {
    const d = this.core.reconnectorNextDeadline(this.handle());
    return d < 0 ? null : d;
  }

  /** Frees the core's reconnector. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.r) {
      this.core.reconnectorFree(this.r);
      this.r = 0;
    }
  }

  private handle(): Handle {
    if (!this.r) throw new Error("this Reconnector is closed");
    return this.r;
  }

  private call(code: number): ReconnectAction[] {
    check(code, "Reconnector");
    const core = this.core;
    const r = this.r;
    const actions: ReconnectAction[] = [];
    for (let kind = core.reconnectorNextAction(r); kind !== RECONNECT_ACTION_NONE; kind = core.reconnectorNextAction(r)) {
      const values = core.reconnectorActionValues(r);
      const attempt = values[0] ?? NaN;
      const detail = values[1] ?? NaN;
      const delay = values[2] ?? -1;
      if (kind === RECONNECT_ACTION_START_ATTEMPT) actions.push({ kind: "start", attempt });
      else if (kind === RECONNECT_ACTION_ABANDON_ATTEMPT) {
        const reason = ABANDON_REASONS[detail];
        if (!reason) throw new Error(`unknown reason ${detail} for an abandoned try from the shimmer-logandstream library`);
        actions.push({ kind: "abandon", attempt, reason });
      } else if (kind === RECONNECT_ACTION_ATTEMPT_FAILED) {
        actions.push({ kind: "failed", attempt, timedOut: detail === 1, nextDelayMs: delay < 0 ? null : delay });
      } else if (kind === RECONNECT_ACTION_CLOSE_LATE_LINK) actions.push({ kind: "closeLate", attempt });
      else if (kind === RECONNECT_ACTION_FINISHED) {
        const outcome = OUTCOMES[detail];
        if (!outcome) throw new Error(`unknown reconnect outcome ${detail} from the shimmer-logandstream library`);
        actions.push({ kind: "finished", outcome });
      } else {
        throw new Error(`unknown reconnect action ${kind} from the shimmer-logandstream library`);
      }
    }
    return actions;
  }
}

const RESUMES: Record<number, StreamResume> = {
  [STREAM_RESUME_NONE]: "none",
  [STREAM_RESUME_START_STREAMING]: "startStreaming",
  [STREAM_RESUME_START_STREAMING_AND_LOGGING]: "startStreamingAndLogging",
};

/**
 * What to send to a Shimmer3 or Shimmer3R once reconnected, to put back what was running when the
 * link was lost (C ABI 33, `plan_stream_resume`; also `LogAndStream.planStreamResume`). The
 * firmware stops the stream on a lost link and leaves an SD log running (log-and-stream-common
 * `Comms/shimmer_bt_uart.c`, `Sensing/shimmer_sensing.c`), so a stream comes back as a stream, and
 * as stream and log only when the status read after the reconnect says the log ended too. With no
 * status (`after` null) it never starts a second log; a log running on its own is left alone.
 */
export function planStreamResume(lib: LogAndStream | Core, before: ActivityAtDrop, after: StatusAfter | null): StreamResume {
  const core = "core" in lib ? lib.core : lib;
  const known = (v: boolean | null | undefined): number => (v === null || v === undefined ? -1 : v ? 1 : 0);
  const code = core.planStreamResume(
    before.streaming ? 1 : 0,
    before.sdLogging ? 1 : 0,
    after === null ? -1 : known(after.streaming),
    after === null ? -1 : known(after.sdLogging),
  );
  const resume = RESUMES[code];
  if (!resume) throw new Error(`unknown stream resume ${code} from the shimmer-logandstream library`);
  return resume;
}
