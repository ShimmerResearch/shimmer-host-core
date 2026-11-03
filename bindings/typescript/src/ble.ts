/**
 * A Shimmer3 or Shimmer3R over Web Bluetooth, driven by the protocol: the host a page needs, so
 * that it handles samples and states rather than bytes and timers.
 *
 *     const lib = await LogAndStream.load(fetch("shimmer_logandstream.wasm"));
 *     const link = new BleLink(await requestShimmer());   // the browser's chooser
 *     const session = new ShimmerSession(lib, link, { onSample: (values) => ... });
 *     await session.start();             // opens the link, then the handshake; READY
 *     await session.startStreaming();
 *     await session.stopStreaming();
 *     await session.close();
 *
 * `ShimmerSession` takes any `Link`, so the same host runs over a fake one: `TraceSensor` answers
 * from a recorded session, for a page with no hardware.
 */

import type { Configuration } from "./configuration.ts";
import type { LogAndStream } from "./library.ts";
import type { LogAndStreamProtocol } from "./protocol.ts";
import {
  EventType,
  State,
  monotonicMs,
  nameOf,
  type Battery,
  type Channel,
  type DataRate,
  type DeviceIdentity,
  type DeviceStatus,
  type Event,
  type Calibration,
  type FactoryTestResult,
  type Names,
  type NamesResult,
  type Output,
  type SdEntry,
  type SdResult,
} from "./types.ts";

// ---------------------------------------------------------------------------
// The link
// ---------------------------------------------------------------------------

/**
 * A byte link to one device: all a ShimmerSession needs from a transport, as bindings/HOST.md
 * defines a link in every binding. It moves bytes and does no protocol work. The session opens it.
 */
export interface Link {
  /** The device's name, for showing; its id if it gave none. */
  readonly name: string;
  /** What the link is, for showing (bindings/CAPTURE.md's Link figure): "BLE", "Classic", "Recorded". */
  readonly description: string;
  /**
   * Connects, and resolves once the link can carry bytes, or rejects saying why; it gives up after
   * its own time. Called once: a link is not reopened. From then on `onBytes` gets every byte the
   * device sends, in order, in chunks of any size; and `onLost` is called once if the link ends
   * without `close()` (the device out of range, the radio off, the port gone), never after it.
   */
  open(onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void>;
  /** Sends one write, and resolves once the platform has taken it; the session makes them one at a
   * time, in order. A write that fails is a lost link. */
  write(bytes: Uint8Array<ArrayBuffer>): Promise<void>;
  /** Ends the link; `onLost` is not called. Closing again does nothing. */
  close(): Promise<void>;
}

/** The device's serial service over BLE. */
export interface GattProfile {
  readonly service: string;
  readonly write: string;
  readonly notify: string;
}

const CA102 = "65333333-a115-11e2-9e9a-0800200ca102";
/** Shimmer3R: CA102 offers notify and write without response, and carries both directions. */
export const SHIMMER3R_GATT: GattProfile = { service: "65333333-a115-11e2-9e9a-0800200ca100", write: CA102, notify: CA102 };
/** Shimmer3 (RN4678): its data characteristic offers notifications and indications. */
export const SHIMMER3_GATT: GattProfile = {
  service: "49535343-fe7d-4ae5-8fa9-9fafd205e455",
  write: "49535343-8841-43f4-a8d4-ecbe34729bb3",
  notify: "49535343-1e4d-4bd9-ba61-23c647249616",
};

/* The part of Web Bluetooth used here, as structural types: the package then needs no Bluetooth
   typings, and anything shaped like it (a test double, a Node bridge) can stand in. */
interface GattCharacteristic {
  readonly value?: DataView | null;
  startNotifications(): Promise<unknown>;
  writeValueWithoutResponse(value: Uint8Array<ArrayBuffer>): Promise<void>;
  addEventListener(type: "characteristicvaluechanged", listener: () => void): void;
  removeEventListener(type: "characteristicvaluechanged", listener: () => void): void;
}
interface GattService {
  getCharacteristic(uuid: string): Promise<GattCharacteristic>;
}
interface GattServer {
  readonly connected: boolean;
  connect(): Promise<GattServer>;
  disconnect(): void;
  getPrimaryService(uuid: string): Promise<GattService>;
}
/** A Bluetooth device, as Web Bluetooth's requestDevice gives it. */
export interface BleDevice {
  readonly id: string;
  readonly name?: string;
  readonly gatt?: GattServer;
  addEventListener(type: "gattserverdisconnected", listener: () => void): void;
  removeEventListener(type: "gattserverdisconnected", listener: () => void): void;
}
interface RequestOptions {
  filters: { namePrefix?: string; name?: string; services?: string[] }[];
  optionalServices: string[];
}
interface BluetoothLike {
  requestDevice(options: RequestOptions): Promise<BleDevice>;
}

/** Both devices advertise names starting "Shimmer3", and both services. */
export const SHIMMER_REQUEST_OPTIONS: RequestOptions = {
  filters: [{ namePrefix: "Shimmer3" }],
  optionalServices: [SHIMMER3R_GATT.service, SHIMMER3_GATT.service],
};

/**
 * Opens the browser's device chooser for a Shimmer. Call it from a click: Web Bluetooth asks for
 * a user's gesture. `namePrefix` narrows the chooser to devices whose names start so.
 */
export function requestShimmer(
  namePrefix?: string,
  bluetooth: BluetoothLike | undefined = (globalThis.navigator as { bluetooth?: BluetoothLike } | undefined)?.bluetooth,
): Promise<BleDevice> {
  if (!bluetooth) return Promise.reject(new Error("this browser has no Web Bluetooth: use Chrome or Edge"));
  return bluetooth.requestDevice(
    namePrefix ? { ...SHIMMER_REQUEST_OPTIONS, filters: [{ namePrefix }] } : SHIMMER_REQUEST_OPTIONS,
  );
}

export interface OpenOptions {
  /** Attempts to open the link before giving up. */
  attempts?: number;
  /** Between attempts. */
  retryMs?: number;
  /** Each failed attempt, for a log. */
  onRetry?: (error: unknown, attempt: number) => void;
}

const sleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));

