/**
 * A Verisense connected and run over a `Link`, as bindings/HOST.md's Verisense link says: the link's
 * bytes to `VerisenseSession.receive`, its writes to the link in order (a stream's stop with
 * response), `tick` at its deadlines, and the link's loss reported. Each request resolves with its
 * result, as `SpanSession`'s do.
 *
 *     const device = await requestVerisense();                              // the browser's chooser
 *     const verisense = new VerisenseConnection(lib, () => new VerisenseBleLink(device));
 *     const { production } = await verisense.connect();                     // both configurations read
 *     const { payload } = await verisense.query(VerisenseQuery.STATUS2);
 *     console.log(production?.verisense_id, payload?.fields.battery_level_millivolts);
 *     await verisense.close();
 *
 * **Connecting.** Each attempt is a new link, which the host's function makes, and
 * `VerisenseConnectRetry` says whether to make another. A device that asks to pair answers nothing
 * until the person has accepted, or typed its PIN, which can take far longer than a request waits;
 * and a link dropped then takes the computer's pairing prompt with it. So on a BLE link that is still
 * up when a request goes unanswered, the connection keeps the link and asks again over it, for
 * `pairingMs` in all, before it counts the attempt as failed.
 *
 * It does not reconnect once connected: a link lost then is `onEnded`, and a new connection is a new
 * `VerisenseConnection`.
 */

import { callHost } from "../hostHandler.ts";
import type { HostCore } from "../library.ts";
import type { Link } from "../link.ts";
import { State, monotonicMs, nameOf, type FieldRecord } from "../types.ts";
import { VerisenseMessages, VerisensePayloadKind, VerisenseRequest, type VerisensePayload } from "./messages.ts";
import {
  VERISENSE_REPORT_QUIET_MS,
  VerisenseCause,
  VerisenseConnectRetry,
  VerisenseLink,
  VerisenseQuery,
  VerisenseSession,
  type VerisenseDebugCommand,
  type VerisenseHardwareTest,
  type VerisenseSessionEvent,
  type VerisenseSessionOutput,
  type VerisenseWrite,
} from "./session.ts";

/** How long a connection asks again over a BLE link that is up while the device answers nothing, as
 * it does until it has paired: the time a person has to accept, or to type a PIN. */
export const VERISENSE_PAIRING_MS = 45_000;

/** Between two tries over the same link: a late reply to the first is passed over in it. */
const SAME_LINK_PAUSE_MS = 100;
/** Between one attempt's link closed and the next's made. */
const SETTLE_MS = 250;
/** How long the link may take a write once connected: longer than a request waits for its reply, so
 * that only a link that has stopped taking writes reaches it. */
const WRITE_MS = 5000;
/** How long `close()` waits for the last writes to go, and then for the link to close. */
const CLOSE_MS = 2000;

const CLOSED = "the connection was closed";

/** A session's event of one type. */
type EventOf<T extends VerisenseSessionEvent["type"]> = Extract<VerisenseSessionEvent, { type: T }>;

/** The events that end a request. */
type ResultType = "result" | "syncResult" | "operationResult" | "queryResult";

/** What connecting read: the session's "ready" event's own (null for one erased, as on a unit never
 * provisioned). */
export type VerisenseReady = Omit<EventOf<"ready">, "type">;

/** How a request ended. */
export interface VerisenseReply<R extends VerisenseSessionEvent = VerisenseSessionEvent> {
  /** Whether it completed, and what happened, or why not. */
  readonly result: R;
  /** The events that came while it was under way, in order: a "calibration", a "ppgLedTestFailed", a
   * "debugReply", a "factoryTestReport", a "throughput". Not the parts that go to `onEvent` as they
   * come, which can be many: stream payloads, the transfer's data, the report's text and an upload's
   * progress. */
  readonly events: readonly VerisenseSessionEvent[];
}

/** How a query ended, its reply read as named fields. */
export interface VerisenseQueryReply extends VerisenseReply<EventOf<"queryResult">> {
  /** The reply's fields; null for a clock set, and for a query not complete. */
  readonly payload: VerisensePayload | null;
}

