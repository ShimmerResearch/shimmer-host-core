/** The library, loaded: what makes a protocol, an SD data file reader, a configuration, or a
 * Verisense's messages, operational configuration or data stream, and reads a Verisense's files. */

import { Configuration } from "./configuration.ts";
import { ABI_VERSION, type Core } from "./core.ts";
import { DockProtocol } from "./dock.ts";
import { SmartDockProtocol } from "./smartDock.ts";
import { LogAndStreamProtocol } from "./protocol.ts";
import { If820Update } from "./if820Update.ts";
import { parseFactoryTestReport, type FactoryTestReport } from "./factoryTestReport.ts";
import { SdDataFile } from "./sdDataFile.ts";
import { SdSession } from "./sdSession.ts";
import {
  parseVerisenseCalibration,
  seedVerisenseCalibration,
  type VerisenseCalibration,
} from "./verisenseCalibration.ts";
import { VerisenseDfu, VerisenseDfuAttempts, type VerisenseDfuOptions } from "./verisenseDfu.ts";
import { VERISENSE_CONNECT_RETRIES, VerisenseConnectRetry, VerisenseSession } from "./verisenseSession.ts";
import type { DeviceIdentity } from "./types.ts";
import {
  VerisenseDataStream,
  VerisenseMessages,
  VerisenseOperationalConfig,
  readVerisenseFiles,
  type VerisenseBoard,
  type VerisenseDataFile,
} from "./verisense.ts";

/**
 * The shimmer-logandstream library, loaded: the one implementation of the Shimmer LogAndStream
 * protocol and device model every platform uses. Its engine is a `Core`: in a browser, a worker or
 * Node, the core built as WebAssembly, which needs no imports (`loadWasm`, from the package's
 * `/wasm`); on React Native, which has no WebAssembly, a native module.
 *
 *     const lib = await loadWasm(fetch("shimmer_logandstream.wasm"));   // a browser
 *     const lib = await loadWasm(await readFile(path));                 // Node
 *     const lib = new LogAndStream(core);                               // any engine
 *     const p = lib.protocol();
 *
 * Every protocol, SD data file reader, configuration and Verisense object made from one LogAndStream
 * shares its engine; each is independent of the others.
 */
export class LogAndStream {
  /** The engine, for the classes in this package. */
  readonly core: Core;

  /** The library over `core`; throws unless it has the ABI version this binding is written for. */
  constructor(core: Core) {
    const abi = core.abiVersion();
    if (abi !== ABI_VERSION) throw new Error(`the core has ABI version ${abi}; this binding needs ${ABI_VERSION}`);
    this.core = core;
  }

  /** The ABI version of the core loaded. */
  get abiVersion(): number {
    return this.core.abiVersion();
  }

  /** The core library's version, e.g. "0.1.0". */
  get version(): string {
    return this.core.version();
  }

  /** A protocol for one link. Close it when done. */
  protocol(): LogAndStreamProtocol {
    return new LogAndStreamProtocol(this.core);
  }

  /** The dock protocol for one serial port: a Shimmer3R's USB-C port, or a Shimmer3's dock. Close
   * it when done. */
  dock(): DockProtocol {
    return new DockProtocol(this.core);
  }

  /** A multi-slot dock's own protocol, for a Base6's or a Base15's command port; the slot it
   * selects is then a `dock()`'s, on the base's other port. Close it when done. */
  smartDock(): SmartDockProtocol {
    return new SmartDockProtocol(this.core);
  }

  /** A reader for one SD data file. Close it when done. */
  /** A Shimmer3R's Bluetooth module update with `image`, starting at `firstChunk` bytes a write
   * (512 if 0; 20 at the least). `ShimmerSession.updateModule()` runs one over a link. */
  if820Update(image: Uint8Array, firstChunk = 0): If820Update {
    return new If820Update(this.core, image, firstChunk);
  }

