/**
 * Reconnecting after a lost link, as the shimmer-logandstream library plans it through its C ABI
 * (`reconnect_*`, bindings/HOST.md, reconnecting): when to try again, when a try has run too long,
 * when to give up, and what to send once the link is back.
 *
 * `Reconnector` is the library's state machine on the host's clock: no I/O and no timers of its
 * own. `autoReconnect` runs one over timers, for a host that wants no more than to supply the try.
 * Both reconnect to the device the host already has (by the platform's id over BLE, by the same
 * serial port over Bluetooth Classic), so no try asks the user to choose the device again.
 */

import { check, type Core, type Handle } from "./core.ts";
import type { LogAndStream } from "./library.ts";
import { monotonicMs, type DeviceStatus } from "./types.ts";

/** When to try reconnecting, and when to stop. Times in milliseconds; what is left out is the
 * library's default (`DEFAULT_RECONNECT_POLICY`). */
export interface ReconnectPolicy {
  /** The wait before the first try: a device that has just dropped the link takes a moment to
   * advertise again (BLE) or to accept a new RFCOMM link. */
  initialDelayMs?: number;
  /** The wait before the second try. */
  retryDelayMs?: number;
  /** How much longer each later wait is than the one before; 1 keeps them equal. */
  backoffFactor?: number;
  /** The longest wait between tries. */
  maxDelayMs?: number;
  /** How long one try may take before it is abandoned. */
  attemptTimeoutMs?: number;
  /** After abandoning a try, how long to wait for it to be reported over before the next is due. */
  settleMs?: number;
  /** Stop after this many tries; none or 0: until cancelled. */
  maxAttempts?: number;
  /** Stop once the next try would start later than this after the link was lost; none or 0: no
   * limit. */
  maxDurationMs?: number;
}

/** The library's default: tries at 1 s, then 2, 4, 8 and every 15 s after that, each allowed 30 s,
 * until cancelled (`SHIMMER_RECONNECT_DEFAULT_*`). */
export const DEFAULT_RECONNECT_POLICY = {
  initialDelayMs: 1000,
  retryDelayMs: 2000,
  backoffFactor: 2,
  maxDelayMs: 15000,
  attemptTimeoutMs: 30000,
  settleMs: 5000,
} as const;

/** Why a try was abandoned. */
export type AbandonReason = "timeout" | "cancelled";

/** How a reconnect ended. */
export type ReconnectOutcome = "connected" | "cancelled" | "gaveUp";

/** What the host does next. */
export type ReconnectStep =
  /** Open a new link to the same device and run the handshake, then `attemptSucceeded` or
   * `attemptFailed`. */
  | { kind: "start"; attempt: number }
  /** Stop this try and release what it holds (for BLE, disconnect the device, which ends a connect
   * that is still pending), then report it over with `attemptFailed`. */
  | { kind: "abandon"; attempt: number; reason: AbandonReason }
  /** This try failed. `nextDelayMs` is the wait until the next; null when giving up. */
  | { kind: "failed"; attempt: number; timedOut: boolean; nextDelayMs: number | null }
  /** This try, already abandoned, connected anyway: close that link. */
  | { kind: "closeLateLink"; attempt: number }
  /** The reconnect is over. */
  | { kind: "finished"; outcome: ReconnectOutcome };

/** What to send once reconnected. */
export type StreamResume = "none" | "startStreaming" | "startStreamingAndLogging";

/** What the device was doing for the host when the link was lost. */
export interface ActivityAtDrop {
  streaming: boolean;
  /** Logging to its SD card. A Verisense has none in this sense: false. */
  sdLogging: boolean;
}

const STEP_START = 1;
const STEP_ABANDON = 2;
const STEP_FAILED = 3;
const STEP_CLOSE_LATE_LINK = 4;
const STEP_FINISHED = 5;

const OUTCOMES: readonly ReconnectOutcome[] = ["connected", "cancelled", "gaveUp"];

const flag = (v: boolean | null | undefined): number => (v === null || v === undefined ? -1 : v ? 1 : 0);

/**
 * What to send to a Shimmer3 or Shimmer3R, once reconnected, to put back what was running when the
 * link was lost. The firmware stops the stream when the link drops and leaves an SD log running, so:
 * nothing if it was not streaming or still is; a stream start if it was streaming (and logging, and
 * still is, or the status does not say); a stream and log start if the log ended with the link.
 * Only a stream is put back: a log running on its own goes on without the link, and one that ended
 * is not restarted. Pass the status read after the handshake, or null if there is none.
 */