/** Why a connection is trying again. */
export type VerisenseConnectionRetry =
  /** The link is up and the device answers nothing: it may be waiting to pair, so ask the person to
   * look for the computer's prompt. Said once for each link; the connection keeps asking over it. */
  | { readonly kind: "pairing"; readonly message: string }
  /** The attempt failed and its link is closed: another is about to be made, the retry's number (from
   * 1) and why, as `VerisenseConnectRetry.failed` gives them. */
  | { readonly kind: "again"; readonly retry: number; readonly reason: string; readonly message: string };

/** What `onEvent` or `onEnded` throws is reported as an uncaught error, and the connection carries on
 * as if it had returned. */
export interface VerisenseConnectionHandlers {
  /** Every event, as it happens. While connecting, the state is CONNECTING throughout, and an attempt
   * that failed is heard of through `onRetry` alone. */
  onEvent?: (event: VerisenseSessionEvent, connection: VerisenseConnection) => void;
  /** Connecting goes on, after what it says. */
  onRetry?: (retry: VerisenseConnectionRetry, connection: VerisenseConnection) => void;
  /** Once connected, the connection ended without close(): the link went, or stopped taking writes. A
   * request under way has resolved first, not complete; one made after rejects. */
  onEnded?: (reason: string, connection: VerisenseConnection) => void;
}

export interface VerisenseConnectionOptions {
  /** Attempts after the first: `VERISENSE_CONNECT_RETRIES` if not given. */
  retries?: number;
  /** How long to ask again over a BLE link that is up: `VERISENSE_PAIRING_MS` if not given, 0 for not
   * at all. It is the whole connection's, not each attempt's. */
  pairingMs?: number;
}

/** An attempt that failed in the session, with the cause `VerisenseConnectRetry.failed` weighs. */
class AttemptFailed extends Error {
  readonly why: VerisenseCause;

  constructor(why: VerisenseCause, message: string) {
    super(message);
    this.why = why;
  }
}

/** One attempt's link, its writes in order, and its end. */
interface Run {
  readonly link: Link;
  writing: Promise<void>;
  lost: string | null;
  /** Resolves once the link has gone or been closed. */
  readonly over: Promise<void>;
  readonly end: () => void;
}

interface Boot {
  readonly resolve: (ready: VerisenseReady) => void;
  readonly reject: (e: Error) => void;
  ready: EventOf<"ready"> | null;
  failed: AttemptFailed | null;
}

interface Pending {
  readonly ends: ResultType;
  readonly events: VerisenseSessionEvent[];
  readonly resolve: (result: VerisenseSessionEvent) => void;
  readonly reject: (e: Error) => void;
}

const messageOf = (e: unknown): string => (e instanceof Error ? e.message : String(e));

const sleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));

/** `promise`, or a rejection with `why` once `ms` have passed. */
function within<T>(promise: Promise<T>, ms: number, why: string): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new Error(why)), ms);
  });
  return Promise.race([promise, late]).finally(() => clearTimeout(timer));
}

/** Waits for `promise` to end, well or not, for at most `ms`. */
const atMost = (promise: Promise<unknown>, ms: number): Promise<void> =>
  within(promise, ms, "").then(
    () => {},
    () => {},
  );

/** The board's hardware version, as the device reported it. */
function boardOf(session: VerisenseSession, name: string): [major: number, minor: number, internal: number] {
  const board = session.production;
  if (!board) throw new Error(`${name}: the board is not known, since the production configuration is erased`);
  return [Number(board["hardware_major"]), Number(board["hardware_minor"]), Number(board["hardware_internal"])];
}

/** The events a reply does not keep: a host takes them from `onEvent` as they come. */
const BULK: readonly VerisenseSessionEvent["type"][] = [
  "stream",
  "syncData",
  "factoryTestReportText",
  "hubFirmwareProgress",
];

/** What each query's reply reads as. SET_TIME's has nothing to read, and OPERATIONAL_CONFIG's bytes are an
 * `OperationalConfig`'s. */
