/** A listing that did not complete (`ShimmerSession.sdListAll`), with its result: the message, and the
 * firmware's FatFs status, by which a folder the card does not have (FR_NO_FILE 4, FR_NO_PATH 5)
 * is told from a listing that failed. */
export class SdListingError extends Error {
  /** The listing's result: not complete, with its status and message. */
  readonly result: SdResult;
  /** The path that was listed. */
  readonly path: string;
  /** The entries listed before it failed: 0 when the first page did. */
  readonly listed: number;

  constructor(path: string, result: SdResult, listed: number) {
    super(result.message);
    this.name = "SdListingError";
    this.path = path;
    this.result = result;
    this.listed = listed;
  }

  /** The firmware's FatFs status, null where the result has none. */
  get status(): number | null {
    return this.result.status;
  }
}

/**
 * One device on one link, through the protocol: the host every platform shares, so that an app
 * handles samples and states rather than bytes and timers.
 *
 *     const lib = await loadWasm(fetch("shimmer_host_core.wasm"));   // or new HostCore(core)
 *     const link = new BleLink(await requestShimmer());   // a browser's: the package's /web
 *     const session = new ShimmerSession(lib, link, { onSample: (values) => ... });
 *     await session.start();             // opens the link, then the handshake; READY
 *     await session.startStreaming();
 *     await session.stopStreaming();
 *     await session.close();
 *
 * `ShimmerSession` takes any `Link` (bindings/HOST.md), so the same host runs over a fake one:
 * `TraceSensor` answers from a recorded session, for an app with no hardware.
 */

import type { Configuration } from "./configuration.ts";
import { If820Update, type ModuleUpdateResult, type UpdateStep } from "../if820/update.ts";
import { callHost } from "../hostHandler.ts";
import type { HostCore } from "../library.ts";
import { UpdateChannelError, type Link } from "../link.ts";
import { EventType, State, monotonicMs, nameOf, type Battery, type Event, type Output } from "../types.ts";
import { LogAndStreamProtocol } from "./protocol.ts";
import {
  AudioStatus,
  AudioSupport,
  DataRate,
  DeviceStatus,
  EventChannelStatus,
  EventStreamResult,
  FactoryTestResult,
  NamesResult,
  SdResult,
  type Calibration,
  type CalibrationWarning,
  type Channel,
  type DeviceIdentity,
  type Names,
  type RewrittenRange,
  type SdEntry,
  type SrBoard,
  type Timeline,
} from "./types.ts";
import { srBoards } from "./expansionBoard.ts";

const message = (e: unknown): string => (e instanceof Error ? e.message : String(e));

/** What a handler throws is reported as an uncaught error, and the session carries on as if it had
 * returned. */
export interface SessionHandlers {
  /** Every event, as it happens, before the session acts on it: the event channel's records among
   * them (EVENT_RECORD), once `setEventStream` has opted in. */
  onEvent?: (event: Event, session: ShimmerSession) => void;
  /** Each sample: one value per channel, in the order of `session.channels`. */
  onSample?: (values: Float64Array, session: ShimmerSession) => void;
  /** The session ended without close(): the link dropped, or the protocol failed. */
  onEnded?: (reason: string, session: ShimmerSession) => void;
}

/** A session's handlers, and how its protocol starts out. */
export interface SessionOptions extends SessionHandlers {
  /** Whether the library sets the device's clock on its own, as the Java driver does: at the
   * handshake (unless the device is logging to its SD card) and before a logging start
   * (`LogAndStreamProtocol.setAutoClock`). True if not given; false leaves the device's clock alone
   * unless `setRealTimeClock` is called. */
  autoClock?: boolean;
  /** Whether the library keeps a quiet READY link awake with a status read
   * (`LogAndStreamProtocol.setKeepAlive`, C ABI 38). The link's own `keepAlive` if not given: off
   * for a BLE link, on for a byte stream. */
  keepAlive?: boolean;
  /** Whether a Shimmer3R's first command waits until nothing has been written to it for 2.5 s
   * (`LogAndStreamProtocol.setFirstStreamQuiet`, C ABI 40). The link's own `firstStreamQuiet` if
   * not given: on for a BLE link on macOS, off for any other. */
  firstStreamQuiet?: boolean;
  /** The checksum mode the handshake turns on (`LogAndStreamProtocol.setHandshakeCrcMode`): 0 none,
   * 1 or 2 bytes. 1 if not given, as the Java driver. A host that wants its own mode gives it here
   * rather than calling `setCrcMode` after `start`, which sends SET_CRC a second time. */
  handshakeCrcMode?: number;
  /** Whether a stream gets the RealTime channel, each sample's time on the device's clock in ms
   * since the Unix epoch, last of the channels (`LogAndStreamProtocol.setSensorClockTime`, C ABI
   * 32). False if not given. Given here, it is set before the handshake lists the channels. Call
   * `readRealTimeClock` before `startStreaming` to anchor the stream on the device's clock; without
   * a read, it is anchored on the host's (`timeline` says which). */
  sensorClockTime?: boolean;
}

