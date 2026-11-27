/**
 * One device on a serial port that speaks the dock protocol, run as bindings/HOST.md's USB link
 * says: the port's bytes to `DockProtocol.receive`, its writes to the port in order, `tick` at its
 * deadlines, and the port's loss reported. Each command resolves with its result, as
 * `ShimmerSession`'s do; the dock has no streaming, so there are no samples.
 *
 *     const session = new DockSession(lib, new UsbSerialLink(await requestUsbSerialPort()));
 *     await session.start();                       // opens the port, then identifies the device
 *     const volts = (await session.readBattery()).volts;
 */

import { boardValues } from "./core.ts";
import type { Configuration } from "./configuration.ts";
import type { DockProtocol } from "./dock.ts";
import { NAME_RECORD_OFFSET, NAME_RECORD_SIZE } from "./dock.ts";
import type { LogAndStream } from "./library.ts";
import type { Link } from "./link.ts";
import {
  EventType,
  NameField,
  State,
  monotonicMs,
  nameOf,
  type Battery,
  type DockResult,
  type Event,
  type FactoryTestResult,
  type Names,
  type NamesResult,
  type Output,
  type SrBoard,
} from "./types.ts";
import type { CommandResult, ConfigurationResult } from "./session.ts";

export interface DockSessionHandlers {
  /** Every event, as it happens. */
  onEvent?: (event: Event, session: DockSession) => void;
  /** The session ended without close(): the port went, or the protocol failed. */
  onEnded?: (reason: string, session: DockSession) => void;
}

/** How long `start()` waits for the device to be identified and its configuration read. */
const CONNECT_MS = 30000;
/** The names over the dock, as `ShimmerSession`'s names results number a read and a write. */
const NAMES_READ = 0x69;
const NAMES_WRITE = 0x67;

/** What a call waits for: its DOCK_RESULT, or a factory test's result. */
interface Pending {
  readonly factoryTest: boolean;
  readonly resolve: (event: Event) => void;
  readonly reject: (error: Error) => void;
}

/** A device on a USB serial port, through the dock protocol (`LogAndStream.dock()`). */
export class DockSession {
  readonly link: Link;
  readonly protocol: DockProtocol;
  private readonly lib: LogAndStream;
  /** What connecting said of the device, e.g. "Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.016,
   * MAC E747AA7D2F31". */
  identity: string | null = null;
  /** The latest battery reading. */
  battery: Battery | null = null;
  /** The bytes the last expansion board memory read gave, kept for its result. */
  private memory: Uint8Array<ArrayBuffer> | null = null;
  private clockMs: number | null = null;
  private readonly handlers: DockSessionHandlers;
  private readonly pending: Pending[] = [];
  private connected: { resolve: () => void; reject: (e: Error) => void } | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private writing: Promise<void> = Promise.resolve();
  private ended: string | null = null;
  private started = false;
  private closed = false;

  /** A session over `link`, which `start()` opens. */
  constructor(lib: LogAndStream, link: Link, handlers: DockSessionHandlers = {}) {
    this.lib = lib;
    this.link = link;
    this.handlers = handlers;
    this.protocol = lib.dock();
  }

  get state(): State {
    return this.protocol.state;
  }

  /** The MAC the device answered with; null before. */
  get macAddress(): string | null {
    return this.protocol.macAddress;
  }

  /** The configuration bytes the device holds, as last read. */
  get configuration(): Uint8Array<ArrayBuffer> {
    return this.protocol.configuration;
  }

  /** The sampling rate the configuration sets, in Hz; NaN before it is read. */
  get samplingRate(): number {
    const c = this.protocol.editConfiguration();
    if (!c) return Number.NaN;
    try {
      return c.samplingRate;
    } finally {
      c.close();
    }
  }

  /** The configuration the device holds, to edit; null before it is read. */
  editConfiguration(): Configuration | null {
    return this.protocol.editConfiguration();
  }