const PAYLOAD_OF: Partial<Record<VerisenseQuery, VerisensePayloadKind>> = {
  [VerisenseQuery.STATUS]: VerisensePayloadKind.STATUS,
  [VerisenseQuery.STATUS2]: VerisensePayloadKind.STATUS,
  [VerisenseQuery.TIME]: VerisensePayloadKind.TIME,
  [VerisenseQuery.BLE_LINK_PARAMETERS]: VerisensePayloadKind.BLE_LINK_PARAMETERS,
  [VerisenseQuery.BLE_LINK_OPTIMISATION]: VerisensePayloadKind.BLE_LINK_PARAMETERS,
  [VerisenseQuery.PENDING_EVENTS]: VerisensePayloadKind.PENDING_EVENTS,
  [VerisenseQuery.EVENT_LOG]: VerisensePayloadKind.EVENT_LOG,
  [VerisenseQuery.RECORD_BUFFER_DETAILS]: VerisensePayloadKind.RECORD_BUFFER_DETAILS,
  [VerisenseQuery.RWC_SCHEDULE]: VerisensePayloadKind.RWC_SCHEDULE,
  [VerisenseQuery.FLASH_LOOKUP_TABLE]: VerisensePayloadKind.FLASH_LOOKUP_TABLE,
  [VerisenseQuery.PRODUCTION_CONFIG]: VerisensePayloadKind.PRODUCTION_CONFIG,
};

/** One connection to a Verisense, over BLE or its USB port, through its own protocol
 * (`VerisenseSession`). Requests run one at a time, in the order made: one made while another is under
 * way waits its turn. */
export class VerisenseConnection {
  private readonly lib: HostCore;
  private readonly makeLink: () => Link | Promise<Link>;
  private readonly handlers: VerisenseConnectionHandlers;
  private readonly retries: number | undefined;
  private readonly messages: VerisenseMessages;
  /** What is left of `pairingMs`. */
  private pairingLeft: number;
  private run: Run | null = null;
  private session: VerisenseSession | null = null;
  private retry: VerisenseConnectRetry | null = null;
  private boot: Boot | null = null;
  private pending: Pending | null = null;
  private queue: Promise<void> = Promise.resolve();
  private timer: ReturnType<typeof setTimeout> | undefined;
  private shown: State = State.DISCONNECTED;
  private started = false;
  private connected = false;
  private ended: string | null = null;
  private closed = false;
  private closing: Promise<void> | null = null;

  /** A connection over the links `makeLink` makes, a new one for each attempt: `connect()` opens
   * them, and closes each that is done with. */
  constructor(
    lib: HostCore,
    makeLink: () => Link | Promise<Link>,
    handlers: VerisenseConnectionHandlers = {},
    options: VerisenseConnectionOptions = {},
  ) {
    this.lib = lib;
    this.makeLink = makeLink;
    this.handlers = handlers;
    this.retries = options.retries;
    this.pairingLeft = options.pairingMs ?? VERISENSE_PAIRING_MS;
    this.messages = new VerisenseMessages(lib);
  }

  /** DISCONNECTED, CONNECTING (every attempt, and between them), READY, STREAMING or TRANSFERRING. */
  get state(): State {
    return this.shown;
  }

  /** The link in use; null between attempts, and once the connection is over. */
  get link(): Link | null {
    return this.run?.link ?? null;
  }

  /** The production configuration the device reported; null while not connected, or where it is erased. */
  get production(): FieldRecord | null {
    return this.connected ? (this.session?.production ?? null) : null;
  }

  /** The operational configuration as last read or written, to edit with
   * `VerisenseOperationalConfig`; null while not connected, or where it is erased. */
  get operational(): Uint8Array<ArrayBuffer> | null {
    return this.connected ? (this.session?.operational ?? null) : null;
  }

  /** Opens a link and reads both configurations, trying again as the top of this file says: resolves
   * once READY, or rejects with why the last attempt failed. Called once. */
  async connect(): Promise<VerisenseReady> {
    if (this.closed) throw new Error(CLOSED);
    if (this.started) throw new Error("a connection is made once");
    this.started = true;
    this.show(State.CONNECTING);
    const retry = new VerisenseConnectRetry(this.lib, this.retries);
    this.retry = retry;
    try {
      retry.begin();
      for (;;) {
        let failure: unknown;
        try {
          const ready = await this.attempt();
          // Closed by a handler as it heard "ready": not connected, whatever the attempt did.
          if (this.closed) throw new Error(CLOSED);
          return ready;
        } catch (e) {
          failure = e;
        }
        await this.dropLink();
        if (this.closed) throw new Error(CLOSED, { cause: failure });
        const next = retry.failed(failure instanceof AttemptFailed ? failure.why : null);
        if (next.kind !== "again") throw failure;
        const { retry: number, reason } = next;
        this.handlers.onRetry?.({ kind: "again", retry: number, reason, message: messageOf(failure) }, this);
        await sleep(SETTLE_MS);
        if (this.closed) throw new Error(CLOSED);
      }
    } catch (e) {
      // Not connected, and over: nothing is left open, whatever ended it.
      if (!this.closed) {
        this.show(State.DISCONNECTED);
        await this.close();
      }
      throw e;
    } finally {
      this.retry = null;
      retry.close();
    }
  }

