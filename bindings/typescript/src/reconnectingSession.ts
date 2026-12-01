/**
 * A session that reconnects after a lost link, as bindings/HOST.md's reconnect section describes:
 * a `ShimmerSession` at a time, each on a new link from the host's factory, the tries timed by the
 * library's `Reconnector` (C ABI 33), and what was running put back as `planStreamResume` says.
 *
 *     const rs = new ReconnectingSession(lib, () => new SerialLink(port), {
 *       onSample: (values) => ...,
 *       onReconnecting: (attempt) => show(`reconnecting, try ${attempt}`),
 *       onReconnected: ({ resume }) => show(`back; ${resume}`),
 *       onGaveUp: (why) => show(why),
 *     });
 *     await rs.start();                     // the first link and its handshake; no reconnect if it fails
 *     await rs.session!.startStreaming();   // the session of the moment: null while reconnecting
 *     rs.cancelReconnect();                 // stops a reconnect under way
 *     await rs.close();                     // never reconnects after this
 *
 * Over BLE, give it `bleLinkFactory(device)` (the package's `/web`): each try waits until no module
 * update holds the device, then opens a new `BleLink` to it, with no chooser.
 */

import type { LogAndStream } from "./library.ts";
import type { Link } from "./link.ts";
import {
  planStreamResume,
  type ActivityAtDrop,
  type ReconnectAction,
  type ReconnectOutcome,
  type ReconnectPolicy,
  type Reconnector,
  type StatusAfter,
  type StreamResume,
} from "./reconnect.ts";
import { ShimmerSession, type SessionOptions } from "./session.ts";
import { EventType, State, monotonicMs, type Event } from "./types.ts";

const message = (e: unknown): string => (e instanceof Error ? e.message : String(e));

/** A new link to the same device, for each try: over BLE the platform's id for it, over Classic the
 * same serial port, with no picker. May wait first (`bleLinkFactory` waits for a module update). */
export type LinkFactory = () => Link | Promise<Link>;

/** The monotonic clock and timers the reconnect runs on: the platform's unless a test gives its own.
 * The sessions themselves always run on the platform's. */
export interface ReconnectClock {
  /** Milliseconds on a clock that never jumps. */
  now(): number;
  setTimeout(run: () => void, ms: number): unknown;
  clearTimeout(timer: unknown): void;
}

const PLATFORM_CLOCK: ReconnectClock = {
  now: monotonicMs,
  setTimeout: (run, ms) => setTimeout(run, ms),
  clearTimeout: (timer) => clearTimeout(timer as ReturnType<typeof setTimeout>),
};

/** What `onReconnected` is told. */
export interface Reconnected {
  /** The new session, READY or streaming again. */
  readonly session: ShimmerSession;
  /** The try that connected, from 1. */
  readonly attempt: number;
  /** What was running when the link was lost. */
  readonly before: ActivityAtDrop;
  /** What was sent to put it back. */
  readonly resume: StreamResume;
  /** Why that start failed, the session going on READY; null when it did not. */
  readonly resumeError: Error | null;
}

export interface ReconnectingSessionOptions extends Omit<SessionOptions, "onEnded"> {
  /** The tries' policy; the library's default if not given (`DEFAULT_RECONNECT_POLICY`). */
  policy?: ReconnectPolicy;
  /** Put back what was running once reconnected (`planStreamResume`); true if not given. */
  resume?: boolean;
  /** The link was lost: a reconnect starts, unless `enabled` is false. */
  onDisconnected?: (reason: string) => void;
  /** Each try, as it starts. */
  onReconnecting?: (attempt: number) => void;
  /** A try failed: `error` says why. */
  onAttemptFailed?: (attempt: number, error: string) => void;
  /** Connected again, and what was running put back (or why not). */
  onReconnected?: (reconnected: Reconnected) => void;
  /** The reconnect ran out of tries or time (the policy's limits); `onEnded` follows. */
  onGaveUp?: (reason: string) => void;
  /** It is over without `close()` or `cancelReconnect()`: the reconnect gave up, or the link was
   * lost while `enabled` was false. */
  onEnded?: (reason: string) => void;
  /** The reconnect's clock and timers, for a test; the platform's if not given. */
  clock?: ReconnectClock;
}

/** One try: its session once made, and whether it was abandoned. */
interface Try {
  readonly attempt: number;
  session: ShimmerSession | null;
  abandoned: boolean;
}

/**
 * One device, kept connected across lost links: a `ShimmerSession` on a link from `makeLink`, and
 * after a loss (the session ends without `close()`) a new link and a new session, tried as the
 * library's `Reconnector` says, until one connects, the policy gives up, or the app cancels. Once
 * back, the status is read and the stream put back as `planStreamResume` says: the firmware stops a
 * stream on a lost link and leaves an SD log running (log-and-stream-common
 * `Comms/shimmer_bt_uart.c`, `Sensing/shimmer_sensing.c`). Samples sent while the link was down are
 * lost; only an SD log has them. Whether it was logging is the last status the session had, read or
 * pushed: read the status after starting a log for a reconnect to know of it.
 */