  /** Opens the port, then identifies the device and reads its configuration: resolves once READY.
   * Rejects if the port does not open, the protocol fails, or not READY within 30 s. */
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
        reject(new Error(`the device was not identified within ${CONNECT_MS / 1000} s (the protocol is ${nameOf(State, this.state)})`));
      }, CONNECT_MS);
      this.connected = {
        resolve: () => (clearTimeout(timeout), resolve()),
        reject: (e) => (clearTimeout(timeout), reject(e)),
      };
    });
    this.apply(this.protocol.connect());
    return ready;
  }

  /** The battery: its volts, percent and charger status. */
  async readBattery(): Promise<Battery> {
    await this.complete(this.request(() => this.protocol.readBattery()));
    return this.battery!;
  }

  /** The device's clock, in milliseconds since the Unix epoch. */
  async readRealTimeClock(): Promise<number> {
    await this.complete(this.request(() => this.protocol.readRealTimeClock()));
    return this.clockMs!;
  }

  /** The boards to offer when programming this device's SR number, for its hardware
   * (`LogAndStream.srBoards`); a hardware not yet identified is offered the Shimmer3's. */
  srBoards(): SrBoard[] {
    return this.lib.srBoards(this.protocol.deviceIdentity?.hardwareVersion ?? 0);
  }

  /** Programs the board's SR number, its identity page, then reads it back
   * (`DockProtocol.writeExpansionBoard`); resolves with its result, complete only if the board read
   * back is the one written. Factory work: the device keeps what it decided from its old board
   * until it restarts. */
  async writeExpansionBoard(boardId: number, revision: number, specialRevision: number): Promise<CommandResult> {
    boardValues(boardId, revision, specialRevision); // a RangeError before the request is queued
    const r = await this.request(() => this.protocol.writeExpansionBoard(boardId, revision, specialRevision));
    return { complete: r.complete, message: r.message };
  }

  /** Sets the device's clock from this host's. */
  async setRealTimeClock(): Promise<void> {
    await this.complete(this.request(() => this.protocol.setRealTimeClock()));
  }

  /** The Bluetooth module's own version text (empty if the firmware has none). */
  async readBluetoothModuleVersion(): Promise<string> {
    return (await this.complete(this.request(() => this.protocol.readBluetoothModuleVersion()))).message;
  }

  /** Writes configuration bytes the host built: the changed chunks, then read back. A result that
   * is not complete is a result: its message says why. */
  async writeConfiguration(data: Uint8Array): Promise<ConfigurationResult> {
    const r = await this.request(() => this.protocol.writeConfiguration(data));
    return { complete: r.complete, samplingRate: this.samplingRate, message: r.message };
  }

  /** Reads the configuration again over the dock, as `start()` read it, replacing `configuration`
   * (`DockProtocol.readConfiguration`); resolves with the bytes now held. Rejects, saying why, if
   * the read did not complete. */
  async readConfiguration(): Promise<Uint8Array<ArrayBuffer>> {
    await this.complete(this.request(() => this.protocol.readConfiguration()));
    return this.protocol.configuration;
  }

  /** Reads the name record from the expansion board's memory into `protocol.names`. */
  async readNames(): Promise<NamesResult> {
    const why = this.protocol.namesUnsupported();
    if (why !== null) return { command: NAMES_READ, complete: false, valid: null, message: `names read: not sent; ${why}` };
    const r = await this.request(() => this.protocol.readExpansionBoardMemory(NAME_RECORD_OFFSET, NAME_RECORD_SIZE));
    if (!r.complete) return { command: NAMES_READ, complete: false, valid: null, message: `names read: ${r.message}` };
    const valid = this.protocol.readNames(this.memory!);
    const problem = this.protocol.namesProblem;
    const message = valid ? "names read: the record is valid" : `names read: the record is not valid (${problem}); the sensor uses its stock names`;
    return { command: NAMES_READ, complete: true, valid, message };
  }

  /** Writes the name record of these names, then reads it back: complete if read back as written.
   * A name the device would not take is refused unsent. */
  async writeNames(names: Names): Promise<NamesResult> {
    const why = this.protocol.namesUnsupported();
    if (why !== null) return { command: NAMES_WRITE, complete: false, valid: null, message: `names write: not sent; ${why}` };
    const record = this.protocol.buildNames(names);
    if (record === null) {
      const fields = [NameField.BT_CLASSIC, NameField.BLE, NameField.USB_PRODUCT, NameField.USB_MANUFACTURER];
      const typed = [names.btClassic, names.ble, names.usbProduct, names.usbManufacturer];
      const problem = fields.map((f, i) => this.protocol.nameProblem(f, typed[i]!)).find((p) => p !== null);
      return { command: NAMES_WRITE, complete: false, valid: null, message: `names write: not sent; ${problem ?? "no record"}` };
    }
    const w = await this.request(() => this.protocol.writeExpansionBoardMemory(NAME_RECORD_OFFSET, record));
    if (!w.complete) return { command: NAMES_WRITE, complete: false, valid: null, message: `names write: ${w.message}` };
    const read = await this.readNames();
    const same = read.complete && this.memory !== null && this.memory.every((b, i) => b === record[i]);
    const message = same ? "names written and read back" : `names write: not read back as written; ${read.message}`;
    return { command: NAMES_WRITE, complete: same, valid: read.valid, message };
  }

  /** Writes this hardware's stock names, as `writeNames`. */
  restoreStockNames(): Promise<NamesResult> {
    const p = this.protocol;
    return this.writeNames({
      btClassic: p.stockName(NameField.BT_CLASSIC),
      ble: p.stockName(NameField.BLE),
      usbProduct: p.stockName(NameField.USB_PRODUCT),
      usbManufacturer: p.stockName(NameField.USB_MANUFACTURER),
    });
  }

  /** Runs the factory self-test's suite; resolves with its result and report. */
  factoryTest(suite: number): Promise<FactoryTestResult> {
    return this.call(true, () => this.protocol.startFactoryTest(suite)).then((e) => {
      if (e.type !== EventType.FACTORY_TEST_RESULT) throw new Error("not a factory test's result");
      return e.factoryTest;
    });
  }

  /** Ends the session and the port. Anything still awaited is rejected. */
  async close(): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    clearTimeout(this.timer);
    this.fail(new Error("the session was closed"));
    this.apply(this.protocol.linkLost("the session was closed"));
    await this.writing;
    await this.link.close();
    this.protocol.close();
  }

  // --- Internals -----------------------------------------------------------------------------

  /** A request's DOCK_RESULT. */
  private request(call: () => Output): Promise<DockResult> {
    return this.call(false, call).then((e) => {
      if (e.type !== EventType.DOCK_RESULT) throw new Error("not a dock result");
      return e.dock;
    });
  }

  /** A result that must be complete; else it fails, saying why. */
  private async complete(result: Promise<DockResult>): Promise<DockResult> {
    const r = await result;
    if (!r.complete) throw new Error(r.message);
    return r;
  }

  private call(factoryTest: boolean, call: () => Output): Promise<Event> {
    if (this.ended !== null) return Promise.reject(new Error(this.ended));
    if (this.closed) return Promise.reject(new Error("the session is closed"));
    const result = new Promise<Event>((resolve, reject) => this.pending.push({ factoryTest, resolve, reject }));
    this.apply(call());
    return result;
  }

  /** One call's output: its writes queued, its events handled, the next tick scheduled. */
  private apply(out: Output): void {
    for (const w of out.writes) {
      this.writing = this.writing
        .then(() => this.link.write(w))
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
    this.handlers.onEvent?.(e, this);
    switch (e.type) {
      case EventType.INITIALISED:
        this.identity = e.message;
        break;
      case EventType.BATTERY:
        this.battery = e.battery;
        break;
      case EventType.REAL_TIME_CLOCK:
        this.clockMs = e.realTimeClockMs;
        break;
      case EventType.EXPANSION_BOARD_MEMORY:
        this.memory = e.bytes;
        break;
      case EventType.DOCK_RESULT:
      case EventType.FACTORY_TEST_RESULT: {
        // Each ends the first call of its kind still waiting: the protocol ends them in order.
        const factoryTest = e.type === EventType.FACTORY_TEST_RESULT;
        const i = this.pending.findIndex((p) => p.factoryTest === factoryTest);
        if (i >= 0) this.pending.splice(i, 1)[0]!.resolve(e);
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

  /** The session cannot go on: every wait fails, and onEnded hears why. */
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