  /** Starts the stream: each payload is a "stream" event, to decode with a `VerisenseDataStream`. */
  startStreaming(): Promise<VerisenseReply<EventOf<"result">>> {
    return this.request("startStreaming", State.READY, "result", (s) => s.startStreaming());
  }

  /** Stops the stream, once the device has taken the request; its answer is not waited for. */
  async stopStreaming(): Promise<VerisenseReply<EventOf<"result">>> {
    const reply = await this.request("stopStreaming", State.STREAMING, "result", (s) => s.stopStreaming());
    await this.run?.writing;
    return reply;
  }

  /** Writes an operational configuration (`VerisenseOperationalConfig.bytes`), the comms interlock and
   * the Bluetooth-off guard applied to it first: the result's message names what they changed. */
  writeOperationalConfig(config: Uint8Array): Promise<VerisenseReply<EventOf<"result">>> {
    return this.request("writeOperationalConfig", State.READY, "result", (s) => s.writeOperationalConfig(config));
  }

  /** Transfers the logged data: each data response is a "syncData" event as it passes its CRC. */
  sync(): Promise<VerisenseReply<EventOf<"syncResult">>> {
    return this.request("sync", State.READY, "syncResult", (s) => s.sync());
  }

  /** Reads the calibration blob: a "calibration" among the reply's events. */
  readCalibration(): Promise<VerisenseReply<EventOf<"operationResult">>> {
    return this.request("readCalibration", State.READY, "operationResult", (s) => s.readCalibration());
  }

  /** Writes a calibration blob (`VerisenseCalibration.bytes`), as `VerisenseSession.writeCalibration`. */
  writeCalibration(blob: Uint8Array): Promise<VerisenseReply<EventOf<"operationResult">>> {
    return this.request("writeCalibration", State.READY, "operationResult", (s) => s.writeCalibration(blob));
  }

  /** Lights the MAX86xxx PPG's LEDs or turns them off: not complete, a "ppgLedTestFailed" among the
   * reply's events says why. */
  max86xxxLedTest(start: boolean): Promise<VerisenseReply<EventOf<"operationResult">>> {
    return this.request("max86xxxLedTest", State.READY, "operationResult", (s) => s.max86xxxLedTest(start));
  }

  /** Sends a debug command, as `VerisenseSession.debugCommand`: a "debugReply" and "payloadCrcErrors"
   * among the reply's events for the two the device answers. */
  debugCommand(command: VerisenseDebugCommand, arg0 = 0, arg1 = 0): Promise<VerisenseReply<EventOf<"operationResult">>> {
    return this.request("debugCommand", State.READY, "operationResult", (s) => s.debugCommand(command, arg0, arg1));
  }

  /** Runs the factory test report's `suite` for the board the production configuration names, as
   * `VerisenseSession.runFactoryTestReport`: a "factoryTestReport" among the reply's events, its text
   * to `onEvent` as it comes. Rejects where the production configuration is erased, since the report
   * needs the board. */
  runFactoryTestReport(suite: number, quietMs = VERISENSE_REPORT_QUIET_MS): Promise<VerisenseReply<EventOf<"operationResult">>> {
    return this.request("runFactoryTestReport", State.READY, "operationResult", (s) =>
      s.runFactoryTestReport(...boardOf(s, "runFactoryTestReport"), suite, quietMs),
    );
  }

  /** Stops the factory test report under way, whose promise then resolves with the report as far as it
   * came, not complete. Does nothing where none is under way: it does not wait its turn, as the
   * requests do. */
  stopFactoryTestReport(): void {
    const session = this.session;
    if (this.connected && this.ended === null && !this.closed && session) this.apply(session, session.stopFactoryTestReport());
  }

