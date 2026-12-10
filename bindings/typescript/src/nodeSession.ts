/**
 * A NeuroLynQ node on its port, run as bindings/HOST.md's node link says: the port's bytes to
 * `NodeProtocol.receive`, its writes to the port in order, `tick` at its deadlines, and the port's
 * loss reported. Each command resolves with its result and what it read, as `SpanSession`'s do.
 *
 *     const node = new NodeSession(lib, new NodeSerialLink(port));
 *     await node.start();                         // its version, MAC, board and stored settings
 *     const { battery } = await node.readBattery();
 *     const image = (await node.readInfoMem(0, 384)).infoMem;
 *
 * A ShimmerGQ is reached in its dock (the dock's second port); a Verisense node over its USB port.
 */

import type { LogAndStream } from "./library.ts";
import type { Link } from "./link.ts";
import { NODE_REPLY_TIMEOUT_MS, type NodeBoard, type NodeProtocol } from "./node.ts";
import {
  EventType,
  State,
  monotonicMs,
  nameOf,
  type BaseVersion,
  type Battery,
  type Event,
  type NodeKind,
  type NodeLed,
  type NodeResult,
  type Output,
  type SpanSettings,
} from "./types.ts";

/** How a command to the node ended, and what it read. */
export interface NodeReply {
  /** Its request, its outcome and what was done, or why not. */
  readonly result: NodeResult;
  /** A battery read's battery. */
  readonly battery: Battery | null;
  /** A clock read's clock, in ms since 1970. */
  readonly realTimeClockMs: number | null;
  /** An InfoMem read's bytes. */
  readonly infoMem: Uint8Array | null;
  /** A radio settings read's or write's settings: InfoMem's (stored) or the radio's own. */
  readonly settings: SpanSettings | null;
  readonly stored: boolean | null;
}

export interface NodeSessionHandlers {
  /** Every event, as it happens; the node's power-on notice (POWER_ON_RESET) among them. */
  onEvent?: (event: Event, session: NodeSession) => void;
  /** The session ended without close(): the port went, stopped taking writes, or the device was
   * not a node. A command under way when the port went has resolved first, UNFINISHED. */
  onEnded?: (reason: string, session: NodeSession) => void;
}

/** How long `start()` waits for the node to be identified: four requests of up to 500 ms each. */
const CONNECT_MS = 5000;

/** How long the port may take a write before the session ends: a dock's or a node's port takes a
 * frame at once. */
const WRITE_MS = 2000;

/** `promise`, or a rejection with `why` once `ms` have passed. */
function within<T>(promise: Promise<T>, ms: number, why: string): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new Error(why)), ms);
  });
  return Promise.race([promise, late]).finally(() => clearTimeout(timer));
}

interface Pending {
  readonly resolve: (reply: NodeReply) => void;
  readonly reject: (e: Error) => void;
  battery: Battery | null;
  realTimeClockMs: number | null;
  infoMem: Uint8Array | null;
  settings: SpanSettings | null;
  stored: boolean | null;
}

/** A node on its port, through its own protocol (`LogAndStream.node()`). */
export class NodeSession {
  readonly link: Link;
  readonly protocol: NodeProtocol;
  /** What connecting said of the node, e.g. "ShimmerGQ, hardware 57, firmware 1.1.1, MAC ...". */
  identity: string | null = null;
  private readonly handlers: NodeSessionHandlers;
  private readonly pending: Pending[] = [];
  private connected: { resolve: () => void; reject: (e: Error) => void } | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private writing: Promise<void> = Promise.resolve();
  private ended: string | null = null;
  private started = false;
  private closed = false;

  /** A session over `link`, which `start()` opens. */
  constructor(lib: LogAndStream, link: Link, handlers: NodeSessionHandlers = {}) {
    this.link = link;
    this.handlers = handlers;
    this.protocol = lib.node();
  }

  get state(): State {
    return this.protocol.state;
  }

  /** Which kind of node answered; null before. */
  get kind(): NodeKind | null {
    return this.protocol.kind;
  }

  get version(): BaseVersion | null {
    return this.protocol.nodeVersion;
  }

  get mac(): string | null {
    return this.protocol.mac;
  }

  get board(): NodeBoard | null {
    return this.protocol.board;
  }

  /** The radio settings InfoMem holds, as last read. */
  get storedSettings(): SpanSettings | null {
    return this.protocol.storedSettings;
  }

  get clockSetTimeMs(): number | null {
    return this.protocol.clockSetTimeMs;
  }

  /** Opens the port, then identifies the node and reads its stored radio settings: resolves once
   * READY. Rejects if the port does not open (a `NodeSerialLink` refuses a stock Verisense's), the
   * protocol fails (another device answered, or none did), or not READY within 5 s. */
  async start(): Promise<void> {
    if (this.ended !== null) throw new Error(this.ended);
    if (this.closed || this.started) throw new Error("a session is started once");
    this.started = true;
    try {
      await this.link.open(
        (bytes) => {
          if (!this.closed) this.apply(this.protocol.receive(bytes));
        },
        (reason) => {
          if (!this.closed) this.apply(this.protocol.linkLost(reason));
        },
      );
    } catch (e) {
      this.ended = `the port did not open: ${e instanceof Error ? e.message : String(e)}`;
      throw new Error(this.ended, { cause: e });
    }
    const ready = new Promise<void>((resolve, reject) => {
      const timeout = setTimeout(() => {
        this.connected = null;
        reject(new Error(`the node was not identified within ${CONNECT_MS / 1000} s (the protocol is ${nameOf(State, this.state)})`));
      }, CONNECT_MS);
      this.connected = {
        resolve: () => (clearTimeout(timeout), resolve()),
        reject: (e) => (clearTimeout(timeout), reject(e)),
      };
    });
    this.apply(this.protocol.connect());
    return ready;
  }

