/** A Verisense on one link, and whether a host tries its connection again, by the
 * shimmer-logandstream library through its C ABI. */

import { check, type Core, type Handle } from "./core.ts";
import { monotonicMs, type State } from "./types.ts";
import type { VerisenseFields } from "./verisense.ts";

/** The retries a host makes after a connection's first attempt, by default. */
export const VERISENSE_CONNECT_RETRIES = 2;

/** A request's end, as `VerisenseSessionEvent` "result" names it (SHIMMER_VERISENSE_SESSION_). */
export const VerisenseSessionRequest = {
  START_STREAMING: 0,
  STOP_STREAMING: 1,
  WRITE_OPERATIONAL_CONFIG: 2,
} as const;
export type VerisenseSessionRequest = (typeof VerisenseSessionRequest)[keyof typeof VerisenseSessionRequest];

/** Why a session failed, an "error" event's cause (SHIMMER_VERISENSE_CAUSE_), which
 * `VerisenseConnectRetry.failed` weighs. */
export const VerisenseCause = {
  /** A reply did not come in its time. */
  TIMEOUT: 0,
  LINK_LOST: 1,
  /** A reply of another property than the request's. */
  UNEXPECTED_REPLY: 2,
  /** An answer the session cannot go on from, or a call out of place. */
  REFUSED: 3,
} as const;
export type VerisenseCause = (typeof VerisenseCause)[keyof typeof VerisenseCause];

/** A write to make, with response (a stream's stop: acknowledged at the ATT layer) or without. */
export interface VerisenseWrite {
  readonly bytes: Uint8Array<ArrayBuffer>;
  readonly withResponse: boolean;
}

/** What a session tells the host, in order. */
export type VerisenseSessionEvent =
  /** DISCONNECTED, CONNECTING (the bootstrap), READY, STREAMING, TRANSFERRING (the logged data's
   * transfer) or FAILED. */
  | { readonly type: "state"; readonly state: State }
  /** The bootstrap read both configurations: the production one's fields, as
   * `VerisenseMessages.parsePayload` reads one, and the operational one's bytes; null where erased,
   * as on a unit never provisioned. */
  | {
      readonly type: "ready";
      readonly production: VerisenseFields | null;
      readonly operational: Uint8Array<ArrayBuffer> | null;
    }
  /** A request's end. */
  | {
      readonly type: "result";
      readonly request: VerisenseSessionRequest;
      readonly complete: boolean;
      readonly message: string;
    }
  /** A stream payload, as the device sent it, to decode with a `VerisenseDataStream`. */
  | { readonly type: "stream"; readonly payload: Uint8Array<ArrayBuffer> }
  /** A data response taken in the transfer: its index, and its whole payload. */
  | { readonly type: "syncData"; readonly index: number; readonly payload: Uint8Array<ArrayBuffer> }
  /** The transfer's end. */
  | { readonly type: "syncResult"; readonly complete: boolean; readonly payloads: number; readonly message: string }
  | { readonly type: "discarded"; readonly message: string }
  /** The session cannot go on: FAILED follows. */
  | { readonly type: "error"; readonly cause: VerisenseCause; readonly message: string };

/** What one call produced: the writes to make, in order, then the events. */
export interface VerisenseSessionOutput {
  readonly writes: readonly VerisenseWrite[];
  readonly events: readonly VerisenseSessionEvent[];
}

const EVENT_STATE_CHANGED = 1;
const EVENT_ERROR = 4;
const EVENT_DISCARDED = 5;
const EVENT_READY = 21;
const EVENT_RESULT = 22;
const EVENT_STREAM = 23;
const EVENT_SYNC_DATA = 24;
const EVENT_SYNC_RESULT = 25;

/**
 * A Verisense on one BLE link (or a USB serial port), as the library runs it: its bootstrap (the
 * production configuration read, then the operational one), streaming, the operational
 * configuration's write (with the firmware's comms interlock and the Bluetooth-off guard), and the
 * logged data's transfer, each data response checked by its CRC. Made by
 * `LogAndStream.verisenseSession()`.
 *
 * Driven as `LogAndStreamProtocol` is, on the monotonic clock alone: the host calls `connect()` once
 * the link is open, passes every notification to `receive()`, calls `tick()` when `nextDeadline` is
 * due, makes each of `writes` in order (with response where it says so), and calls `linkLost()`
 * when the link goes. A call out of place fails the session. Times default to now.
 *
 * One object serves one link; close it when done (or `using` it).
 */