/** How `factoryTest` reports as it goes, and how it is stopped. */
export interface FactoryTestOptions {
  /** Each part of the report as the library collects it (FACTORY_TEST_REPORT_TEXT), in order; joined,
   * they are the result's report. None after the result, or after `signal` aborts. */
  onText?: (text: string) => void;
  /** Stops waiting for the test: the promise rejects at once with the signal's reason. The firmware
   * cannot be stopped, so the device prints on and the session stays FACTORY_TESTING until its
   * report ends (or goes quiet for 10 s after TEST START, or its suite's time runs out and the rest
   * is swallowed), READY then by itself; `whenFactoryTestIdle` resolves
   * then. A call that needs READY made before then is refused: it rejects at once, with the
   * library's reason, and the session goes on. */
  signal?: AbortSignal;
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

/** What `updateModule` reports as it goes, and how it is stopped. What `onProgress` or `onStatus` throws is
 * reported as an uncaught error, and the update carries on. */
export interface ModuleUpdateOptions {
  /** The first write's size (512 if not given; 20 at the least). */
  firstChunk?: number;
  /** Bytes of the image the module has taken, of the whole. */
  onProgress?: (sent: number, total: number) => void;
  /** What the update is doing, to show. */
  onStatus?: (text: string) => void;
  /** Cancels it: before VERIFY the module is sent ABORT and keeps its firmware; after VERIFY the
   * update runs to its end. */
  signal?: AbortSignal;
}

/** How long a step may take before the session gives up waiting for it. */
const HANDSHAKE_MS = 30000;
const STEP_MS = 10000;
/** The free space is given 20 s by the protocol. */
const SD_FREE_SPACE_MS = 30000;

/** One call's own callback, called until it throws: what it threw is kept, for the call to reject with
 * once the device is done, as the session itself has to carry on. */
class CallsBack {
  threw: { readonly error: unknown } | null = null;

  call(callback: () => void): void {
    if (this.threw) return;
    try {
      callback();
    } catch (error) {
      this.threw = { error };
    }
  }
}

/** Why the library did not send a call, where it refused it: the call wrote nothing, and its
 * DISCARDED says why (the session's state cannot take it, or the device lacks what it needs). No
 * reply will come. */
function refusal(out: Output): string | undefined {
  if (out.writes.length > 0) return undefined;
  for (const e of out.events) if (e.type === EventType.DISCARDED) return e.message;
  return undefined;
}

interface Waiter {
  /** Settles it from an event, or from the state; true when it did. */
  check(event: Event | null): boolean;
  fail(error: Error): void;
}

/**
 * One device on one link, through the protocol: the handshake, streaming, configuration, the
 * data-rate test, the factory test, battery, status, the device's clock, the event channel and audio
 * recording, each a promise. It drives the protocol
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

  private readonly lib: HostCore;
  private readonly handlers: SessionOptions;
  private timer: ReturnType<typeof setTimeout> | undefined;
  /** The Bluetooth module's update under way: it cancels it. */
  private updating: (() => void) | null = null;
  /** The session ended while the update ran: closed once it has ended. */
  private closeAfterUpdate = false;
  private writing: Promise<void> = Promise.resolve();
  private readonly waiters = new Set<Waiter>();
  private ended: string | null = null;
  private started = false;
  private closed = false;