  readBattery(): Promise<NodeReply> {
    return this.request(() => this.protocol.readBattery());
  }

  readRealTimeClock(): Promise<NodeReply> {
    return this.request(() => this.protocol.readRealTimeClock());
  }

  /** Sets the node's clock to this computer's, as the request is sent. */
  setRealTimeClock(): Promise<NodeReply> {
    return this.request(() => this.protocol.setRealTimeClock());
  }

  /** When the node's clock was set, into `clockSetTimeMs`. */
  readClockSetTime(): Promise<NodeReply> {
    return this.request(() => this.protocol.readClockSetTime());
  }

  readInfoMem(offset: number, length: number): Promise<NodeReply> {
    return this.request(() => this.protocol.readInfoMem(offset, length));
  }

  writeInfoMem(offset: number, bytes: Uint8Array): Promise<NodeReply> {
    return this.request(() => this.protocol.writeInfoMem(offset, bytes));
  }

  /** The settings InfoMem holds: what the node is set to. */
  readRadioSettings(): Promise<NodeReply> {
    return this.request(() => this.protocol.readRadioSettings());
  }

  /** The radio's own settings (a ShimmerGQ's are zero until its radio first starts). */
  readLiveRadioSettings(): Promise<NodeReply> {
    return this.request(() => this.protocol.readLiveRadioSettings());
  }

  /** Writes the radio settings and reads InfoMem back: NOT_STORED if it differs. */
  writeRadioSettings(settings: SpanSettings): Promise<NodeReply> {
    return this.request(() => this.protocol.writeRadioSettings(settings));
  }

  setLed(state: NodeLed): Promise<NodeReply> {
    return this.request(() => this.protocol.setLed(state));
  }

  /** A Verisense node restarts into its bootloader; the port goes with it. */
  enterBootloader(seconds = 0): Promise<NodeReply> {
    return this.request(() => this.protocol.enterBootloader(seconds));
  }

  /** Ends the session and the port, once the writes already made have gone (for up to 2 s). */
  async close(): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    clearTimeout(this.timer);
    this.fail(new Error("the session was closed"));
    this.apply(this.protocol.linkLost("the session was closed"));
    if (this.ended === null) await within(this.writing, WRITE_MS, "").catch(() => {});
    await this.link.close();
    this.protocol.close();
  }

  // --- Internals -----------------------------------------------------------------------------

  private request(call: () => Output): Promise<NodeReply> {
    if (this.ended !== null) return Promise.reject(new Error(this.ended));
    if (this.closed) return Promise.reject(new Error("the session is closed"));
    const reply = new Promise<NodeReply>((resolve, reject) =>
      this.pending.push({ resolve, reject, battery: null, realTimeClockMs: null, infoMem: null, settings: null, stored: null }),
    );
    this.apply(call());
    return reply;
  }

  private apply(out: Output): void {
    for (const w of out.writes) {
      this.writing = this.writing
        .then(() =>
          within(this.link.write(w), WRITE_MS, `the port did not take it within ${WRITE_MS / 1000} s`),
        )
        .catch((e: unknown) => this.end(`a write failed: ${e instanceof Error ? e.message : String(e)}`));
    }
    for (const e of out.events) this.onEvent(e);
    if (this.connected && this.protocol.state === State.READY) {
      this.connected.resolve();
      this.connected = null;
    }
    this.schedule();
  }

  private onEvent(e: Event): void {
    // The protocol runs one request at a time, in the order made: the first is the one under way.
    const p = this.pending[0];
    switch (e.type) {
      case EventType.INITIALISED:
        this.identity = e.message;
        break;
      case EventType.BATTERY:
        if (p) p.battery = e.battery;
        break;
      case EventType.REAL_TIME_CLOCK:
        if (p) p.realTimeClockMs = e.realTimeClockMs;
        break;
      case EventType.NODE_INFOMEM:
        if (p) p.infoMem = e.bytes;
        break;
      case EventType.NODE_RADIO_SETTINGS:
        if (p) (p.settings = e.settings), (p.stored = e.stored);
        break;
    }
    this.handlers.onEvent?.(e, this);
    switch (e.type) {
      case EventType.NODE_RESULT: {
        const done = this.pending.shift();
        done?.resolve({
          result: e.node,
          battery: done.battery,
          realTimeClockMs: done.realTimeClockMs,
          infoMem: done.infoMem,
          settings: done.settings,
          stored: done.stored,
        });
        break;
      }
      case EventType.ERROR:
      case EventType.LINK_LOST:
        this.end(e.message);
        break;
    }
  }

  private schedule(): void {
    clearTimeout(this.timer);
    if (this.closed) return;
    const deadline = this.protocol.nextDeadline;
    if (deadline === null) return;
    this.timer = setTimeout(() => {
      if (!this.closed) this.apply(this.protocol.tick());
    }, Math.max(0, deadline - monotonicMs()));
  }

  private end(reason: string): void {
    if (this.ended !== null || this.closed) return;
    this.ended = reason;
    this.fail(new Error(reason));
    this.handlers.onEnded?.(reason, this);
    void this.close();
  }

  private fail(error: Error): void {
    this.connected?.reject(error);
    this.connected = null;
    for (const p of this.pending.splice(0)) p.reject(error);
  }
}

/** How long a request waits for the node's reply. */
export { NODE_REPLY_TIMEOUT_MS };