/**
 * `device`'s serial service, as a `Link`: whichever of the Shimmer3R's and the Shimmer3's it
 * offers, found by the service rather than the name, which a host is not always given.
 *
 * An attempt to open it that fails is closed and tried again. A link reopened soon after the
 * previous one closed can fail its service discovery ("GATT Server is disconnected"): Web
 * Bluetooth's disconnect returns before the link is down, and on Windows a Shimmer3R took about
 * 7 s after a disconnect to take the next link.
 */
export class BleLink implements Link {
  readonly name: string;
  readonly description = "BLE";

  private readonly device: BleDevice;
  private readonly options: OpenOptions;
  private writeChar: GattCharacteristic | null = null;
  /** Undoes an attempt to open: the listeners removed, the link disconnected. */
  private teardown: (() => void) | null = null;
  private opened = false;
  private isOpen = false;
  private closed = false;

  constructor(device: BleDevice, options: OpenOptions = {}) {
    this.device = device;
    this.options = options;
    this.name = device.name || device.id;
  }

  async open(onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void> {
    if (this.opened) throw new Error("a link is opened once");
    this.opened = true;
    const attempts = this.options.attempts ?? 3;
    const retryMs = this.options.retryMs ?? 3000;
    for (let attempt = 1; ; attempt++) {
      if (this.closed) throw new Error("the link was closed while it opened");
      try {
        await this.openOnce(onBytes, onLost);
      } catch (e) {
        this.teardown?.();
        this.teardown = null;
        if (this.device.gatt?.connected) this.device.gatt.disconnect();
        if (attempt >= attempts || this.closed) throw e;
        this.options.onRetry?.(e, attempt);
        await sleep(retryMs);
        continue;
      }
      if (this.closed) {
        this.teardown?.();
        throw new Error("the link was closed while it opened");
      }
      this.isOpen = true;
      return;
    }
  }

  write(bytes: Uint8Array<ArrayBuffer>): Promise<void> {
    if (this.closed) return Promise.reject(new Error("the link is closed"));
    if (!this.writeChar) return Promise.reject(new Error("the link is not open"));
    return this.writeChar.writeValueWithoutResponse(bytes);
  }

  async close(): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    // Still opening: the attempt sees `closed` and undoes itself.
    if (this.isOpen) this.teardown?.();
  }