export class ReconnectingSession {
  /** Whether a lost link is reconnected. Set it false before a loss the app causes on purpose (a
   * reboot, the Bluetooth module's update): that loss then ends it, as a `ShimmerSession`'s would. */
  enabled = true;

  private readonly lib: LogAndStream;
  private readonly makeLink: LinkFactory;
  private readonly options: ReconnectingSessionOptions;
  private readonly clock: ReconnectClock;
  private current: ShimmerSession | null = null;
  /** Why each session ended without close(), for one that ends before it is taken on. */
  private readonly endedWith = new WeakMap<ShimmerSession, string>();
  /** The current session is streaming, or starting to: what a loss puts back. */
  private streaming = false;
  private reconnector: Reconnector | null = null;
  private readonly tries = new Map<number, Try>();
  /** The try that connected, while the reconnect it ends is told. */
  private connected: Try | null = null;
  private before: ActivityAtDrop = { streaming: false, sdLogging: false };
  private lastError = "";
  private attempts = 0;
  private timer: unknown = undefined;
  private started = false;
  private closed = false;
  private endedReason: string | null = null;

  constructor(lib: LogAndStream, makeLink: LinkFactory, options: ReconnectingSessionOptions = {}) {
    this.lib = lib;
    this.makeLink = makeLink;
    this.options = options;
    this.clock = options.clock ?? PLATFORM_CLOCK;
  }

  /** The session of the moment: null before `start`, while reconnecting, and once over. */
  get session(): ShimmerSession | null {
    return this.current;
  }

  /** A reconnect is under way. */
  get reconnecting(): boolean {
    return this.reconnector !== null;
  }

  /** Why it is over, if it is: the reconnect gave up or was cancelled, a loss while not `enabled`,
   * or `close()`. */
  get ended(): string | null {
    return this.endedReason;
  }

  /**
   * Opens the first link and runs its handshake, as `ShimmerSession.start` does. A first link that
   * does not open, or a handshake that fails, rejects: only a loss after this is reconnected.
   */
  async start(): Promise<void> {
    if (this.closed) throw new Error("the session is closed");
    if (this.started) throw new Error("the session is started already");
    this.started = true;
    const session = new ShimmerSession(this.lib, await this.makeLink(), this.sessionOptions());
    try {
      await session.start();
    } catch (e) {
      await session.close();
      throw e;
    }
    if (this.closed) {
      await session.close();
      throw new Error("the session was closed while it started");
    }
    this.take(session);
  }

  /** Stops a reconnect under way: a try in progress is abandoned and its link closed, and it is
   * over. Nothing if none is under way. */
  cancelReconnect(): void {
    const r = this.reconnector;
    if (r) this.drive(r, r.cancel());
  }