export function planStreamResume(
  core: Core | LogAndStream,
  before: ActivityAtDrop,
  after: Pick<DeviceStatus, "streaming" | "sdLogging"> | { streaming?: boolean | null; sdLogging?: boolean | null } | null,
): StreamResume {
  const c = "core" in core ? core.core : core;
  const code = c.reconnectPlanResume(flag(before.streaming), flag(before.sdLogging), flag(after?.streaming), flag(after?.sdLogging));
  check(code, "reconnect plan");
  return code === 0 ? "none" : code === 1 ? "startStreaming" : "startStreamingAndLogging";
}

/**
 * One reconnect, from the lost link to its outcome, as the library plans it. Created when the link
 * is lost: its first try is due `initialDelayMs` later. The host passes its monotonic time
 * (milliseconds) to every call, calls `tick` when `nextDeadline` is due, and acts on the steps each
 * call returns, in order. A report about a try that is not the current one is ignored, except that
 * an abandoned try connecting anyway is answered with `closeLateLink`. Made by
 * `LogAndStream.reconnector()`. Close it when done.
 */
export class Reconnector {
  private readonly core: Core;
  private r: Handle;

  /** @internal Use `LogAndStream.reconnector()`. */
  constructor(core: Core, nowMs: number, policy: ReconnectPolicy = {}) {
    for (const [name, value] of Object.entries(policy)) {
      if (value !== undefined && !Number.isFinite(value)) throw new RangeError(`${name} of ${value} is not a number`);
      if (value !== undefined && value < 0) throw new RangeError(`${name} of ${value} is negative`);
    }
    for (const name of ["maxAttempts"] as const) {
      const value = policy[name];
      if (value !== undefined && !Number.isInteger(value)) throw new RangeError(`${name} of ${value} is not a whole number`);
    }
    const d = DEFAULT_RECONNECT_POLICY;
    this.core = core;
    this.r = core.reconnectNew(
      Math.round(nowMs),
      Math.round(policy.initialDelayMs ?? d.initialDelayMs),
      Math.round(policy.retryDelayMs ?? d.retryDelayMs),
      policy.backoffFactor ?? d.backoffFactor,
      Math.round(policy.maxDelayMs ?? d.maxDelayMs),
      Math.round(policy.attemptTimeoutMs ?? d.attemptTimeoutMs),
      Math.round(policy.settleMs ?? d.settleMs),
      policy.maxAttempts ?? 0,
      Math.round(policy.maxDurationMs ?? 0),
    );
  }

  /** The deadline has come: starts a try that is due, abandons one that overran, or moves on from an
   * abandoned try that never reported back. */
  tick(nowMs: number = monotonicMs()): ReconnectStep[] {
    return this.call(this.core.reconnectTick(this.handle(), Math.round(nowMs)));
  }

  /** Try `attempt` connected and its handshake is done. */
  attemptSucceeded(attempt: number, nowMs: number = monotonicMs()): ReconnectStep[] {
    return this.call(this.core.reconnectAttemptSucceeded(this.handle(), attempt, Math.round(nowMs)));
  }

  /** Try `attempt` failed, or an abandoned try has unwound. */
  attemptFailed(attempt: number, nowMs: number = monotonicMs()): ReconnectStep[] {
    return this.call(this.core.reconnectAttemptFailed(this.handle(), attempt, Math.round(nowMs)));
  }

  /** Stops now. A try in progress is abandoned, and the host releases it. */
  cancel(): ReconnectStep[] {
    return this.call(this.core.reconnectCancel(this.handle()));
  }

  /** When to `tick`, on the monotonic clock; null once it has ended. */
  get nextDeadline(): number | null {
    const d = this.core.reconnectNextDeadline(this.handle());
    return d < 0 ? null : d;
  }

  /** Tries started so far. */
  get attempts(): number {
    return this.core.reconnectAttempts(this.handle());
  }

  /** How it ended; null while it is active. */
  get outcome(): ReconnectOutcome | null {
    const o = this.core.reconnectOutcome(this.handle());
    return o < 0 ? null : (OUTCOMES[o] ?? null);
  }