  private async openOnce(onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void> {
    const device = this.device;
    if (!device.gatt) throw new Error(`${this.name} has no GATT server`);
    const server = await device.gatt.connect();
    let profile: GattProfile | null = null;
    let service: GattService | null = null;
    for (const p of [SHIMMER3R_GATT, SHIMMER3_GATT]) {
      try {
        service = await server.getPrimaryService(p.service);
        profile = p;
        break;
      } catch (e) {
        // Not this device's service: try the other. Anything else (a link still settling) is the
        // attempt's failure, and open() retries it.
        if (!isNotFound(e)) throw e;
      }
    }
    if (!profile || !service) {
      throw new Error(`${this.name} offers neither the Shimmer3R's nor the Shimmer3's serial service`);
    }
    const writeChar = await service.getCharacteristic(profile.write);
    const notifyChar = profile.notify === profile.write ? writeChar : await service.getCharacteristic(profile.notify);

    // Copied at once: the characteristic's value is replaced by the next notification.
    const onValue = (): void => {
      const v = notifyChar.value;
      if (v && !this.closed) onBytes(new Uint8Array(v.buffer.slice(v.byteOffset, v.byteOffset + v.byteLength)));
    };
    const detach = (): void => {
      notifyChar.removeEventListener("characteristicvaluechanged", onValue);
      device.removeEventListener("gattserverdisconnected", onDisconnected);
    };
    // Lost only once open: a disconnect while opening fails the attempt instead.
    const onDisconnected = (): void => {
      if (this.closed || !this.isOpen) return;
      this.closed = true;
      detach();
      onLost("the device disconnected");
    };
    notifyChar.addEventListener("characteristicvaluechanged", onValue);
    device.addEventListener("gattserverdisconnected", onDisconnected);
    this.teardown = () => {
      detach();
      if (server.connected) server.disconnect();
    };
    await notifyChar.startNotifications();
    this.writeChar = writeChar;
  }
}

/** Web Bluetooth's "no such service": a NotFoundError DOMException. */
function isNotFound(e: unknown): boolean {
  return (e as { name?: string } | null)?.name === "NotFoundError";
}

// ---------------------------------------------------------------------------
// The session
// ---------------------------------------------------------------------------

export interface SessionHandlers {
  /** Every event, as it happens, before the session acts on it. */
  onEvent?: (event: Event, session: ShimmerSession) => void;
  /** Each sample: one value per channel, in the order of `session.channels`. */
  onSample?: (values: Float64Array, session: ShimmerSession) => void;
  /** The session ended without close(): the link dropped, or the protocol failed. */
  onEnded?: (reason: string, session: ShimmerSession) => void;
}

/** What a configuration write did. */
export interface ConfigurationResult {
  /** Every change was written. */
  readonly complete: boolean;
  /** The sampling rate afterwards, in Hz. */
  readonly samplingRate: number;
  readonly message: string;
}

/** How a logging start or stop ended. */
export interface LoggingResult {
  /** The device acknowledged the command. A start acknowledged does not say the device logs: its
   * status does (`readStatus`). */
  readonly complete: boolean;
  readonly message: string;
}

/** How long a factory test may take: its longest suite's time twice, for a report given up and the
 * rest of it swallowed, and the quiet that ends that. */
const FACTORY_TEST_MS = 250000;

/** How a red LED toggle or an SD configuration file update ended. */
export interface CommandResult {
  /** The device acknowledged the command. */
  readonly complete: boolean;
  readonly message: string;
}

/** How a data-rate test ended. */
export interface DataRateResult extends DataRate {
  readonly message: string;
}

/** How long a step may take before the session gives up waiting for it. */
const HANDSHAKE_MS = 30000;
const STEP_MS = 10000;
/** The free space is given 20 s by the protocol. */
const SD_FREE_SPACE_MS = 30000;

interface Waiter {
  /** Settles it from an event, or from the state; true when it did. */
  check(event: Event | null): boolean;
  fail(error: Error): void;
}

/**
 * One device on one link, through the protocol: the handshake, streaming, configuration, the
 * data-rate test, the factory test, battery, status and the device's clock, each a promise. It drives the protocol
 * from the link: each chunk goes to `receive()` as it arrives, each call's writes go out one at a
 * time in order, and `tick()` runs when the protocol's next deadline is due.
 */
export class ShimmerSession {
  readonly link: Link;
  readonly protocol: LogAndStreamProtocol;
  /** The handshake's summary, e.g. "Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.022, 256 Hz, packet size 9". */
  identity: string | null = null;
  /** The latest battery reading, from the handshake, a read, or the protocol's minute poll. */
  battery: Battery | null = null;
  /** The latest status, read or pushed. */
  status: DeviceStatus | null = null;