  /** Ends it: a reconnect under way is cancelled, the session closed, and nothing is reconnected
   * after. Closing again does nothing. */
  async close(): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    this.cancelReconnect();
    this.endedReason ??= "the session was closed";
    const session = this.current;
    this.current = null;
    await session?.close();
  }

  // --- Internals -------------------------------------------------------------------------------

  /** Each session's options: the app's, with the session's events tracked and its end taken here. */
  private sessionOptions(): SessionOptions {
    const o = this.options;
    return {
      ...o,
      onEvent: (e, s) => {
        this.track(e, s);
        o.onEvent?.(e, s);
      },
      onEnded: (reason, s) => {
        this.endedWith.set(s, reason);
        if (s === this.current) this.lost(reason, s);
      },
    };
  }

  /** Whether the current session is streaming, from its states; not those its end brings. */
  private track(e: Event, s: ShimmerSession): void {
    if (s !== this.current || e.type !== EventType.STATE_CHANGED) return;
    if (e.state === State.DISCONNECTED || e.state === State.FAILED) return;
    this.streaming = e.state === State.STREAMING || e.state === State.STARTING;
  }

  /** `session` is READY: it is the session of the moment, unless it ended on the way. */
  private take(session: ShimmerSession): boolean {
    this.current = session;
    const ended = this.endedWith.get(session);
    if (ended !== undefined) {
      this.lost(ended, session);
      return false;
    }
    return true;
  }

  /** The current session ended without close(): reconnect, unless not enabled. */
  private lost(reason: string, session: ShimmerSession): void {
    if (this.closed || session !== this.current) return;
    this.current = null;
    this.before = { streaming: this.streaming, sdLogging: session.status?.sdLogging ?? false };
    this.options.onDisconnected?.(reason);
    if (!this.enabled) {
      this.end(reason);
      return;
    }
    this.lastError = reason;
    this.attempts = 0;
    this.reconnector = this.lib.reconnector(this.now(), this.options.policy);
    this.schedule();
  }

  /** Carries out what the reconnector said, in order, then waits for its next deadline. */
  private drive(r: Reconnector, actions: ReconnectAction[]): void {
    if (r !== this.reconnector) return;
    for (const a of actions) {
      switch (a.kind) {
        case "start":
          this.startTry(r, a.attempt);
          break;
        case "abandon":
          this.release(a.attempt);
          break;
        case "closeLate":
          this.release(a.attempt);
          this.tries.delete(a.attempt);
          break;
        case "failed":
          if (a.timedOut) this.lastError = `try ${a.attempt} took too long, and was abandoned`;
          this.options.onAttemptFailed?.(a.attempt, this.lastError);
          break;
        case "finished":
          this.finished(r, a.outcome);
          return;
      }
    }
    this.schedule();
  }

  /** Try `attempt`: a new link, a new session, its handshake; then reported to `r`. */
  private startTry(r: Reconnector, attempt: number): void {
    const t: Try = { attempt, session: null, abandoned: false };
    this.tries.set(attempt, t);
    this.attempts = Math.max(this.attempts, attempt);
    this.options.onReconnecting?.(attempt);
    const run = async (): Promise<ShimmerSession> => {
      const session = new ShimmerSession(this.lib, await this.makeLink(), this.sessionOptions());
      t.session = session;
      if (t.abandoned) throw new Error("the try was abandoned");
      await session.start();
      return session;
    };
    run().then(
      (session) => {
        if (r !== this.reconnector || this.closed) {
          // The reconnect is over: nothing will take this link.
          void session.close();
          return;
        }
        this.connected = t;
        this.drive(r, r.attemptSucceeded(attempt, this.now()));
        this.connected = null;
      },
      (e: unknown) => {
        void t.session?.close();
        if (this.tries.get(attempt) === t) this.tries.delete(attempt);
        if (r !== this.reconnector) return;
        this.lastError = message(e);
        this.drive(r, r.attemptFailed(attempt, this.now()));
      },
    );
  }

  /** Abandons try `attempt`, or closes its link that connected late: its session closed, which
   * ends a connect still pending; the try's end then reports it. */
  private release(attempt: number): void {
    const t = this.tries.get(attempt);
    if (!t) return;
    t.abandoned = true;
    void t.session?.close();
  }

  /** The reconnect is over: connected, cancelled or given up. */
  private finished(r: Reconnector, outcome: ReconnectOutcome): void {
    this.clock.clearTimeout(this.timer);
    this.timer = undefined;
    r.close();
    this.reconnector = null;
    const winner = outcome === "connected" ? this.connected : null;
    for (const t of this.tries.values()) {
      if (t === winner) continue;
      t.abandoned = true;
      void t.session?.close();
    }
    this.tries.clear();
    if (winner?.session) {
      void this.resume(winner.session, winner.attempt);
    } else if (outcome === "gaveUp") {
      const n = this.attempts;
      const reason = `gave up reconnecting after ${n} ${n === 1 ? "try" : "tries"}: ${this.lastError}`;
      this.options.onGaveUp?.(reason);
      this.end(reason);
    } else if (!this.closed) {
      this.endedReason = "the reconnect was cancelled";
    }
  }

  /** Takes on the session that connected, reads its status and puts back what was running. */
  private async resume(session: ShimmerSession, attempt: number): Promise<void> {
    const before = this.before;
    this.streaming = before.streaming;
    if (!this.take(session)) return;
    let resume: StreamResume = "none";
    let resumeError: Error | null = null;
    if (this.options.resume !== false && before.streaming) {
      // The status now; else the one the handshake read, which is from after the loss too; else
      // none, and the plan never starts a second log on a guess.
      let status = session.status;
      try {
        status = await session.readStatus();
      } catch {
        // Kept as the handshake left it.
      }
      const after: StatusAfter | null = status && { streaming: status.streaming, sdLogging: status.sdLogging };
      if (session !== this.current) return;
      resume = planStreamResume(this.lib, before, after);
      try {
        if (resume === "startStreaming") await session.startStreaming();
        else if (resume === "startStreamingAndLogging") await session.startStreamingAndLogging();
      } catch (e) {
        resumeError = e instanceof Error ? e : new Error(String(e));
      }
    }
    // Lost again on the way: the next reconnect is under way, and this one is not told.
    if (session !== this.current) return;
    this.options.onReconnected?.({ session, attempt, before, resume, resumeError });
  }

  /** It is over without close(). */
  private end(reason: string): void {
    if (this.closed) return;
    this.endedReason = reason;
    this.options.onEnded?.(reason);
  }

  private schedule(): void {
    this.clock.clearTimeout(this.timer);
    this.timer = undefined;
    const r = this.reconnector;
    const deadline = r?.nextDeadline ?? null;
    if (!r || deadline === null) return;
    this.timer = this.clock.setTimeout(() => {
      this.timer = undefined;
      if (r === this.reconnector) this.drive(r, r.tick(this.now()));
    }, Math.max(0, deadline - this.now()));
  }

  private now(): number {
    return Math.floor(this.clock.now());
  }
}