  /** Frees the core's reconnect. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.r) {
      this.core.reconnectFree(this.r);
      this.r = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  private handle(): Handle {
    if (!this.r) throw new Error("this Reconnector is closed");
    return this.r;
  }

  private call(code: number): ReconnectStep[] {
    check(code, "Reconnector");
    const core = this.core;
    const r = this.r;
    const steps: ReconnectStep[] = [];
    for (let kind = core.reconnectNextStep(r); kind !== 0; kind = core.reconnectNextStep(r)) {
      const attempt = core.reconnectStepAttempt(r);
      const stepCode = core.reconnectStepCode(r);
      if (kind === STEP_START) steps.push({ kind: "start", attempt });
      else if (kind === STEP_ABANDON) steps.push({ kind: "abandon", attempt, reason: stepCode === 0 ? "timeout" : "cancelled" });
      else if (kind === STEP_FAILED) {
        const delay = core.reconnectStepDelayMs(r);
        steps.push({ kind: "failed", attempt, timedOut: stepCode === 1, nextDelayMs: delay < 0 ? null : delay });
      } else if (kind === STEP_CLOSE_LATE_LINK) steps.push({ kind: "closeLateLink", attempt });
      else if (kind === STEP_FINISHED) steps.push({ kind: "finished", outcome: OUTCOMES[stepCode] ?? "gaveUp" });
    }
    return steps;
  }
}

/** What an automatic reconnect did, once it ended. */
export interface ReconnectResult {
  outcome: ReconnectOutcome;
  /** Tries started. */
  attempts: number;
  /** From the drop to the end. */
  elapsedMs: number;
  /** The last try's error, if the last try failed. */
  lastError?: unknown;
}

/** What the host supplies to `autoReconnect`. */
export interface AutoReconnectOptions {
  /** One try: opens a new link to the same device, runs the handshake, and resolves; or rejects. */
  attempt(info: { attempt: number }): Promise<void>;
  /** Releases a try the reconnect has given up on (a timeout, or Cancel); for BLE, disconnect the
   * device. `late`: the try connected after it was given up on, and its link is to be closed. */
  abandon?(info: { attempt: number; reason: AbandonReason; late: boolean }): void;
  /** A try failed: `error` is why, null for a try abandoned; `nextDelayMs` null when giving up. */
  onAttemptFailed?(info: { attempt: number; error: unknown; timedOut: boolean; nextDelayMs: number | null }): void;
  policy?: ReconnectPolicy;
}

/** A reconnect under way. */
export interface AutoReconnect {
  /** Stops it: a try in progress is abandoned. Resolves `done` as cancelled. */
  cancel(): void;
  /** Resolves with how it ended; never rejects. */
  readonly done: Promise<ReconnectResult>;
}

/**
 * Runs the library's reconnect over timers: made when the link is lost, it waits, calls
 * `options.attempt` for each try the library starts, and reports how it ended, until the host
 * connects, cancels, or the policy gives up.
 */
export function autoReconnect(lib: LogAndStream, options: AutoReconnectOptions): AutoReconnect {
  const startedMs = monotonicMs();
  const reconnector = lib.reconnector(options.policy ?? {}, startedMs);
  const errors = new Map<number, unknown>();
  let lastError: unknown;
  let timer: ReturnType<typeof setTimeout> | null = null;
  let finish!: (r: ReconnectResult) => void;
  const done = new Promise<ReconnectResult>((resolve) => (finish = resolve));
  let ended = false;

  const act = (steps: ReconnectStep[]): void => {
    for (const step of steps) {
      if (step.kind === "start") {
        const attempt = step.attempt;
        options.attempt({ attempt }).then(
          () => {
            if (!ended) act(reconnector.attemptSucceeded(attempt));
            else options.abandon?.({ attempt, reason: "cancelled", late: true });
          },
          (error: unknown) => {
            errors.set(attempt, error);
            if (!ended) act(reconnector.attemptFailed(attempt));
          },
        );
      } else if (step.kind === "abandon") {
        options.abandon?.({ attempt: step.attempt, reason: step.reason, late: false });
      } else if (step.kind === "failed") {
        const error = step.timedOut ? null : (errors.get(step.attempt) ?? null);
        if (!step.timedOut) lastError = error;
        options.onAttemptFailed?.({ attempt: step.attempt, error, timedOut: step.timedOut, nextDelayMs: step.nextDelayMs });
      } else if (step.kind === "closeLateLink") {
        options.abandon?.({ attempt: step.attempt, reason: "timeout", late: true });
      } else if (step.kind === "finished") {
        ended = true;
        if (timer !== null) clearTimeout(timer);
        const result: ReconnectResult = {
          outcome: step.outcome,
          attempts: reconnector.attempts,
          elapsedMs: monotonicMs() - startedMs,
          ...(lastError !== undefined ? { lastError } : {}),
        };
        reconnector.close();
        finish(result);
        return;
      }
    }
    schedule();
  };

  const schedule = (): void => {
    if (timer !== null) clearTimeout(timer);
    timer = null;
    if (ended) return;
    const deadline = reconnector.nextDeadline;
    if (deadline === null) return;
    timer = setTimeout(() => {
      timer = null;
      if (!ended) act(reconnector.tick());
    }, Math.max(0, deadline - monotonicMs()));
  };

  schedule();
  return {
    cancel: () => {
      if (!ended) act(reconnector.cancel());
    },
    done,
  };
}
