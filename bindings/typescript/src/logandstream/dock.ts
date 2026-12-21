/** The dock protocol (C ABI 17), from the shimmer-host-core library through its C ABI. */

import { Configuration } from "./configuration.ts";
import {
  calibrationValuesFrom,
  type Calibration,
  type CalibrationSource,
  type CalibrationWarning,
  type DeviceIdentity,
  type NameField,
  type NameRecord,
  type Names,
  type RewrittenRange,
} from "./types.ts";
import { DEVICE_ITEMS, boardValues, check, type Core, type Handle } from "../core.ts";
import {
  EventType,
  batteryFrom,
  monotonicMs,
  wallMs,
  type Event,
  type Output,
  type State,
} from "../types.ts";
import type { HostCore } from "../library.ts";

type Times = [monotonicMs?: number, wallMs?: number];

/** The expansion board memory the dock reaches: host offsets 0 to 2031. */
export const EXPANSION_BOARD_MEMORY_SIZE = 2032;
/** Where the name record is in that memory, and its size. */
export const NAME_RECORD_OFFSET = 1936;
export const NAME_RECORD_SIZE = 80;
/** The docked calibration's flags' bit 0 (C ABI 48): undocking writes the image in RAM over the
 * card's calibration file (`DockCalibrationDump.ramNewer`). */
export const CALIBRATION_RAM_NEWER = 1;
/** The most calibration image a unit holds in RAM, in bytes (C ABI 48). */
export const CALIBRATION_RAM_SIZE = 1024;

/**
 * The dock protocol: what a Shimmer3R speaks over its USB-C port, and a docked Shimmer3 over its
 * dock's UART, as the Java driver's CommsProtocolWiredShimmerViaDock speaks it. A different protocol
 * from the Bluetooth one, with no streaming: the device's identity, its configuration, battery and
 * clock, its expansion board's memory (where its names are), the Bluetooth module's version and the
 * factory self-test.
 *
 * Driven as `LogAndStreamProtocol` is: the host opens the serial port (bindings/HOST.md), calls
 * `connect()`, passes every chunk it reads to `receive()`, calls `tick()` when `nextDeadline` is due,
 * writes each of `Output.writes` as one write, and calls `linkLost()` when the port goes. Every
 * request ends with one DOCK_RESULT (`dock`), in the order made; calls made while one is under way
 * wait their turn. Both clocks default to now.
 *
 * One object serves one port; close it when done (or `using` it).
 */
export class DockProtocol {
  private readonly core: Core;
  private d: Handle;

  /** The dock protocol for one serial port: a Shimmer3R's USB-C port, or a Shimmer3's dock. Close
   * it when done. */
  constructor(lib: HostCore) {
    const core = lib.core;
    this.core = core;
    this.d = core.logandstreamDockNew();
  }

  // --- Calls from the host -------------------------------------------------------------------