  private readonly handlers: SessionHandlers;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private writing: Promise<void> = Promise.resolve();
  private readonly waiters = new Set<Waiter>();
  private ended: string | null = null;
  private started = false;
  private closed = false;

  /** A session over `link`, which `start()` opens. */
  constructor(lib: LogAndStream, link: Link, handlers: SessionHandlers = {}) {
    this.link = link;
    this.handlers = handlers;
    this.protocol = lib.protocol();
  }

  get state(): State {
    return this.protocol.state;
  }

  get channels(): readonly Channel[] {
    return this.protocol.channels;
  }

  get samplingRate(): number {
    return this.protocol.samplingRate;
  }

  /**
   * Opens the link, then runs the handshake: resolves once the device is READY. Rejects if the link
   * does not open (saying why, and the session can then only be closed), if the protocol fails, or
   * if the device is not READY within 30 s of the link opening.
   */
  async start(): Promise<void> {
    if (this.ended !== null) throw new Error(this.ended);
    if (this.closed) throw new Error("the session is closed");
    if (this.started) throw new Error("the session is started already");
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
      this.ended ??= `the link did not open: ${e instanceof Error ? e.message : String(e)}`;
      throw new Error(this.ended, { cause: e });
    }
    return this.step(
      () => this.waitForState([State.READY], HANDSHAKE_MS, "the handshake"),
      () => this.protocol.connect(),
    );
  }

  /** Resolves once the device is streaming. */
  startStreaming(): Promise<void> {
    return this.step(
      () => this.waitForState([State.STREAMING], STEP_MS, "the stream to start"),
      () => this.protocol.startStreaming(),
    );
  }

  /** Resolves once the device is READY again. */
  stopStreaming(): Promise<void> {
    return this.step(
      () => this.waitForState([State.READY], STEP_MS, "the stream to stop"),
      () => this.protocol.stopStreaming(),
    );
  }

  /** Sets the sampling rate, as the Java driver does; resolves with what was written. */
  setSamplingRate(rateHz: number): Promise<ConfigurationResult> {
    return this.configurationWrite(() => this.protocol.setSamplingRate(rateHz));
  }

  /** Writes configuration bytes the host built (`LogAndStreamProtocol.writeConfiguration`);
   * resolves with what was written. */
  writeConfiguration(data: Uint8Array): Promise<ConfigurationResult> {
    return this.configurationWrite(() => this.protocol.writeConfiguration(data));
  }

  /** Writes the ExG chips' registers (`LogAndStreamProtocol.writeExgRegisters`); resolves with
   * what was written. */
  writeExgRegisters(registers: Uint8Array): Promise<ConfigurationResult> {
    return this.configurationWrite(() => this.protocol.writeExgRegisters(registers));
  }

  /** Writes one sensor's calibration at one range (`LogAndStreamProtocol.writeCalibration`);
   * resolves with what was written. */
  writeCalibration(
    sensorId: number,
    range: number,
    offset: ArrayLike<number>,
    sensitivity: ArrayLike<number>,
    alignment: ArrayLike<number>,
  ): Promise<ConfigurationResult> {
    return this.configurationWrite(() =>
      this.protocol.writeCalibration(sensorId, range, offset, sensitivity, alignment),
    );
  }

  /** The configuration bytes the device holds (`LogAndStreamProtocol.configuration`). */
  get configuration(): Uint8Array<ArrayBuffer> {
    return this.protocol.configuration;
  }

  /** The device's hardware, firmware and expansion board (`LogAndStreamProtocol.deviceIdentity`). */
  get deviceIdentity(): DeviceIdentity | null {
    return this.protocol.deviceIdentity;
  }

  /** The device's Bluetooth MAC address (`LogAndStreamProtocol.macAddress`). */
  get macAddress(): string | null {
    return this.protocol.macAddress;
  }

  /** The device's calibrations (`LogAndStreamProtocol.calibrations`). */
  get calibrations(): Calibration[] {
    return this.protocol.calibrations;
  }

  /** The configuration the device holds, to edit (`LogAndStreamProtocol.editConfiguration`); write
   * its bytes with `writeConfiguration`, and close it when done. */
  editConfiguration(): Configuration | null {
    return this.protocol.editConfiguration();
  }