  /** Writes the unit's production configuration (`VerisenseMessages.buildProductionConfig`), as
   * `VerisenseSession.writeProductionConfig`: its ID, its board, its Bluetooth name and its passkey. The
   * device resets once this connection closes, and `production` is what was read on connecting. */
  writeProductionConfig(config: Uint8Array): Promise<VerisenseReply<EventOf<"operationResult">>> {
    return this.request("writeProductionConfig", State.READY, "operationResult", (s) => s.writeProductionConfig(config));
  }

  /** Runs one of the firmware's single hardware tests for the board the production configuration names,
   * as `VerisenseSession.runHardwareTest`: complete if it passed. **LONG_TERM_FLASH, and so ALL, erases a
   * block of the logged data.** Rejects where the production configuration is erased. */
  runHardwareTest(test: VerisenseHardwareTest): Promise<VerisenseReply<EventOf<"operationResult">>> {
    return this.request("runHardwareTest", State.READY, "operationResult", (s) =>
      s.runHardwareTest(test, ...boardOf(s, "runHardwareTest")),
    );
  }

  /** Asks the device to take a firmware update, as `VerisenseSession.enterDfuMode`. Over USB it then
   * restarts in its bootloader, and this connection ends. */
  enterDfuMode(): Promise<VerisenseReply<EventOf<"operationResult">>> {
    return this.request("enterDfuMode", State.READY, "operationResult", (s) => s.enterDfuMode(this.over()));
  }

  /** Has the device send dummy data for `durationMs` and counts it: a "throughput" among the reply's
   * events. */
  runThroughputTest(durationMs: number): Promise<VerisenseReply<EventOf<"operationResult">>> {
    return this.request("runThroughputTest", State.READY, "operationResult", (s) => s.runThroughputTest(durationMs));
  }

  /** Gives a Pulse+'s algorithm hub a new application, `file` a .msbl file's bytes, as
   * `VerisenseSession.uploadHubFirmware`: each "hubFirmwareProgress" to `onEvent` as it comes, and the
   * "hubFirmwareVersion" among the reply's events. **The hub's application is erased at the start.** */
  uploadHubFirmware(file: Uint8Array): Promise<VerisenseReply<EventOf<"operationResult">>> {
    return this.request("uploadHubFirmware", State.READY, "operationResult", (s) => s.uploadHubFirmware(file, this.over()));
  }

  /** Asks the device for its status, its clock, its BLE link's parameters, its debug reads or either
   * configuration, and reads the answer. **Reading the EVENT_LOG empties it on the device.** A
   * configuration that is erased is a complete reply too, its `payload` null. */
  async query(query: VerisenseQuery): Promise<VerisenseQueryReply> {
    const reply = await this.request("query", State.READY, "queryResult", (s) => s.query(query));
    const { complete, payload } = reply.result;
    const kind = PAYLOAD_OF[query];
    const isErased = kind === VerisensePayloadKind.PRODUCTION_CONFIG && payload?.[0] === 0xff;
    const read = complete && payload && kind !== undefined && !isErased ? this.read(kind, payload) : null;
    return { ...reply, payload: read };
  }

  /** Sets the device's clock to `timeMs`, milliseconds since 1970 on the clock the host means it to
   * keep, which its files are named and stamped by. */
  setTime(timeMs: number): Promise<VerisenseReply<EventOf<"queryResult">>> {
    return this.request("setTime", State.READY, "queryResult", (s) => s.setTime(timeMs));
  }

  /** Ends the connection: a stream stopped, the device told over BLE that the host is going (a
   * computer can hold the link up after the page has let it go, and the device would not advertise
   * meanwhile), and the link closed. Ends connecting too, at any point. Anything still awaited is
   * rejected, and nothing more is heard. */
  close(): Promise<void> {
    this.closing ??= this.shut();
    return this.closing;
  }

  // --- Internals -----------------------------------------------------------------------------

  private over(): VerisenseLink {
    return this.run?.link.isBle ? VerisenseLink.BLE : VerisenseLink.USB;
  }