  /** A session over `link`, which `start()` opens. */
  constructor(lib: HostCore, link: Link, handlers: SessionOptions = {}) {
    this.lib = lib;
    this.link = link;
    this.handlers = handlers;
    this.protocol = new LogAndStreamProtocol(lib);
    if (handlers.autoClock !== undefined) this.protocol.setAutoClock(handlers.autoClock);
    this.protocol.setKeepAlive(handlers.keepAlive ?? link.keepAlive ?? true);
    this.protocol.setFirstStreamQuiet(handlers.firstStreamQuiet ?? link.firstStreamQuiet ?? false);
    if (handlers.handshakeCrcMode !== undefined) this.protocol.setHandshakeCrcMode(handlers.handshakeCrcMode);
    if (handlers.sensorClockTime !== undefined) this.protocol.setSensorClockTime(handlers.sensorClockTime);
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

  /** Starts streaming and logging to the SD card together
   * (`LogAndStreamProtocol.startStreamingAndLogging`, START_SDBT); resolves once the device is
   * streaming. The device logs only if it can, so read its status (`readStatus`) to know. Firmware
   * that refuses a start it cannot log for (a NACK) starts nothing, not even the stream, and the
   * session is READY again: that rejects at once, with the LOGGING_RESULT's message. Rejects at once
   * too, with the library's words, when the firmware has no START_SDBT, and nothing is sent. */
  startStreamingAndLogging(): Promise<void> {
    return this.step(
      () =>
        this.wait<void>(STEP_MS, "the stream and logging to start", (event, resolve, reject) => {
          if (event?.type === EventType.LOGGING_RESULT) {
            reject(new Error(event.message));
            return true;
          }
          if (event !== null || this.protocol.state !== State.STREAMING) return false;
          resolve();
          return true;
        }),
      () => this.protocol.startStreamingAndLogging(),
    );
  }

  /** Stops streaming and logging together (`LogAndStreamProtocol.stopStreamingAndLogging`,
   * STOP_SDBT), whichever of the two runs. While streaming, resolves once the device is READY
   * again, as `stopStreaming` does. From READY it stops logging alone, and resolves once the device
   * has acknowledged that, or rejects with the LOGGING_RESULT's message if it did not (unanswered,
   * or not sent). Rejects with the library's words when the firmware has no STOP_SDBT, and nothing
   * is sent. */
  stopStreamingAndLogging(): Promise<void> {
    const streaming = this.state === State.STREAMING;
    return this.step(
      () =>
        this.wait<void>(STEP_MS, "the stream and logging to stop", (event, resolve, reject) => {
          if (!streaming) {
            if (event?.type !== EventType.LOGGING_RESULT) return false;
            if (event.values[0] !== 0) resolve();
            else reject(new Error(event.message));
            return true;
          }
          if (event !== null || this.protocol.state !== State.READY) return false;
          resolve();
          return true;
        }),
      () => this.protocol.stopStreamingAndLogging(),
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

  /** Puts `data` into the device's configuration at `address` (0 its first byte) and writes the
   * whole configuration as `writeConfiguration` does (`LogAndStreamProtocol.writeConfigurationMemory`);
   * resolves with what was written. Bytes that do not lie inside the configuration fail the
   * protocol, as a configuration of another length does for `writeConfiguration`. */
  writeConfigurationMemory(address: number, data: Uint8Array): Promise<ConfigurationResult> {
    return this.configurationWrite(() => this.protocol.writeConfigurationMemory(address, data));
  }

  /** Sets what the device runs by setting commands, not a configuration write (`LogAndStreamProtocol.writeRunningSettings`,
   * C ABI 35): the sampling rate, the enabled sensors' three bytes, the GSR range and the internal
   * expansion power, each by its own setting command and only if it differs. The channels are then
   * the device's own again; the firmware copies each value into its configuration image, and
   * `configuration` is not changed, so an edit made from it is made against what the device held before
   * (`readConfiguration` takes it afresh). Resolves with the library's result; it is not complete if the device
   * refuses (it logs to its SD card). */
  writeRunningSettings(settings: {
    rateHz?: number;
    sensors?: Uint8Array;
    gsrRange?: number;
    internalExpPower?: boolean;
  }): Promise<ConfigurationResult> {
    return this.configurationWrite(() => this.protocol.writeRunningSettings(settings));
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

  /** Writes a calibration dump the host built, in `calibrationDump`'s form
   * (`LogAndStreamProtocol.writeCalibrationDump`); resolves with what was written, as
   * `writeCalibration` does. */
  writeCalibrationDump(bytes: Uint8Array): Promise<ConfigurationResult> {
    return this.configurationWrite(() => this.protocol.writeCalibrationDump(bytes));
  }

  /** The configuration bytes the firmware rewrites on a write
   * (`LogAndStreamProtocol.configRewrittenRanges`). */
  get configRewrittenRanges(): RewrittenRange[] {
    return this.protocol.configRewrittenRanges;
  }

  /** The configuration bytes the device holds (`LogAndStreamProtocol.configuration`). */
  get configuration(): Uint8Array<ArrayBuffer> {
    return this.protocol.configuration;
  }

  /** The device's calibration dump as last read (`LogAndStreamProtocol.calibrationDump`); null while
   * none is held. */
  get calibrationDump(): Uint8Array<ArrayBuffer> | null {
    return this.protocol.calibrationDump;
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

  /** What to tell a person about the device's calibrations
   * (`LogAndStreamProtocol.calibrationWarnings`): empty until the handshake has read them. */
  get calibrationWarnings(): CalibrationWarning[] {
    return this.protocol.calibrationWarnings;
  }

  /** How the stream's RealTime values were placed (`LogAndStreamProtocol.timeline`, C ABI 32), with
   * the `sensorClockTime` option on: null until a stream's first sample. */
  get timeline(): Timeline | null {
    return this.protocol.timeline;
  }

  /** The configuration the device holds, to edit (`LogAndStreamProtocol.editConfiguration`); write
   * its bytes with `writeConfiguration`, and close it when done. Take it afresh after
   * `probeEventChannel` and `probeAudio`, which decide which of its settings the device has, and
   * make the firmware's checks on it before writing (`Configuration.applyFirmwareRules`, with this
   * session's `protocol`). */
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

  /** Sets the device's clock to now (`LogAndStreamProtocol.setRealTimeClock`), or to `atMs`,
   * milliseconds since the Unix epoch (`LogAndStreamProtocol.setRealTimeClockAt`, C ABI 27);
   * resolves once the command is sent. Its ACK is the protocol's: one that never comes fails it,
   * and ends the session. Rejects, sending nothing, for an `atMs` that is not a whole number from
   * 0. */
  async setRealTimeClock(atMs?: number): Promise<void> {
    await this.step(
      async () => undefined,
      () => (atMs === undefined ? this.protocol.setRealTimeClock() : this.protocol.setRealTimeClockAt(atMs)),
    );
    await this.writing;
  }

  /** Asks the device for its channels again (`LogAndStreamProtocol.inquire`, C ABI 27): resolves
   * with the inquiry reply it gave (`LogAndStreamProtocol.inquiryResponse`: its payload after the
   * opcode, without the checksum) once the session is READY again, with `channels` as the reply
   * gives them. Rejects with the result's message if the inquiry did not finish. */
  inquire(): Promise<Uint8Array<ArrayBuffer>> {
    return this.readAgain(
      () => this.protocol.inquire(),
      0x01,
      STEP_MS,
      "the inquiry",
      () => this.protocol.inquiryResponse,
    );
  }

  /** Reads the device's calibration dump again (`LogAndStreamProtocol.readCalibrationDump`, C ABI
   * 27): resolves with the dump (`calibrationDump`: its two length bytes, then the rest) once the
   * session is READY again, the calibrations in use taken from it. Rejects with the result's
   * message when no whole dump was read: its length reads more than a dump holds (an erased
   * calibration memory), the firmware has none (a Shimmer3 before LogAndStream v0.6.7, sent
   * nothing), or it did not finish. */
  readCalibrationDump(): Promise<Uint8Array<ArrayBuffer>> {
    return this.readAgain(
      () => this.protocol.readCalibrationDump(),
      0x9a,
      STEP_MS * 2,
      "the calibration dump read",
      () => this.protocol.calibrationDump,
    );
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
   * it. `onText` gets the report as it comes (C ABI 27), and is called no more once it throws: the
   * promise then rejects with that, once the test is over. `signal` stops waiting for it, while the
   * device finishes its report (`FactoryTestOptions`, `whenFactoryTestIdle`). */
  factoryTest(suite: number, { onText, signal }: FactoryTestOptions = {}): Promise<FactoryTestResult> {
    if (signal?.aborted) return Promise.reject(signal.reason);
    let result: FactoryTestResult | null = null;
    const text = new CallsBack();
    return this.step(
      () =>
        this.wait<FactoryTestResult>(
          FACTORY_TEST_MS,
          "the factory test",
          (event, resolve, reject) => {
            if (event?.type === EventType.FACTORY_TEST_REPORT_TEXT) text.call(() => onText?.(event.message));
            if (event?.type === EventType.FACTORY_TEST_RESULT) result = FactoryTestResult.of(event);
            if (result === null || this.protocol.state === State.FACTORY_TESTING) return false;
            if (text.threw) reject(text.threw.error);
            else resolve(result);
            return true;
          },
          signal,
        ),
      () => this.protocol.startFactoryTest(suite),
    );
  }

  /** Resolves once no factory test holds the link: at once if the session is not FACTORY_TESTING,
   * otherwise once it is READY again (the report ended, or what was left of it was swallowed), or
   * the session has ended. Never rejects. After a `factoryTest` whose `signal` aborted, await this
   * before a call that needs READY. */
  whenFactoryTestIdle(): Promise<void> {
    if (this.ended !== null || this.closed || this.protocol.state !== State.FACTORY_TESTING) {
      return Promise.resolve();
    }
    return new Promise<void>((resolve) => {
      this.waiters.add({
        check: () => {
          if (this.protocol.state === State.FACTORY_TESTING) return false;
          resolve();
          return true;
        },
        fail: () => resolve(),
      });
    });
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

  /** The boards to offer when programming this device's SR number, for its hardware
   * (`srBoards`); a hardware not yet identified is offered the Shimmer3's. */
  srBoards(): SrBoard[] {
    return srBoards(this.lib, this.protocol.deviceIdentity?.hardwareVersion ?? 0);
  }

  /** The link's checksum mode in force (`LogAndStreamProtocol.crcMode`): 0 off, or the bytes each
   * frame from the device carries. */
  get crcMode(): number {
    return this.protocol.crcMode;
  }

  /** Frames the link's checksum has failed since the mode was set (`LogAndStreamProtocol.crcFailures`). */
  get crcFailures(): number {
    return this.protocol.crcFailures;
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

  /** Every entry of a directory, asked for 16 at a time until none follow; rejects with an
   * `SdListingError` for a listing that is not complete, which carries its result and the
   * firmware's status. */
  async sdListAll(path: string): Promise<SdEntry[]> {
    const entries: SdEntry[] = [];
    for (;;) {
      const r = await this.sdListDirectory(path, entries.length);
      if (!r.complete) throw new SdListingError(path, r, entries.length);
      entries.push(...r.entries);
      if (r.figures[1] !== 1 || r.entries.length === 0) return entries;
    }
  }

  /** A file's or directory's size and date (`LogAndStreamProtocol.sdFileInfo`). */
  sdFileInfo(path: string): Promise<SdResult> {
    return this.sdCall(() => this.protocol.sdFileInfo(path), STEP_MS, `the SD file ${path}`);
  }

  /** Deletes a file or an empty directory inside data/, or events/ and audio/ on firmware that
   * writes them (`LogAndStreamProtocol.sdDelete`). */
  sdDelete(path: string): Promise<SdResult> {
    return this.sdCall(() => this.protocol.sdDelete(path), STEP_MS, `the SD delete of ${path}`);
  }

  /** Downloads a file from `offset` to its end (`LogAndStreamProtocol.sdDownload`): `onData` gets
   * each verified run of bytes, in order, with its offset in the file; resolves with the result
   * once READY again. The protocol ends every download itself (a stalled window is asked for
   * again, three times in a row at most), so this does not time out. `sdAbort` stops it. So does
   * `onData` throwing, as the file is then not whole: the promise rejects with that. */
  sdDownload(
    path: string,
    { offset = 0, onData }: { offset?: number; onData?: (offset: number, bytes: Uint8Array<ArrayBuffer>) => void } = {},
  ): Promise<SdResult> {
    let result: SdResult | null = null;
    const data = new CallsBack();
    return this.step(
      () =>
        this.wait<SdResult>(null, `the SD download of ${path}`, (event, resolve, reject) => {
          if (event?.type === EventType.SD_DATA && !data.threw) {
            data.call(() => onData?.(event.offset, event.bytes));
            if (data.threw) this.sdAbort();
          }
          if (event?.type === EventType.SD_RESULT) result = SdResult.of(event);
          if (result === null || this.protocol.state === State.TRANSFERRING) return false;
          if (data.threw) reject(data.threw.error);
          else resolve(result);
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
    return this.step(() => this.waitForEvent(EventType.NAMES_RESULT, STEP_MS, "the names read", (e) => NamesResult.of(e)), () =>
      this.protocol.readNames(),
    );
  }

  /** Reads the device's whole configuration memory again and replaces the held copy
   * (`LogAndStreamProtocol.readConfiguration`, C ABI 34): `configuration` is then what the device
   * holds. Resolves with the library's result, whose message says how many bytes differ from what
   * was held; it is not complete if the device refuses (a Shimmer3 before LogAndStream v0.5.4).
   * Nothing is written. */
  readConfiguration(): Promise<CommandResult> {
    return this.command(() => this.protocol.readConfiguration(), "the configuration read");
  }

  /** Writes the device's names and reads them back (`LogAndStreamProtocol.writeNames`). */
  writeNames(names: Names): Promise<NamesResult> {
    return this.step(() => this.waitForEvent(EventType.NAMES_RESULT, STEP_MS, "the names write", (e) => NamesResult.of(e)), () =>
      this.protocol.writeNames(names),
    );
  }

  /** Writes this hardware's stock names (`LogAndStreamProtocol.restoreStockNames`). */
  restoreStockNames(): Promise<NamesResult> {
    return this.step(() => this.waitForEvent(EventType.NAMES_RESULT, STEP_MS, "the names write", (e) => NamesResult.of(e)), () =>
      this.protocol.restoreStockNames(),
    );
  }

  /** Arms or disarms the reboot on disconnect (`LogAndStreamProtocol.setRebootOnDisconnect`). */
  setRebootOnDisconnect(arm: boolean): Promise<CommandResult> {
    return this.command(() => this.protocol.setRebootOnDisconnect(arm), "the reboot on disconnect");
  }

  /** Sets the link's checksum mode, 0 off, 1 or 2 bytes (`LogAndStreamProtocol.setCrcMode`);
   * resolves with its result, which is not complete, and nothing sent, for a mode the firmware does
   * not take. */
  setCrcMode(mode: number): Promise<CommandResult> {
    return this.command(() => this.protocol.setCrcMode(mode), "the checksum mode");
  }

  /** Reads `length` bytes of the configuration memory from `address` (0 its first byte;
   * `LogAndStreamProtocol.readConfigurationMemory`); resolves with them. Rejects with the result's
   * message if the read is not complete. */
  readConfigurationMemory(address: number, length: number): Promise<Uint8Array<ArrayBuffer>> {
    return this.memoryRead(
      () => this.protocol.readConfigurationMemory(address, length),
      "the configuration memory read",
    );
  }

  /** Reads `length` bytes of the expansion board's EEPROM from host `offset` (0 to 2031;
   * `LogAndStreamProtocol.readExpansionBoardMemory`); resolves with them. Rejects with the
   * result's message if the read is not complete. */
  readExpansionBoardMemory(offset: number, length: number): Promise<Uint8Array<ArrayBuffer>> {
    return this.memoryRead(
      () => this.protocol.readExpansionBoardMemory(offset, length),
      "the expansion board memory read",
    );
  }

  /** Writes `data` to the expansion board's EEPROM at host `offset`
   * (`LogAndStreamProtocol.writeExpansionBoardMemory`); resolves with its result, complete or not.
   * Nothing is read back. */
  writeExpansionBoardMemory(offset: number, data: Uint8Array): Promise<CommandResult> {
    return this.command(
      () => this.protocol.writeExpansionBoardMemory(offset, data),
      "the expansion board memory write",
    );
  }

  /** Programs the board's identity, its SR number (`LogAndStreamProtocol.writeExpansionBoard`);
   * resolves with its result, complete only if the board read back is the one written. Throws for a
   * value that is not a byte. */
  writeExpansionBoard(boardId: number, revision: number, specialRevision: number): Promise<CommandResult> {
    return this.command(
      () => this.protocol.writeExpansionBoard(boardId, revision, specialRevision),
      "the SR number write",
    );
  }

  /** The firmware's data-rate test for `durationMs`; resolves with its result. */
  dataRateTest(durationMs: number): Promise<DataRateResult> {
    return this.step(
      () =>
        this.waitForEvent(EventType.DATA_RATE_RESULT, durationMs + STEP_MS, "the data-rate test", (e) => ({
          ...DataRate.of(e),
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

  /** Reads the device's status now, also while streaming: the one `status` then holds. */
  readStatus(): Promise<DeviceStatus> {
    return this.step(
      // The event is handled, `status` set from it, before a waiter sees it.
      () => this.waitForEvent(EventType.STATUS, STEP_MS, "the status", (e) => this.status ?? DeviceStatus.of(e)),
      () => this.protocol.readStatus(),
    );
  }

  /** Whether the firmware has the event channel (`LogAndStreamProtocol.eventChannel`); null until
   * `probeEventChannel` has asked. */
  get eventChannel(): boolean | null {
    return this.protocol.eventChannel;
  }

  /** Whether the firmware records audio (`LogAndStreamProtocol.audio`); null until `probeAudio` has
   * asked. */
  get audio(): boolean | null {
    return this.protocol.audio;
  }

  /** Asks whether the firmware has the event channel, changing nothing
   * (`LogAndStreamProtocol.probeEventChannel`); resolves with its result, and `eventChannel` then
   * answers. */
  probeEventChannel(): Promise<EventStreamResult> {
    return this.step(
      () => this.waitForEvent(EventType.EVENT_STREAM_RESULT, STEP_MS, "the event channel probe", (e) => EventStreamResult.of(e)),
      () => this.protocol.probeEventChannel(),
    );
  }

  /** Opts this link in to the event channel's records, or out
   * (`LogAndStreamProtocol.setEventStream`); resolves with its result. Each record then comes to
   * `onEvent` as an EVENT_RECORD, whatever the device is doing, until the opt-out or the end of the
   * link. */
  setEventStream(enabled: boolean): Promise<EventStreamResult> {
    return this.step(
      () => this.waitForEvent(EventType.EVENT_STREAM_RESULT, STEP_MS, "the event stream", (e) => EventStreamResult.of(e)),
      () => this.protocol.setEventStream(enabled),
    );
  }

  /** Reads the event channel's status (`LogAndStreamProtocol.readEventChannelStatus`). Rejects,
   * with the library's reason, where the device has not said it has the event channel: nothing is
   * sent. */
  readEventChannelStatus(): Promise<EventChannelStatus> {
    return this.statusRead(
      EventType.EVENT_CHANNEL_STATUS,
      "the event channel's status",
      () => this.protocol.readEventChannelStatus(),
      (e) => EventChannelStatus.of(e),
    );
  }

  /** Asks whether the firmware records audio (`LogAndStreamProtocol.probeAudio`); resolves with
   * what it found, and `audio` then answers. */
  probeAudio(): Promise<AudioSupport> {
    return this.step(
      () => this.waitForEvent(EventType.AUDIO_SUPPORT, STEP_MS, "the audio probe", (e) => AudioSupport.of(e)),
      () => this.protocol.probeAudio(),
    );
  }

  /** Reads the audio recorder's status (`LogAndStreamProtocol.readAudioStatus`). Rejects, with the
   * library's reason, where the device has not said it records audio: nothing is sent. */
  readAudioStatus(): Promise<AudioStatus> {
    return this.statusRead(
      EventType.AUDIO_STATUS,
      "the audio recorder's status",
      () => this.protocol.readAudioStatus(),
      (e) => AudioStatus.of(e),
    );
  }

  /**
   * Updates the Bluetooth module of a Shimmer3R on LogAndStream v1.01.022 or later with `image` (an
   * IF820 OTA image), over the link's update channel, as bindings/HOST.md describes: resolves with
   * the update's result, complete or not. Refused before anything is sent unless the session is
   * READY with nothing under way and the link has an update channel. While it runs every other
   * command is refused. Once the update has dropped the link (one that stalled on large writes), or
   * the module has taken the image (it restarts, dropping the link), the session is over: open a
   * new one to see the new module.
   */
  updateModule(image: Uint8Array | ArrayBuffer, options: ModuleUpdateOptions = {}): Promise<ModuleUpdateResult> {
    if (this.ended !== null) return Promise.reject(new Error(this.ended));
    if (this.closed) return Promise.reject(new Error("the session is closed"));
    if (this.updating) return Promise.reject(new Error("the Bluetooth module's update is running"));
    if (this.protocol.state !== State.READY || this.waiters.size > 0) {
      const state = nameOf(State, this.protocol.state);
      return Promise.reject(new Error(`the update needs the device READY with nothing under way (the protocol is ${state})`));
    }
    const unsupported = this.protocol.if820Unsupported();
    if (unsupported !== null) return Promise.reject(new Error(unsupported));
    const channel = this.link.moduleUpdate?.() ?? null;
    if (!channel) return Promise.reject(new Error(`this link (${this.link.description}) has no Bluetooth module update channel`));
    let update: If820Update;
    try {
      update = new If820Update(this.lib, new Uint8Array(image), options.firstChunk ?? 0);
    } catch (e) {
      return Promise.reject(e);
    }
    // The protocol rests: nothing of its own goes out beside the update's writes.
    clearTimeout(this.timer);
    return new Promise<ModuleUpdateResult>((resolve) => {
      let timer: ReturnType<typeof setTimeout> | undefined;
      let done = false;
      const now = monotonicMs;
      const finish = (result: ModuleUpdateResult): void => {
        done = true;
        clearTimeout(timer);
        options.signal?.removeEventListener("abort", onAbort);
        void channel.close();
        update.close();
        this.updating = null;
        if (this.closeAfterUpdate) void this.close();
        else this.schedule();
        resolve(result);
      };
      /** The update's next steps, unless it has ended: a channel's late news reaches nothing. */
      const feed = (next: () => UpdateStep[]): void => {
        if (done) return;
        for (const s of next()) {
          switch (s.kind) {
            case "open":
            case "reconnect": {
              const attempt = s.attempt;
              const opening = s.kind === "open" ? channel.open(onStatus, onLost) : channel.reconnect();
              opening.then(
                (service) => feed(() => update.opened(attempt, service, now())),
                (e: unknown) => {
                  const transient = e instanceof UpdateChannelError ? e.transient : true;
                  feed(() => update.openFailed(attempt, message(e), transient, now()));
                },
              );
              break;
            }
            case "drop":
              channel.drop();
              break;
            case "write": {
              const id = s.id;
              channel.write(s.toData, s.bytes).then(
                () => feed(() => update.written(id, true, now())),
                () => feed(() => update.written(id, false, now())),
              );
              break;
            }
            case "progress":
              callHost(() => options.onProgress?.(s.sent, s.total));
              break;
            case "status":
              callHost(() => options.onStatus?.(s.text));
              break;
            case "finished":
              finish(s.result);
              return;
          }
        }
        clearTimeout(timer);
        const deadline = update.nextDeadline;
        if (deadline !== null) timer = setTimeout(() => feed(() => update.tick(now())), Math.max(0, deadline - now()));
      };
      const onStatus = (status: number): void => feed(() => update.status(status, now()));
      const onLost = (): void => feed(() => update.linkLost(now()));
      const onAbort = (): void => feed(() => update.cancel(now()));
      this.updating = onAbort;
      options.signal?.addEventListener("abort", onAbort, { once: true });
      feed(() => update.start(now()));
      if (options.signal?.aborted) onAbort();
    });
  }

  /** Ends the session and the link. Anything still awaited is rejected; a module update under way
   * is cancelled. */
  async close(): Promise<void> {
    this.updating?.();
    if (this.closed) return;
    this.closed = true;
    clearTimeout(this.timer);
    this.failWaiters(new Error("the session was closed"));
    this.link.willClose?.();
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

  /** An inquiry or calibration dump read again: resolves with what `held` then gives, or rejects with
   * its COMMAND_RESULT's message if that is not complete. */
  private readAgain(
    call: () => Output,
    opcode: number,
    ms: number,
    what: string,
    held: () => Uint8Array<ArrayBuffer> | null,
  ): Promise<Uint8Array<ArrayBuffer>> {
    return this.step(
      () =>
        this.wait<Uint8Array<ArrayBuffer>>(ms, what, (event, resolve, reject) => {
          if (event?.type !== EventType.COMMAND_RESULT || event.values[1] !== opcode) return false;
          const bytes = held();
          if (event.values[0] === 0 || bytes === null) reject(new Error(event.message));
          else resolve(bytes);
          return true;
        }),
      call,
    );
  }

  /** A read by address: resolves with the bytes it read (`LogAndStreamProtocol.memoryRead`, a copy),
   * or rejects with its COMMAND_RESULT's message if that is not complete. */
  private memoryRead(call: () => Output, what: string): Promise<Uint8Array<ArrayBuffer>> {
    return this.step(
      () =>
        this.wait<Uint8Array<ArrayBuffer>>(STEP_MS, what, (event, resolve, reject) => {
          if (event?.type !== EventType.COMMAND_RESULT) return false;
          const read = this.protocol.memoryRead;
          if (event.values[0] === 0 || read === null) reject(new Error(event.message));
          else resolve(read.bytes);
          return true;
        }),
      call,
    );
  }

  private sdCall(call: () => Output, ms: number, what: string): Promise<SdResult> {
    return this.step(() => this.waitForEvent(EventType.SD_RESULT, ms, what, (e) => SdResult.of(e)), call);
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

  /** A status the library reads only once the device has said it has what is read: where it has
   * not, the call sends nothing and its own DISCARDED says why, which the promise rejects with. */
  private statusRead<K extends Event["type"], T>(
    type: K,
    what: string,
    call: () => Output,
    take: (event: Extract<Event, { type: K }>) => T,
  ): Promise<T> {
    return this.step(
      () =>
        this.wait<T>(STEP_MS, what, (event, resolve) => {
          if (event?.type !== type) return false;
          resolve(take(event as Extract<Event, { type: K }>));
          return true;
        }),
      call,
    );
  }

  /** Waits for a step's result, armed before the call's output is applied, so no reply can be
   * missed. The call is made first, so that one that throws (a value it does not take) leaves
   * nothing waiting to fail later. A call the library refused (it wrote nothing, and its DISCARDED
   * says why: the session's state cannot take it, or the device lacks what it needs) rejects at
   * once with that reason, and the session goes on. */
  private step<T>(waitFor: () => Promise<T>, call: () => Output): Promise<T> {
    if (this.ended !== null) return Promise.reject(new Error(this.ended));
    if (this.closed) return Promise.reject(new Error("the session is closed"));
    if (this.updating) return Promise.reject(new Error("the Bluetooth module's update is running"));
    const out = call();
    const refused = refusal(out);
    if (refused !== undefined) {
      this.apply(out);
      return Promise.reject(new Error(refused));
    }
    const result = waitFor();
    this.apply(out);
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
    callHost(() => this.handlers.onEvent?.(e, this));
    switch (e.type) {
      case EventType.SAMPLE:
        callHost(() => this.handlers.onSample?.(e.values, this));
        break;
      case EventType.INITIALISED:
        this.identity = e.message;
        break;
      case EventType.BATTERY:
        this.battery = e.battery;
        break;
      case EventType.STATUS:
        this.status = DeviceStatus.of(e);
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
    if (this.closed || this.updating) return;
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
    callHost(() => this.handlers.onEnded?.(reason, this));
    // An update runs on: it may have dropped the link itself, and reconnects on its own. The link
    // is closed once it has ended.
    if (this.updating) this.closeAfterUpdate = true;
    else void this.close();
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

  /** Waits for `settle` to settle it, failing after `ms`, or never for null; `signal` stops the
   * wait, rejecting with its reason. */
  private wait<T>(
    ms: number | null,
    what: string,
    settle: (event: Event | null, resolve: (value: T) => void, reject: (error: unknown) => void) => boolean,
    signal?: AbortSignal,
  ): Promise<T> {
    if (this.ended !== null) return Promise.reject(new Error(this.ended));
    if (this.closed) return Promise.reject(new Error("the session is closed"));
    return new Promise<T>((resolve, reject) => {
      const done = (): void => {
        clearTimeout(timeout);
        signal?.removeEventListener("abort", onAbort);
      };
      const timeout =
        ms === null
          ? undefined
          : setTimeout(() => {
              this.waiters.delete(waiter);
              done();
              reject(new Error(`${what} did not finish within ${ms / 1000} s (the protocol is ${nameOf(State, this.protocol.state)})`));
            }, ms);
      const fail = (error: unknown): void => {
        done();
        reject(error);
      };
      const onAbort = (): void => {
        this.waiters.delete(waiter);
        fail(signal?.reason);
      };
      const waiter: Waiter = {
        check: (event) =>
          settle(
            event,
            (value) => {
              done();
              resolve(value);
            },
            fail,
          ),
        fail,
      };
      this.waiters.add(waiter);
      signal?.addEventListener("abort", onAbort, { once: true });
    });
  }
}