  /** Reads the device's clock; resolves with it, in milliseconds since the Unix epoch. */
  readRealTimeClock(): Promise<number> {
    return this.step(
      () => this.waitForEvent(EventType.REAL_TIME_CLOCK, STEP_MS, "the device's clock", (e) => e.realTimeClockMs),
      () => this.protocol.readRealTimeClock(),
    );
  }

  /** Sets the device's clock to now (`LogAndStreamProtocol.setRealTimeClock`); resolves once the
   * command is sent. Its ACK is the protocol's: one that never comes fails it, and ends the
   * session. */
  async setRealTimeClock(): Promise<void> {
    await this.step(
      async () => undefined,
      () => this.protocol.setRealTimeClock(),
    );
    await this.writing;
  }

  /** Starts logging to the device's SD card (`LogAndStreamProtocol.startLogging`); resolves with
   * its result. The device then logs on its own, and the session stays READY. */
  startLogging(): Promise<LoggingResult> {
    return this.loggingCall(() => this.protocol.startLogging());
  }

  /** Stops logging to the device's SD card (`LogAndStreamProtocol.stopLogging`); resolves with its
   * result. */
  stopLogging(): Promise<LoggingResult> {
    return this.loggingCall(() => this.protocol.stopLogging());
  }

  /** The firmware's factory test (`LogAndStreamProtocol.startFactoryTest`); resolves with its result
   * once the session is READY again: a report given up is swallowed to its end first. The
   * everything and chips suites (0 and 2) write a test file to the device's SD card, and delete
   * it. */
  factoryTest(suite: number): Promise<FactoryTestResult> {
    let result: FactoryTestResult | null = null;
    return this.step(
      () =>
        this.wait<FactoryTestResult>(FACTORY_TEST_MS, "the factory test", (event, resolve) => {
          if (event?.type === EventType.FACTORY_TEST_RESULT) result = event.factoryTest;
          if (result === null || this.protocol.state === State.FACTORY_TESTING) return false;
          resolve(result);
          return true;
        }),
      () => this.protocol.startFactoryTest(suite),
    );
  }

  /** Reads the Bluetooth module's version (`LogAndStreamProtocol.readBluetoothModuleVersion`);
   * resolves with the module's own text. */
  readBluetoothModuleVersion(): Promise<string> {
    return this.step(
      () => this.waitForEvent(EventType.COMMAND_RESULT, STEP_MS, "the Bluetooth module's version", (e) => e.message),
      () => this.protocol.readBluetoothModuleVersion(),
    );
  }

  /** Flips the red LED (`LogAndStreamProtocol.toggleLed`), also while streaming; resolves with its
   * result. */
  toggleLed(): Promise<CommandResult> {
    return this.command(() => this.protocol.toggleLed(), "the red LED toggle");
  }

  /** Has the device rewrite its SD configuration file (`LogAndStreamProtocol.updateSdLogConfig`);
   * resolves with its result. */
  updateSdLogConfig(): Promise<CommandResult> {
    return this.command(() => this.protocol.updateSdLogConfig(), "the SD configuration file update");
  }

  /** The SD card's free and total space (`LogAndStreamProtocol.sdFreeSpace`); resolves with the
   * result, whose figures are the free and total KiB. Every SD call resolves with its result,
   * complete or not: its message says why not. */
  sdFreeSpace(): Promise<SdResult> {
    return this.sdCall(() => this.protocol.sdFreeSpace(), SD_FREE_SPACE_MS, "the SD free space");
  }

  /** Up to 16 entries of a directory from the `start`th (`LogAndStreamProtocol.sdListDirectory`). */
  sdListDirectory(path: string, start = 0): Promise<SdResult> {
    return this.sdCall(() => this.protocol.sdListDirectory(path, start), STEP_MS, `the SD listing of ${path}`);
  }

  /** Every entry of a directory, asked for 16 at a time until none follow; rejects with the
   * message of a listing that is not complete. */
  async sdListAll(path: string): Promise<SdEntry[]> {
    const entries: SdEntry[] = [];
    for (;;) {
      const r = await this.sdListDirectory(path, entries.length);
      if (!r.complete) throw new Error(r.message);
      entries.push(...r.entries);
      if (r.figures[1] !== 1 || r.entries.length === 0) return entries;
    }
  }

  /** A file's or directory's size and date (`LogAndStreamProtocol.sdFileInfo`). */
  sdFileInfo(path: string): Promise<SdResult> {
    return this.sdCall(() => this.protocol.sdFileInfo(path), STEP_MS, `the SD file ${path}`);
  }