  private async shut(): Promise<void> {
    const { run, session } = this;
    const up = this.connected && this.ended === null && run !== null && session !== null && run.lost === null;
    if (up) {
      run.link.willClose?.();
      if (session.state === State.STREAMING) for (const w of session.stopStreaming().writes) this.write(run, w);
      if (run.link.isBle) {
        const bytes = this.messages.request(VerisenseRequest.WRITE_DISCONNECT_DEVICE_SIDE);
        this.write(run, { bytes, withResponse: false });
      }
    }
    this.closed = true;
    this.shown = State.DISCONNECTED;
    this.retry?.cancel();
    this.dropSession();
    const why = new Error(this.ended ?? CLOSED);
    this.boot?.reject(why);
    this.boot = null;
    this.pending?.reject(why);
    this.pending = null;
    if (up) await atMost(run.writing, CLOSE_MS);
    await this.dropLink();
    this.messages.close();
  }

  /** One attempt: a link made and opened, and both configurations read over it. */
  private async attempt(): Promise<VerisenseReady> {
    const link = await this.makeLink();
    if (this.closed) throw new Error(CLOSED);
    let end = (): void => {};
    const over = new Promise<void>((r) => (end = r));
    const run: Run = { link, writing: Promise.resolve(), lost: null, over, end };
    this.run = run;
    await link.open(
      (bytes) => this.received(run, bytes),
      (reason) => this.lost(run, reason),
    );
    let asking = false;
    for (;;) {
      if (this.closed) throw new Error(CLOSED);
      if (run.lost !== null) throw new AttemptFailed(VerisenseCause.LINK_LOST, run.lost);
      const began = monotonicMs();
      let failure: AttemptFailed;
      try {
        return await this.bootstrap();
      } catch (e) {
        if (!(e instanceof AttemptFailed)) throw e;
        failure = e;
      }
      if (asking) this.pairingLeft -= monotonicMs() - began;
      // An unexpected reply counts only once asking again: it is then a late one to an earlier try.
      const unanswered =
        failure.why === VerisenseCause.TIMEOUT || (asking && failure.why === VerisenseCause.UNEXPECTED_REPLY);
      if (!link.isBle || !unanswered || run.lost !== null || this.closed || this.pairingLeft <= 0) throw failure;
      if (!asking) {
        asking = true;
        this.handlers.onRetry?.({ kind: "pairing", message: failure.message }, this);
      }
      // The last try's writes go first: a computer can hold them until the device has paired, and they
      // would otherwise pile up and all be answered at once.
      const paused = monotonicMs();
      const written = Promise.all([run.writing, sleep(SAME_LINK_PAUSE_MS)]);
      await atMost(Promise.race([written, run.over]), this.pairingLeft);
      this.pairingLeft -= monotonicMs() - paused;
    }
  }

  /** A new session's bootstrap over the open link. */
  private bootstrap(): Promise<VerisenseReady> {
    const session = new VerisenseSession(this.lib);
    this.session = session;
    return new Promise((resolve, reject) => {
      this.boot = { resolve, reject, ready: null, failed: null };
      this.apply(session, session.connect());
    });
  }

  private request<T extends ResultType>(
    name: string,
    from: State,
    ends: T,
    call: (session: VerisenseSession) => VerisenseSessionOutput,
  ): Promise<VerisenseReply<EventOf<T>>> {
    const turn = async (): Promise<VerisenseReply<EventOf<T>>> => {
      if (this.ended !== null) throw new Error(this.ended);
      if (this.closed) throw new Error(CLOSED);
      const session = this.session;
      if (!this.connected || !session) throw new Error(`${name}: not connected`);
      // Refused here: the library takes a call out of place as the host's mistake, and fails the session.
      if (session.state !== from) {
        throw new Error(`${name}: the device is ${nameOf(State, session.state)}, and this is asked of one that is ${nameOf(State, from)}`);
      }
      // The call first: one that throws (an argument the library refuses) has nothing to wait for.
      const out = call(session);
      const events: VerisenseSessionEvent[] = [];
      const result = await new Promise<VerisenseSessionEvent>((resolve, reject) => {
        this.pending = { ends, events, resolve, reject };
        this.apply(session, out);
      });
      return { result: result as EventOf<T>, events };
    };
    const reply = this.queue.then(turn);
    this.queue = reply.then(
      () => {},
      () => {},
    );
    return reply;
  }

  private read(kind: VerisensePayloadKind, payload: Uint8Array): VerisensePayload | null {
    return this.closed ? null : this.messages.parsePayload(kind, payload);
  }