  /** Call once the port is open: identifies the device (its MAC, asked twice if need be, its
   * versions and expansion board) and reads its configuration; INITIALISED and READY, or an ERROR
   * and FAILED. */
  connect(...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockConnect(d, m, w), t);
  }

  /** Bytes read from the port, in the order they arrived. */
  receive(data: Uint8Array, ...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockReceive(d, data, m, w), t);
  }

  /** Call when `nextDeadline` is due: a reply not come in 500 ms ends its request. */
  tick(...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockTick(d, m, w), t);
  }

  /** The port went: every request not yet ended ends unfinished; DISCONNECTED for good. */
  linkLost(reason: string, ...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockLinkLost(d, reason, m, w), t);
  }

  /** READ BAT VALUE, as the Java driver's readBattStatus: a BATTERY, then its result. */
  readBattery(...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockReadBattery(d, m, w), t);
  }

  /** READ CURR_LOCAL_TIME, as the Java driver's readCurrentTime: a REAL_TIME_CLOCK, then its result. */
  readRealTimeClock(...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockReadRealTimeClock(d, m, w), t);
  }

  /** Sets the device's clock to `wallMs` when the frame is sent (WRITE RTC_CFG_TIME). */
  setRealTimeClock(...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockSetRealTimeClock(d, m, w), t);
  }

  /** Reads the configuration again, as `connect()` reads it, into `configuration`. */
  readConfiguration(...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockReadConfiguration(d, m, w), t);
  }

  /** Writes the device's whole configuration as the host built it (`editConfiguration()`): the
   * 128-byte chunks that differ from what it holds, then read back. Its result counts the chunks
   * written and the bytes the device stored otherwise. Bytes of another length fail the protocol.
   *
   * From C ABI 31 the device's clock is set to the wall clock first (WRITE RTC_CFG_TIME, stamped
   * when sent), as Consensys writes a docked device's configuration, even when no chunk differs;
   * if the device does not acknowledge the clock, no chunk is sent. The result's message then
   * starts "the clock set to the wall clock, then " or "the clock not set, so ". Turn it off with
   * `setClockWithConfiguration(false)`; a write takes the setting as it is when called. */
  writeConfiguration(bytes: Uint8Array, ...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockWriteConfiguration(d, bytes, m, w), t);
  }

  /** Whether `writeConfiguration` sets the device's clock first (C ABI 31), as Consensys does.
   * True unless turned off. */
  get clockWithConfiguration(): boolean {
    return this.core.logandstreamDockClockWithConfiguration(this.handle()) === 1;
  }

  /** Turns the clock setting before a configuration write off (false) or back on (C ABI 31). It
   * sends nothing and can change at any time: a write takes the setting as it is when it is called,
   * so changing it after the call leaves that write as it was. */
  setClockWithConfiguration(on: boolean): void {
    check(this.core.logandstreamDockSetClockWithConfiguration(this.handle(), on), "dock");
  }

  /** Reads `length` bytes of the expansion board's memory from host `offset` (0 to 2031), in chunks
   * of 128: an EXPANSION_BOARD_MEMORY, then its result. A range outside the memory fails the
   * protocol. */
  readExpansionBoardMemory(offset: number, length: number, ...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockReadExpansionBoardMemory(d, offset, length, m, w), t);
  }

  /** Writes bytes to the expansion board's memory at host `offset`, in chunks of 128. */
  writeExpansionBoardMemory(offset: number, bytes: Uint8Array, ...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockWriteExpansionBoardMemory(d, offset, bytes, m, w), t);
  }

  /** READ RADIO_BLUETOOTH BT_FW_VER, as the Java driver's readBtFwVersion: complete, the result's
   * message is the module's own text (empty if the firmware has none). */
  readBluetoothModuleVersion(...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockReadBluetoothModuleVersion(d, m, w), t);
  }

  /** Runs the factory self-test's suite (0 everything, 1 the LEDs, 2 the chips, 3 the LED states),
   * as over Bluetooth: FACTORY_TESTING, then one FACTORY_TEST_RESULT with the report, then READY.
   * Calls made meanwhile wait. */
  startFactoryTest(suite: number, ...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockStartFactoryTest(d, suite, m, w), t);
  }

  /** READ RTC_CFG_TIME, as the Java driver's readRealWorldClockConfigTime: the time the device's
   * clock was last set to, the result's message, and `clockSetTime` then (C ABI 21). */
  readClockSetTime(...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockReadClockSetTime(d, m, w), t);
  }

  /** WRITE CARD_ID, as the Java driver's writeDaughterCardId: bytes into the expansion board's
   * 16-byte identity page at `offset`, then the page read back and the board it names taken into
   * `deviceIdentity` (C ABI 21). A range outside the page fails the protocol. */
  writeExpansionBoardId(offset: number, data: Uint8Array, ...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockWriteExpansionBoardId(d, offset, data, m, w), t);
  }

  /** WRITE ENTER_BOOTLOADER, as the Java driver's writeJumpToBootloaderMode: a Shimmer3R reboots
   * into its bootloader `seconds` from now, 0 cancelling one armed before (C ABI 21). A Shimmer3,
   * and a Shimmer3R before LogAndStream v1.00.027, are not sent it: BAD_COMMAND at once. */
  enterBootloader(seconds: number, ...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockEnterBootloader(d, seconds, m, w), t);
  }

  /** Programs the board's identity, its SR number (C ABI 24), as Consensys's factory build does
   * (DockManager.writeExpansionBoardId): the whole 16-byte identity page at offset 0, written and
   * read back as `writeExpansionBoardId` does, its result that request's. A page that reads back
   * other than written ends MALFORMED_REPLY; an ID of 0 or 255 is not sent, BAD_ARGUMENT at once.
   * Throws for a value that is not a byte. */
  writeExpansionBoard(boardId: number, revision: number, specialRevision: number, ...t: Times): Output {
    return this.call(
      (d, m, w) => this.core.logandstreamDockWriteExpansionBoard(d, ...boardValues(boardId, revision, specialRevision), m, w),
      t,
    );
  }

  // --- The docked calibration, in RAM (C ABI 48) ---------------------------------------------
  // While a unit is docked the card is the host's, so a calibration written over Bluetooth stays in
  // RAM, the unit sets a flag, and undocking writes the image in RAM over the card's calibration
  // file. Firmware without it answers BAD_CMD: BAD_COMMAND, the message saying it is not supported,
  // and the dock stays READY.

  /** READ CALIB_DUMP with length 0: a CALIBRATION_DUMP with the flags and the change count and no
   * image (`DockCalibrationDump.of(e)`), then its result, whose message says what the flag means
   * (C ABI 48). */
  readCalibrationFlags(...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockReadCalibrationFlags(d, m, w), t);
  }

  /** Reads the whole calibration image in RAM, in pages of 128 from offset 0: one CALIBRATION_DUMP
   * with the image, then its result (C ABI 48). If the change count moves between pages, a DISCARDED
   * and it reads again; after 3 reads that each changed, CHANGED_DURING_READ. An image longer than
   * `CALIBRATION_RAM_SIZE` ends MALFORMED_REPLY. */
  readCalibrationDump(...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockReadCalibrationDump(d, m, w), t);
  }

  /** WRITE CALIB_DUMP 0: clears the flag, so that at undock the unit loads the card's calibration
   * file; complete on the ACK (C ABI 48). Clear it only once the file the unit should take is
   * written. */
  clearCalibrationFlag(...t: Times): Output {
    return this.call((d, m, w) => this.core.logandstreamDockClearCalibrationFlag(d, m, w), t);
  }

  // --- Queries -------------------------------------------------------------------------------

  /** DISCONNECTED, CONNECTING, READY, FAILED or FACTORY_TESTING. */
  get state(): State {
    const code = this.core.logandstreamDockState(this.handle());
    check(code, "dock");
    return code as State;
  }

  /** When to call `tick()` next, on the monotonic clock; null if nothing is pending. */
  get nextDeadline(): number | null {
    const deadline = this.core.logandstreamDockNextDeadline(this.handle());
    return deadline < 0 ? null : deadline;
  }

  /** The MAC the device answered READ MAC with, 12 upper-case hex digits; null before. */
  get macAddress(): string | null {
    return this.core.logandstreamDockMacAddress(this.handle());
  }

  /** The time the device's clock was last set to, in milliseconds since 1970, as
   * `readClockSetTime` last read it; null before. */
  get clockSetTime(): number | null {
    const ms = this.core.logandstreamDockClockSetTime(this.handle());
    return Number.isNaN(ms) ? null : ms;
  }

  /** The configuration bytes the device holds, as last read; empty before. */
  get configuration(): Uint8Array<ArrayBuffer> {
    return this.core.logandstreamDockConfiguration(this.handle()) ?? new Uint8Array(0);
  }

  /** The device's hardware, firmware and expansion board; null before the configuration is read. */
  get deviceIdentity(): DeviceIdentity | null {
    const d = this.handle();
    const items: number[] = [];
    for (let item = 1; item <= DEVICE_ITEMS; item++) items.push(this.core.logandstreamDockDevice(d, item));
    if (items.some((v) => v < 0)) return null;
    const [hardwareVersion, firmwareIdentifier, firmwareMajor, firmwareMinor, firmwareInternal, ...board] = items;
    return {
      hardwareVersion: hardwareVersion!,
      firmwareIdentifier: firmwareIdentifier!,
      firmwareMajor: firmwareMajor!,
      firmwareMinor: firmwareMinor!,
      firmwareInternal: firmwareInternal!,
      expansionBoardId: board[0]!,
      expansionBoardRevision: board[1]!,
      expansionBoardSpecial: board[2]!,
    };
  }

  /** The configuration the device holds, to edit as `LogAndStreamProtocol.editConfiguration()`
   * gives a Bluetooth device's; null before it is read. Write its bytes with `writeConfiguration`,
   * and close it when done. */
  editConfiguration(): Configuration | null {
    const c = this.core.logandstreamConfigNewFromDock(this.handle());
    return c ? new Configuration(this.core, c) : null;
  }

  // --- The calibrations, their warnings and the bytes the firmware rewrites (C ABI 36) --------

  /** The device's calibrations, as `LogAndStreamProtocol.calibrations` gives a connection's: the
   * configuration's calibration blocks (for the ranges in use) over each sensor's defaults, since
   * the dock reads no calibration dump. Empty before the configuration is read; listed afresh each
   * time. */
  get calibrations(): Calibration[] {
    const d = this.handle();
    const out: Calibration[] = [];
    const n = this.core.logandstreamDockCalibrationCount(d);
    for (let i = 0; i < n; i++) {
      const v = this.core.logandstreamDockCalibrationValues(d, i);
      out.push({
        sensorId: this.core.logandstreamDockCalibrationSensorId(d, i),
        range: this.core.logandstreamDockCalibrationRange(d, i),
        sensor: this.core.logandstreamDockCalibrationSensorKey(d, i) ?? "",
        rangeLabel: this.core.logandstreamDockCalibrationRangeLabel(d, i) ?? "",
        inForce: calibrationValuesFrom(v, 0),
        defaults: calibrationValuesFrom(v, 15),
        own: v[30] === 1,
        source: v[31] as CalibrationSource,
        calibratedAtMs: v[32]!,
      });
    }
    return out;
  }

  /** What to tell a person about those calibrations, as `LogAndStreamProtocol.calibrationWarnings`
   * gives a connection's. Empty before the configuration is read; found afresh each time. */
  get calibrationWarnings(): CalibrationWarning[] {
    const d = this.handle();
    const out: CalibrationWarning[] = [];
    for (let i = 0, n = this.core.logandstreamDockCalibrationWarningCount(d); i < n; i++) {
      out.push({ key: this.core.logandstreamDockCalibrationWarningKey(d, i) ?? "", message: this.core.logandstreamDockCalibrationWarning(d, i) ?? "" });
    }
    return out;
  }

  /** The configuration bytes the firmware rewrites itself on a write, as
   * `LogAndStreamProtocol.configRewrittenRanges` gives a connection's. Empty before the device's
   * versions are read. */
  get configRewrittenRanges(): RewrittenRange[] {
    const d = this.handle();
    const ranges: RewrittenRange[] = [];
    for (let i = 0; i < this.core.logandstreamDockConfigRewrittenRangeCount(d); i++) {
      ranges.push({
        start: this.core.logandstreamDockConfigRewrittenRangeStart(d, i),
        length: this.core.logandstreamDockConfigRewrittenRangeLength(d, i),
        mask: this.core.logandstreamDockConfigRewrittenRangeMask(d, i),
      });
    }
    return ranges;
  }

  // --- The names, in the expansion board's memory ----------------------------------------------

  /** Why this device's firmware has no name record; null if it has one (and before connect). */
  namesUnsupported(): string | null {
    return this.core.logandstreamDockNamesUnsupported(this.handle());
  }

  /** Reads a name record, the bytes an EXPANSION_BOARD_MEMORY at `NAME_RECORD_OFFSET` gave: true if
   * the firmware takes it (it uses its stock names otherwise). Its names are then `names`, and why
   * it is not valid `namesProblem`. */
  readNames(record: Uint8Array): boolean {
    const valid = this.core.logandstreamDockReadNames(this.handle(), record);
    check(valid, "dock");
    return valid === 1;
  }

  /** The record `readNames` last read: its names, as far as they could be read, and whether the
   * firmware takes it; null before. */
  get names(): NameRecord | null {
    const d = this.handle();
    const [btClassic, ble, usbProduct, usbManufacturer] = [0, 1, 2, 3].map((f) => this.core.logandstreamDockNames(d, f));
    if (btClassic == null || ble == null || usbProduct == null || usbManufacturer == null) return null;
    return { btClassic, ble, usbProduct, usbManufacturer, valid: this.core.logandstreamDockNamesProblem(d) === null };
  }

  /** Why the record `readNames` last read is not valid; null if it is, or before one is read. */
  get namesProblem(): string | null {
    return this.core.logandstreamDockNamesProblem(this.handle());
  }

  /** The platform that wrote the record `readNames` last read (`NamePlatform`, C ABI 47), whether
   * the record is valid or not; null before one is read. */
  get namesPlatform(): number | null {
    const platform = this.core.logandstreamDockNamesPlatform(this.handle());
    return platform < 0 ? null : platform;
  }

  /** The 80-byte record of these names for this device, to write at `NAME_RECORD_OFFSET` with
   * `writeExpansionBoardMemory`; null before the device is identified, or for a name it would not
   * take (`nameProblem` says why). */
  buildNames(names: Names): Uint8Array<ArrayBuffer> | null {
    return this.core.logandstreamDockBuildNames(this.handle(), names.btClassic, names.ble, names.usbProduct, names.usbManufacturer);
  }

  /** As `LogAndStreamProtocol.nameLimit`, for the docked device. */
  nameLimit(field: NameField): number {
    return this.core.logandstreamDockNameLimit(this.handle(), field);
  }

  /** As `LogAndStreamProtocol.nameProblem`, for the docked device. */
  nameProblem(field: NameField, text: string): string | null {
    return this.core.logandstreamDockNameProblem(this.handle(), field, text);
  }

  /** As `LogAndStreamProtocol.namePreview`, with the MAC the device answered READ MAC with. */
  namePreview(field: NameField, text: string): string {
    return this.core.logandstreamDockNamePreview(this.handle(), field, text) ?? "";
  }

  /** As `LogAndStreamProtocol.stockName`, for the docked device. */
  stockName(field: NameField): string {
    return this.core.logandstreamDockStockName(this.handle(), field) ?? "";
  }

  /** Frees the core's dock. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.d) {
      this.core.logandstreamDockFree(this.d);
      this.d = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  // --- Internals -----------------------------------------------------------------------------

  private handle(): Handle {
    if (!this.d) throw new Error("this DockProtocol is closed");
    return this.d;
  }

  private call(f: (d: Handle, mono: number, wall: number) => number, [mono, wall]: Times): Output {
    const d = this.handle();
    const m = Math.floor(mono ?? monotonicMs());
    const w = Math.floor(wall ?? wallMs());
    check(f(d, m, w), "dock");
    return this.drain(d);
  }

  /** Everything the last call produced: every write, then every event. */
  private drain(d: Handle): Output {
    const writes: Uint8Array<ArrayBuffer>[] = [];
    for (let w = this.core.logandstreamDockNextWrite(d); w; w = this.core.logandstreamDockNextWrite(d)) writes.push(w);
    const events: Event[] = [];
    for (let kind = this.core.logandstreamDockNextEvent(d); kind !== 0; kind = this.core.logandstreamDockNextEvent(d)) {
      events.push(this.event(d, kind));
    }
    return { writes, events };
  }

  private event(d: Handle, kind: number): Event {
    const message = this.core.logandstreamDockEventText(d) ?? "";
    const values = this.core.logandstreamDockEventValues(d);
    switch (kind) {
      case EventType.STATE_CHANGED:
        return { type: kind, state: this.core.logandstreamDockEventState(d) as State };
      case EventType.BATTERY:
        return { type: kind, values, battery: batteryFrom(values), message };
      case EventType.REAL_TIME_CLOCK:
        return { type: kind, values, realTimeClockMs: values[0]! };
      case EventType.FACTORY_TEST_RESULT:
        return { type: kind, values, message };
      case EventType.EXPANSION_BOARD_MEMORY:
        return { type: kind, values, offset: values[0]!, bytes: this.core.logandstreamDockEventBytes(d) ?? new Uint8Array(0) };
      case EventType.CALIBRATION_DUMP:
        return { type: kind, values, bytes: this.core.logandstreamDockEventBytes(d) ?? new Uint8Array(0) };
      case EventType.DOCK_RESULT:
        return { type: kind, values, message };
      case EventType.INITIALISED:
      case EventType.ERROR:
      case EventType.DISCARDED:
      case EventType.LINK_LOST:
        return { type: kind, message };
      default:
        throw new Error(`unknown dock event kind ${kind} from the shimmer-host-core library`);
    }
  }
}