  /** Deletes a file or an empty directory inside data/ (`LogAndStreamProtocol.sdDelete`). */
  sdDelete(path: string): Promise<SdResult> {
    return this.sdCall(() => this.protocol.sdDelete(path), STEP_MS, `the SD delete of ${path}`);
  }

  /** Downloads a file from `offset` to its end (`LogAndStreamProtocol.sdDownload`): `onData` gets
   * each verified run of bytes, in order, with its offset in the file; resolves with the result
   * once READY again. The protocol ends every download itself (a stalled window is asked for
   * again, three times in a row at most), so this does not time out. `sdAbort` stops it. */
  sdDownload(
    path: string,
    { offset = 0, onData }: { offset?: number; onData?: (offset: number, bytes: Uint8Array<ArrayBuffer>) => void } = {},
  ): Promise<SdResult> {
    let result: SdResult | null = null;
    return this.step(
      () =>
        this.wait<SdResult>(null, `the SD download of ${path}`, (event, resolve) => {
          if (event?.type === EventType.SD_DATA) onData?.(event.offset, event.bytes);
          if (event?.type === EventType.SD_RESULT) result = event.sd;
          if (result === null || this.protocol.state === State.TRANSFERRING) return false;
          resolve(result);
          return true;
        }),
      () => this.protocol.sdDownload(path, offset),
    );
  }

  /** Stops the download under way, if one is: its promise resolves with a result that is not
   * complete. */
  sdAbort(): void {
    if (this.ended === null && !this.closed) this.apply(this.protocol.sdAbort());
  }

  /** Reads the device's name record (`LogAndStreamProtocol.readNames`); resolves with its result,
   * the record then `protocol.names`. Each names call resolves with its result, complete or not. */
  readNames(): Promise<NamesResult> {
    return this.step(() => this.waitForEvent(EventType.NAMES_RESULT, STEP_MS, "the names read", (e) => e.names), () =>
      this.protocol.readNames(),
    );
  }

  /** Writes the device's names and reads them back (`LogAndStreamProtocol.writeNames`). */
  writeNames(names: Names): Promise<NamesResult> {
    return this.step(() => this.waitForEvent(EventType.NAMES_RESULT, STEP_MS, "the names write", (e) => e.names), () =>
      this.protocol.writeNames(names),
    );
  }

  /** Writes this hardware's stock names (`LogAndStreamProtocol.restoreStockNames`). */
  restoreStockNames(): Promise<NamesResult> {
    return this.step(() => this.waitForEvent(EventType.NAMES_RESULT, STEP_MS, "the names write", (e) => e.names), () =>
      this.protocol.restoreStockNames(),
    );
  }

  /** Arms or disarms the reboot on disconnect (`LogAndStreamProtocol.setRebootOnDisconnect`). */
  setRebootOnDisconnect(arm: boolean): Promise<CommandResult> {
    return this.command(() => this.protocol.setRebootOnDisconnect(arm), "the reboot on disconnect");
  }

  /** The firmware's data-rate test for `durationMs`; resolves with its result. */
  dataRateTest(durationMs: number): Promise<DataRateResult> {
    return this.step(
      () =>
        this.waitForEvent(EventType.DATA_RATE_RESULT, durationMs + STEP_MS, "the data-rate test", (e) => ({
          ...e.dataRate,
          message: e.message,
        })),
      () => this.protocol.startDataRateTest(durationMs),
    );
  }

  /** Reads the battery now, also while streaming. */
  readBattery(): Promise<Battery> {
    return this.step(
      () => this.waitForEvent(EventType.BATTERY, STEP_MS, "the battery", (e) => e.battery),
      () => this.protocol.readBattery(),
    );
  }

  /** Reads the device's status now, also while streaming. */
  readStatus(): Promise<DeviceStatus> {
    return this.step(
      () => this.waitForEvent(EventType.STATUS, STEP_MS, "the status", (e) => e.status),
      () => this.protocol.readStatus(),
    );
  }