export class VerisenseSession {
  private readonly core: Core;
  private s: Handle;

  /** @internal Use `LogAndStream.verisenseSession()`. */
  constructor(core: Core) {
    this.core = core;
    this.s = core.verisenseSessionNew();
  }

  /** The link is open: the bootstrap. */
  connect(t = monotonicMs()): VerisenseSessionOutput {
    return this.call(this.core.verisenseSessionConnect(this.handle(), t));
  }

  /** Bytes from the link, in order, in chunks of any size. */
  receive(data: Uint8Array, t = monotonicMs()): VerisenseSessionOutput {
    return this.call(this.core.verisenseSessionReceive(this.handle(), data, t));
  }

  /** The deadline has come. */
  tick(t = monotonicMs()): VerisenseSessionOutput {
    return this.call(this.core.verisenseSessionTick(this.handle(), t));
  }

  /** The link went, not at the session's asking: a request under way ends, not complete. */
  linkLost(t = monotonicMs()): VerisenseSessionOutput {
    return this.call(this.core.verisenseSessionLinkLost(this.handle(), t));
  }

  /** Starts the stream, from READY: its ACK makes it STREAMING. */
  startStreaming(t = monotonicMs()): VerisenseSessionOutput {
    return this.call(this.core.verisenseSessionStartStreaming(this.handle(), t));
  }

  /** Stops the stream: written with response, and READY at once, its ACK not waited for. */
  stopStreaming(t = monotonicMs()): VerisenseSessionOutput {
    return this.call(this.core.verisenseSessionStopStreaming(this.handle(), t));
  }

  /** Writes an operational configuration (`VerisenseOperationalConfig.bytes`), from READY: the comms
   * interlock and the Bluetooth-off guard applied to its bytes first, the result's message naming
   * what they changed. */
  writeOperationalConfig(config: Uint8Array, t = monotonicMs()): VerisenseSessionOutput {
    return this.call(this.core.verisenseSessionWriteOperationalConfig(this.handle(), config, t));
  }

  /** Transfers the logged data, from READY: each data response handed over as it passes its CRC. */
  sync(t = monotonicMs()): VerisenseSessionOutput {
    return this.call(this.core.verisenseSessionSync(this.handle(), t));
  }

  get state(): State {
    const code = this.core.verisenseSessionState(this.handle());
    check(code, "VerisenseSession");
    return code as State;
  }

  /** When to `tick`, on the monotonic clock; null for no deadline. */
  get nextDeadline(): number | null {
    const d = this.core.verisenseSessionNextDeadline(this.handle());
    return d < 0 ? null : d;
  }

  /** The production configuration the device reported, as named fields; null before the bootstrap
   * has read it, or where it is erased. */
  get production(): VerisenseFields | null {
    const core = this.core;
    const s = this.handle();
    const n = core.verisenseSessionProductionFieldCount(s);
    if (n === 0) return null;
    const fields: Record<string, number | string> = {};
    for (let i = 0; i < n; i++) {
      const key = core.verisenseSessionProductionFieldKey(s, i) ?? "";
      fields[key] = core.verisenseSessionProductionFieldText(s, i) ?? core.verisenseSessionProductionFieldNumber(s, i);
    }
    return fields;
  }

  /** The operational configuration as last read or written; null before, or where it is erased. */
  get operational(): Uint8Array<ArrayBuffer> | null {
    return this.core.verisenseSessionOperational(this.handle());
  }