  /** Whether an image of version `latest` is an update for the module whose banner this is
   * (`ShimmerSession.readBluetoothModuleVersion()`): only for an IF820 on an older version. */
  if820UpdateAvailable(banner: string, latest: string): boolean {
    return this.core.if820UpdateAvailable(banner, latest) === 1;
  }

  sdDataFile(): SdDataFile {
    return new SdDataFile(this.core);
  }

  /** A reader for one logging session's files, read as one recording. Close it when done. */
  sdSession(): SdSession {
    return new SdSession(this.core);
  }

  /** A session's data files among the names in its folder, in the order to read them, which is by
   * number (`999` before `1000`): a name with a dot is left out. Throws, with why, for any other
   * name that is not a number, a number given twice, or no data file. */
  chooseSessionFiles(names: readonly string[]): string[] {
    return SdSession.chooseFiles(this.core, names);
  }

  /** The report a Shimmer3 or Shimmer3R printed for its factory test (a FACTORY_TEST_RESULT's
   * `report`), read test by test. */
  parseFactoryTestReport(text: string): FactoryTestReport {
    return parseFactoryTestReport(this.core, text);
  }

  /** The report a Verisense printed for its factory test, whole or cut short, read test by test as a
   * Shimmer's is: its own fields (firmware_major, numbering, the MCU's and the model's lines, the
   * Overall Result's verdict and failure_mask), its tests (VCORE ... BOOTLOADER) and the failed
   * tests the mask names. */
  parseVerisenseFactoryTestReport(text: string): FactoryTestReport {
    return parseFactoryTestReport(this.core, text, true);
  }

  /**
   * Configuration bytes read some other way (a docked device's, a file's), to edit: from a
   * LogAndStream device with this hardware version, firmware version and expansion board (a
   * `DeviceIdentity` will do). Throws for bytes too short to be a configuration, or hardware or
   * firmware this library does not support. A connected device's is `protocol.editConfiguration()`.
   * Close it when done.
   */
  configuration(data: Uint8Array, device: Omit<DeviceIdentity, "firmwareIdentifier">): Configuration {
    const c = this.core.configNew(
      device.hardwareVersion,
      device.firmwareMajor,
      device.firmwareMinor,
      device.firmwareInternal,
      device.expansionBoardId,
      device.expansionBoardRevision,
      device.expansionBoardSpecial,
      data,
    );
    if (!c) {
      throw new RangeError("bytes too short to be a configuration, or hardware or firmware this library does not support");
    }
    return new Configuration(this.core, c);
  }

  /** A Verisense's messages on one link: its requests built, its notifications joined, its payloads
   * read. Close it when done. */
  verisenseMessages(): VerisenseMessages {
    return new VerisenseMessages(this.core);
  }

  /**
   * The operational configuration a Verisense sent, to edit, on the board and firmware its production
   * configuration gives (its payload's hardware_major, hardware_minor, firmware_major,
   * firmware_minor and firmware_internal). Throws a RangeError for a board that is not a
   * Verisense's, fewer than the 50 bytes the firmware takes, or bytes that are not a configuration.
   * Close it when done.
   */
  verisenseOperationalConfig(data: Uint8Array, board: VerisenseBoard): VerisenseOperationalConfig {
    const c = this.core.verisenseConfigNew(
      board.hardwareMajor,
      board.hardwareMinor,
      board.firmwareMajor,
      board.firmwareMinor,
      board.firmwareInternal,
      data,
    );
    if (!c) {
      throw new RangeError(
        "not a Verisense's operational configuration: a board that is not a Verisense's, fewer than 50 bytes, or bytes that are not one",
      );
    }
    return new VerisenseOperationalConfig(this.core, c);
  }

  /** A Verisense's stream of data, decoded with this operational configuration's sensors, board and
   * firmware (a copy). Close it when done. */
  verisenseDataStream(config: VerisenseOperationalConfig): VerisenseDataStream {
    return new VerisenseDataStream(this.core, config);
  }