  private received(run: Run, bytes: Uint8Array): void {
    // Between two tries over one link there is no session: what comes then answers an earlier one.
    if (run === this.run && run.lost === null && !this.closed && this.session) {
      this.apply(this.session, this.session.receive(bytes));
    }
  }

  /** The link went, or stopped taking writes. */
  private lost(run: Run, reason: string): void {
    if (run.lost !== null) return;
    run.lost = reason;
    run.end();
    const session = this.session;
    if (run !== this.run || this.closed || !session) return;
    this.apply(session, session.linkLost());
    if (this.connected) this.end(reason);
  }

  /** One call's output: its writes queued, its events handled, the next tick scheduled. */
  private apply(session: VerisenseSession, out: VerisenseSessionOutput): void {
    const run = this.run;
    if (run) for (const w of out.writes) this.write(run, w);
    for (const e of out.events) this.onEvent(e);
    const boot = this.boot;
    if (boot && boot.failed) {
      this.boot = null;
      this.dropSession();
      boot.reject(boot.failed);
    } else if (boot && boot.ready) {
      this.boot = null;
      this.connected = true;
      const { type: _, ...ready } = boot.ready;
      this.show(State.READY);
      this.tell(boot.ready);
      boot.resolve(ready);
    }
    this.schedule(session);
  }

  private onEvent(e: VerisenseSessionEvent): void {
    const boot = this.boot;
    if (boot) {
      if (e.type === "ready") boot.ready = e;
      else if (e.type === "error") boot.failed = new AttemptFailed(e.cause, this.run?.lost ?? e.message);
      // An attempt's own states are not the connection's, which is CONNECTING until one succeeds.
      else if (e.type !== "state") this.tell(e);
      return;
    }
    if (e.type === "state") {
      this.show(e.state);
      return;
    }
    const pending = this.pending;
    if (pending && !BULK.includes(e.type) && e.type !== pending.ends) pending.events.push(e);
    this.tell(e);
    if (pending && e.type === pending.ends) {
      this.pending = null;
      pending.resolve(e);
    }
    // A link lost is ended by `lost`, which knows why it went.
    if (e.type === "error" && this.run?.lost === null) this.end(e.message);
  }

  /** Passes an event on. Nothing is heard of a connection once it is closed. */
  private tell(e: VerisenseSessionEvent): void {
    if (!this.closed) callHost(() => this.handlers.onEvent?.(e, this));
  }

  private show(state: State): void {
    // Closed by a handler, with more of the same output to come: it stays DISCONNECTED.
    if (this.closed || state === this.shown) return;
    this.shown = state;
    this.tell({ type: "state", state });
  }

  private write(run: Run, w: VerisenseWrite): void {
    run.writing = run.writing
      .then(() => {
        if (run.lost !== null) return;
        const taken = run.link.write(w.bytes, w.withResponse);
        // A computer can hold a write until the device has paired; a try's own time bounds the wait.
        if (!this.connected && run.link.isBle) return taken;
        return within(taken, WRITE_MS, `the link did not take it within ${WRITE_MS / 1000} s`);
      })
      .catch((e: unknown) => this.lost(run, `a write failed: ${messageOf(e)}`));
  }

  private schedule(session: VerisenseSession): void {
    if (session !== this.session || this.closed) return;
    clearTimeout(this.timer);
    const deadline = session.nextDeadline;
    if (deadline === null) return;
    this.timer = setTimeout(() => {
      if (session === this.session && !this.closed) this.apply(session, session.tick());
    }, Math.max(0, deadline - monotonicMs()));
  }

  /** The connection cannot go on: onEnded hears why. */
  private end(reason: string): void {
    if (this.ended !== null || this.closed) return;
    this.ended = reason;
    this.show(State.DISCONNECTED);
    callHost(() => this.handlers.onEnded?.(reason, this));
    void this.close();
  }

  private dropSession(): void {
    clearTimeout(this.timer);
    this.session?.close();
    this.session = null;
  }

  private async dropLink(): Promise<void> {
    const run = this.run;
    if (!run) return;
    this.dropSession();
    run.end();
    await atMost(run.link.close(), CLOSE_MS);
    if (this.run === run) this.run = null;
  }
}