  /** Frees the core's session. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.s) {
      this.core.verisenseSessionFree(this.s);
      this.s = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  private handle(): Handle {
    if (!this.s) throw new Error("this VerisenseSession is closed");
    return this.s;
  }

  private call(code: number): VerisenseSessionOutput {
    check(code, "VerisenseSession");
    const core = this.core;
    const s = this.s;
    const writes: VerisenseWrite[] = [];
    for (let w = core.verisenseSessionNextWrite(s); w !== null; w = core.verisenseSessionNextWrite(s)) {
      writes.push({ bytes: w, withResponse: core.verisenseSessionWriteWithResponse(s) === 1 });
    }
    const events: VerisenseSessionEvent[] = [];
    for (let kind = core.verisenseSessionNextEvent(s); kind !== 0; kind = core.verisenseSessionNextEvent(s)) {
      const values = core.verisenseSessionEventValues(s);
      const v = (i: number): number => values[i] ?? NaN;
      const message = (): string => core.verisenseSessionEventText(s) ?? "";
      const bytes = (): Uint8Array<ArrayBuffer> => core.verisenseSessionEventBytes(s) ?? new Uint8Array(0);
      if (kind === EVENT_STATE_CHANGED) {
        events.push({ type: "state", state: core.verisenseSessionEventState(s) as State });
      } else if (kind === EVENT_READY) {
        events.push({ type: "ready", production: this.production, operational: this.operational });
      } else if (kind === EVENT_RESULT) {
        events.push({
          type: "result",
          request: v(0) as VerisenseSessionRequest,
          complete: v(1) === 1,
          message: message(),
        });
      } else if (kind === EVENT_STREAM) events.push({ type: "stream", payload: bytes() });
      else if (kind === EVENT_SYNC_DATA) events.push({ type: "syncData", index: v(0), payload: bytes() });
      else if (kind === EVENT_SYNC_RESULT) {
        events.push({ type: "syncResult", complete: v(0) === 1, payloads: v(1), message: message() });
      } else if (kind === EVENT_DISCARDED) events.push({ type: "discarded", message: message() });
      else if (kind === EVENT_ERROR) events.push({ type: "error", cause: v(0) as VerisenseCause, message: message() });
      else throw new Error(`unknown Verisense session event ${kind} from the shimmer-logandstream library`);
    }
    return { writes, events };
  }
}

/** What to do after a connection's attempt failed. */
export type VerisenseRetry =
  /** Try again: the retry about to be made (from 1), and why ("request-timeout",
   * "gatt-disconnected" or "unexpected-response-property"). */
  | { readonly kind: "again"; readonly retry: number; readonly reason: string }
  /** The host's own disconnect came while the attempt ran: no more. */
  | { readonly kind: "cancelled" }
  /** Not worth another, or none left. */
  | { readonly kind: "giveUp" };

/**
 * Whether a host tries a Verisense connection again, across the sessions of its attempts: after a
 * timeout, a link lost or an unexpected reply during the bootstrap, as many times as `retries`
 * says; never once the host itself has disconnected while an attempt ran. Made by
 * `LogAndStream.verisenseConnectRetry()`. Close it when done.
 */
export class VerisenseConnectRetry {
  private readonly core: Core;
  private r: Handle;

  /** @internal Use `LogAndStream.verisenseConnectRetry()`. */
  constructor(core: Core, retries = VERISENSE_CONNECT_RETRIES) {
    if (!Number.isInteger(retries) || retries < 0) throw new RangeError(`${retries} retries is not a whole number`);
    this.core = core;
    this.r = core.verisenseConnectRetryNew(retries);
  }

  /** A fresh round of attempts: what came before, a cancel among it, is forgotten. */
  begin(): void {
    check(this.core.verisenseConnectRetryBegin(this.handle()), "VerisenseConnectRetry");
  }

  /** The host disconnected: the attempt under way is the last. */
  cancel(): void {
    check(this.core.verisenseConnectRetryCancel(this.handle()), "VerisenseConnectRetry");
  }

  /** The attempt failed: the session's "error" cause, or null for any other failure (the link did
   * not open, Bluetooth is off). */
  failed(cause: VerisenseCause | null): VerisenseRetry {
    const r = this.handle();
    const code = this.core.verisenseConnectRetryFailed(r, cause ?? -1);
    check(code, "VerisenseConnectRetry");
    if (code === 1) {
      const reason = this.core.verisenseConnectRetryReason(r) ?? "";
      return { kind: "again", retry: this.core.verisenseConnectRetryAgain(r), reason };
    }
    return code === 2 ? { kind: "cancelled" } : { kind: "giveUp" };
  }

  /** Frees the core's retries. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.r) {
      this.core.verisenseConnectRetryFree(this.r);
      this.r = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  private handle(): Handle {
    if (!this.r) throw new Error("this VerisenseConnectRetry is closed");
    return this.r;
  }
}
