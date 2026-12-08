/**
 * A reconnect run over timers, for a host that makes its own tries: the library's `Reconnector`
 * (C ABI 33) decides when each try starts, when one that overran is given up and when to stop, and
 * this waits, calls the host's `attempt` for each try, and reports how it ended. A host whose try is
 * a plain `ShimmerSession` on a new link uses `ReconnectingSession`, which does the tries too; this
 * is for one whose connect is its own (an app's connect sequence, with its screens).
 *
 *     const run = startAutoReconnect(lib, {
 *       attempt: ({ attempt }) => connectAgain(),                  // rejects if the try failed
 *       abandon: ({ attempt, reason, late }) => release(attempt),  // overran, cancelled, or came late
 *       onAttemptFailed: ({ attempt, nextDelayMs }) => show(attempt, nextDelayMs),
 *     });
 *     run.cancel();                              // stops it
 *     const { outcome } = await run.done;        // "connected", "cancelled" or "gaveUp"; never rejects
 */

import type { LogAndStream } from "./library.ts";
import type { ReconnectAbandonReason, ReconnectAction, ReconnectOutcome, ReconnectPolicy } from "./reconnect.ts";
import type { ReconnectClock } from "./reconnectingSession.ts";
import { monotonicMs } from "./types.ts";

export interface AutoReconnectOptions {
  /** One try, from 1: resolves once connected, rejects with why it failed. */
  attempt: (info: { readonly attempt: number }) => Promise<void>;
  /** Release try `attempt`: it overran its time or the reconnect was cancelled (`late` false: stop
   * it, which should make its `attempt` reject), or it connected after it was given up on or after
   * the reconnect ended (`late` true: close what it opened). */
  abandon?: (info: { readonly attempt: number; readonly reason: ReconnectAbandonReason; readonly late: boolean }) => void;
  /** A try failed: `error` is what `attempt` rejected with (null for one that overran); the next
   * comes `nextDelayMs` later, or never (null). */
  onAttemptFailed?: (info: {
    readonly attempt: number;
    readonly error: unknown;
    readonly timedOut: boolean;
    readonly nextDelayMs: number | null;
  }) => void;
  /** The tries' policy; the library's default in what it leaves out (`DEFAULT_RECONNECT_POLICY`). */
  policy?: ReconnectPolicy;
  /** The clock and timers, for a test; the platform's if not given. */
  clock?: ReconnectClock;
}

/** How a reconnect ended. */
export interface AutoReconnectResult {
  readonly outcome: ReconnectOutcome;
  /** The tries started. */
  readonly attempts: number;
  /** From the loss to the end. */
  readonly elapsedMs: number;
  /** What the last try that failed rejected with; undefined if none did. */
  readonly lastError: unknown;
}

/** A reconnect under way. */
export interface AutoReconnect {
  /** Stops it: the try under way is abandoned, and `done` resolves with "cancelled". */
  cancel(): void;
  /** How it ended; it never rejects. */
  readonly done: Promise<AutoReconnectResult>;
}

const PLATFORM_CLOCK: ReconnectClock = {
  now: monotonicMs,
  setTimeout: (run, ms) => setTimeout(run, ms),
  clearTimeout: (timer) => clearTimeout(timer as ReturnType<typeof setTimeout>),
};

/**
 * Starts a reconnect for a link lost now: the first try comes after the policy's first wait. It ends
 * when a try connects, `cancel()` is called, or the policy gives up.
 */
export function startAutoReconnect(lib: LogAndStream, options: AutoReconnectOptions): AutoReconnect {
  const clock = options.clock ?? PLATFORM_CLOCK;
  const startedMs = clock.now();
  const reconnector = lib.reconnector(startedMs, options.policy ?? {});
  const errors = new Map<number, unknown>();
  let attempts = 0;
  let lastError: unknown;
  let timer: unknown = null;
  let ended = false;
  let finish: (result: AutoReconnectResult) => void = () => {};
  const done = new Promise<AutoReconnectResult>((resolve) => (finish = resolve));

  const schedule = (): void => {
    if (timer !== null) clock.clearTimeout(timer);
    timer = null;
    if (ended) return;
    const deadline = reconnector.nextDeadline;
    if (deadline === null) return;
    timer = clock.setTimeout(
      () => {
        timer = null;
        if (!ended) act(reconnector.tick(clock.now()));
      },
      Math.max(0, deadline - clock.now()),
    );
  };

  const act = (actions: readonly ReconnectAction[]): void => {
    for (const a of actions) {
      if (a.kind === "start") {
        const attempt = a.attempt;
        attempts = Math.max(attempts, attempt);
        let started: Promise<void>;
        try {
          started = options.attempt({ attempt });
        } catch (error) {
          started = Promise.reject(error);
        }
        started.then(
          () => {
            if (!ended) act(reconnector.attemptSucceeded(attempt, clock.now()));
            else options.abandon?.({ attempt, reason: "cancelled", late: true });
          },
          (error: unknown) => {
            errors.set(attempt, error);
            if (!ended) act(reconnector.attemptFailed(attempt, clock.now()));
          },
        );
      } else if (a.kind === "abandon") {
        options.abandon?.({ attempt: a.attempt, reason: a.reason, late: false });
      } else if (a.kind === "failed") {
        const error = a.timedOut ? null : (errors.get(a.attempt) ?? null);
        if (!a.timedOut) lastError = error;
        options.onAttemptFailed?.({ attempt: a.attempt, error, timedOut: a.timedOut, nextDelayMs: a.nextDelayMs });
      } else if (a.kind === "closeLate") {
        options.abandon?.({ attempt: a.attempt, reason: "timeout", late: true });
      } else {
        ended = true;
        if (timer !== null) clock.clearTimeout(timer);
        timer = null;
        const result = { outcome: a.outcome, attempts, elapsedMs: clock.now() - startedMs, lastError };
        reconnector.close();
        finish(result);
        return;
      }
    }
    schedule();
  };

  schedule();
  return {
    cancel: () => {
      if (!ended) act(reconnector.cancel());
    },
    done,
  };
}