  /** Ends the session and the link. Anything still awaited is rejected. */
  async close(): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    clearTimeout(this.timer);
    this.failWaiters(new Error("the session was closed"));
    await this.writing;
    await this.link.close();
    this.protocol.close();
  }

  // --- Internals -----------------------------------------------------------------------------

  /** A configuration write: resolves with its CONFIGURATION_RESULT. */
  private configurationWrite(call: () => Output): Promise<ConfigurationResult> {
    return this.step(
      () =>
        this.waitForEvent(EventType.CONFIGURATION_RESULT, STEP_MS * 2, "the configuration write", (e) => ({
          complete: e.values[0] !== 0,
          samplingRate: e.values[1]!,
          message: e.message,
        })),
      call,
    );
  }

  private command(call: () => Output, what: string): Promise<CommandResult> {
    return this.step(
      () =>
        this.waitForEvent(EventType.COMMAND_RESULT, STEP_MS, what, (e) => ({
          complete: e.values[0] !== 0,
          message: e.message,
        })),
      call,
    );
  }

  private sdCall(call: () => Output, ms: number, what: string): Promise<SdResult> {
    return this.step(() => this.waitForEvent(EventType.SD_RESULT, ms, what, (e) => e.sd), call);
  }

  private loggingCall(call: () => Output): Promise<LoggingResult> {
    return this.step(
      () =>
        this.waitForEvent(EventType.LOGGING_RESULT, STEP_MS, "SD logging", (e) => ({
          complete: e.values[0] !== 0,
          message: e.message,
        })),
      call,
    );
  }

  /** Waits for a step's result, armed before the call that starts it, so no reply can be missed. */
  private step<T>(waitFor: () => Promise<T>, call: () => Output): Promise<T> {
    if (this.ended !== null) return Promise.reject(new Error(this.ended));
    if (this.closed) return Promise.reject(new Error("the session is closed"));
    const result = waitFor();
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
    for (const w of [...this.waiters]) if (w.check(null)) this.waiters.delete(w);
    if (this.protocol.state === State.FAILED) this.end("the protocol failed");
    this.schedule();
  }

  private onEvent(e: Event): void {
    this.handlers.onEvent?.(e, this);
    switch (e.type) {
      case EventType.SAMPLE:
        this.handlers.onSample?.(e.values, this);
        break;
      case EventType.INITIALISED:
        this.identity = e.message;
        break;
      case EventType.BATTERY:
        this.battery = e.battery;
        break;
      case EventType.STATUS:
        this.status = e.status;
        break;
      case EventType.ERROR:
      case EventType.LINK_LOST:
        this.end(e.message);
        return;
    }
    for (const w of [...this.waiters]) if (w.check(e)) this.waiters.delete(w);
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

  /** The session cannot go on: every wait fails, the link closes, and onEnded hears why. */
  private end(reason: string): void {
    if (this.ended !== null || this.closed) return;
    this.ended = reason;
    this.failWaiters(new Error(reason));
    this.handlers.onEnded?.(reason, this);
    void this.close();
  }

  private failWaiters(error: Error): void {
    for (const w of this.waiters) w.fail(error);
    this.waiters.clear();
  }

  private waitForState(states: State[], ms: number, what: string): Promise<void> {
    return this.wait<void>(ms, what, (event, resolve) => {
      if (event !== null || !states.includes(this.protocol.state)) return false;
      resolve();
      return true;
    });
  }

  private waitForEvent<K extends Event["type"], T>(
    type: K,
    ms: number,
    what: string,
    take: (event: Extract<Event, { type: K }>) => T,
  ): Promise<T> {
    return this.wait<T>(ms, what, (event, resolve) => {
      if (event?.type !== type) return false;
      resolve(take(event as Extract<Event, { type: K }>));
      return true;
    });
  }

  /** Waits for `settle` to settle it, failing after `ms`, or never for null. */
  private wait<T>(
    ms: number | null,
    what: string,
    settle: (event: Event | null, resolve: (value: T) => void) => boolean,
  ): Promise<T> {
    if (this.ended !== null) return Promise.reject(new Error(this.ended));
    if (this.closed) return Promise.reject(new Error("the session is closed"));
    return new Promise<T>((resolve, reject) => {
      const timeout =
        ms === null
          ? undefined
          : setTimeout(() => {
              this.waiters.delete(waiter);
              reject(new Error(`${what} did not finish within ${ms / 1000} s (the protocol is ${nameOf(State, this.protocol.state)})`));
            }, ms);
      const waiter: Waiter = {
        check: (event) =>
          settle(event, (value) => {
            clearTimeout(timeout);
            resolve(value);
          }),
        fail: (error) => {
          clearTimeout(timeout);
          reject(error);
        },
      };
      this.waiters.add(waiter);
    });
  }
}