  /** A file a Verisense logged (a synced `.bin`, whole), read alone. */
  readVerisenseFile(file: Uint8Array, calibration: VerisenseCalibration | null = null): VerisenseDataFile {
    return readVerisenseFiles(this.core, [file], false, calibration)[0]!;
  }

  /** One device's files read together, in order, with ASM_PC's RTC recovery: the payloads a device
   * stored before its clock was set take their real-world time from the next payload of the same
   * boot with it set, and those that cannot are each a CLOCK_NOT_RECOVERED problem. */
  recoverVerisenseRtc(files: readonly Uint8Array[], calibration: VerisenseCalibration | null = null): VerisenseDataFile[] {
    return readVerisenseFiles(this.core, files, true, calibration);
  }

  /** A Verisense on one link: its bootstrap, streaming, the operational configuration's write and
   * the logged data's transfer. Close it when done. */
  verisenseSession(): VerisenseSession {
    return new VerisenseSession(this.core);
  }

  /** Whether a host tries a Verisense connection again, `retries` times after the first. Close it
   * when done. */
  verisenseConnectRetry(retries = VERISENSE_CONNECT_RETRIES): VerisenseConnectRetry {
    return new VerisenseConnectRetry(this.core, retries);
  }

  /** One attempt at updating a Verisense's firmware with an application-only package, over the
   * bootloader's USB port or its BLE service. Close it when done. */
  verisenseDfu(options: VerisenseDfuOptions): VerisenseDfu {
    return new VerisenseDfu(this.core, options);
  }

  /** The buttonless entry into a Verisense's bootloader over BLE, run as an update's attempt is.
   * Close it when done. */
  verisenseButtonlessEntry(): VerisenseDfu {
    return new VerisenseDfu(this.core, null);
  }

  /** The attempts a host makes at entering DFU mode or at the transfer, `total` in all. Close it
   * when done. */
  verisenseDfuAttempts(stage: "enterDfuMode" | "transfer", total?: number): VerisenseDfuAttempts {
    return new VerisenseDfuAttempts(this.core, stage, total);
  }

  /** Whether this reply header to `VerisenseRequest.WRITE_DFU_MODE` over USB says the unit cannot
   * take its update there (its bootloader is v2): it goes over BLE instead. */
  verisenseUsbDfuRefused(header: number): boolean {
    return this.core.verisenseUsbDfuRefused(header) === 1;
  }

  /** A Verisense's calibration blob as the device gave it. Throws a RangeError, with why, for bytes
   * whose lengths do not add up. Close it when done. */
  parseVerisenseCalibration(bytes: Uint8Array): VerisenseCalibration {
    return parseVerisenseCalibration(this.core, bytes);
  }

  /** The blob the firmware seeds for this board and firmware where it holds none. Close it when
   * done. */
  seedVerisenseCalibration(board: VerisenseBoard): VerisenseCalibration {
    return seedVerisenseCalibration(this.core, board);
  }

  /** A blob's CRC-16/CCITT, which each payload a Verisense logs carries. */
  verisenseCalibrationCrc(bytes: Uint8Array): number {
    return this.core.verisenseCalibrationCrc(bytes);
  }

  /** The calibration sensors a board's blob holds, in the blob's order. */
  verisenseCalibrationSensors(hardwareMajor: number, hardwareMinor: number): number[] {
    const n = this.core.verisenseCalibrationSensorCount(hardwareMajor, hardwareMinor);
    return Array.from({ length: n }, (_, i) => this.core.verisenseCalibrationSensor(hardwareMajor, hardwareMinor, i));
  }

  /** Whether this firmware has the calibration blob (from v2.00.004). */
  verisenseFirmwareHasCalibration(firmwareMajor: number, firmwareMinor: number, firmwareInternal: number): boolean {
    return this.core.verisenseCalibrationFirmwareHasBlob(firmwareMajor, firmwareMinor, firmwareInternal) === 1;
  }
}
