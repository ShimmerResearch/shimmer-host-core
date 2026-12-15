/** The library, loaded: what makes a protocol, an SD data file reader, a configuration, or a
 * Verisense's messages, operational configuration or data stream, and reads a Verisense's files. */

import { Configuration } from "./configuration.ts";
import { ABI_VERSION, ERROR_REFUSED, type Core } from "./core.ts";
import { DockProtocol } from "./dock.ts";
import { SmartDockProtocol } from "./smartDock.ts";
import { NodeProtocol } from "./node.ts";
import { SpanProtocol } from "./span.ts";
import { NeuroLynqPlanner } from "./neurolynqPlan.ts";
import { LogAndStreamProtocol } from "./protocol.ts";
import { If820Update } from "./if820Update.ts";
import {
  Reconnector,
  planStreamResume,
  type ActivityAtDrop,
  type ReconnectPolicy,
  type StatusAfter,
  type StreamResume,
} from "./reconnect.ts";
import { parseFactoryTestReport, type FactoryTestReport } from "./factoryTestReport.ts";
import { readFileRecords, type FileRecords } from "./fileRecords.ts";
import {
  checkGqFile,
  nodeRecords,
  planNodeBackup,
  verifyNodeBackupFile,
  type CheckGqFileOptions,
  type GqFileCheck,
  type NodeBackupFileEntry,
  type NodeBackupPlan,
  type NodeBackupSession,
  type NodeRecord,
} from "./neurolynqFiles.ts";
import { SdDataFile } from "./sdDataFile.ts";
import { SdSession } from "./sdSession.ts";
import {
  parseVerisenseCalibration,
  seedVerisenseCalibration,
  type VerisenseCalibration,
} from "./verisenseCalibration.ts";
import { VerisenseDfu, VerisenseDfuAttempts, type VerisenseDfuOptions } from "./verisenseDfu.ts";
import { VERISENSE_CONNECT_RETRIES, VerisenseConnectRetry, VerisenseSession } from "./verisenseSession.ts";
import type {
  ButtonLogging,
  ButtonLoggingOption,
  ButtonMode,
  ButtonModeParts,
  DeviceIdentity,
  SdCompanionKind,
  SrBoard,
} from "./types.ts";
import { VerisenseUtilities } from "./verisenseUtilities.ts";
import {
  VerisenseDataStream,
  VerisenseMessages,
  VerisenseOperationalConfig,
  readVerisenseFiles,
  type VerisenseBoard,
  type VerisenseDataFile,
} from "./verisense.ts";

/**
 * The shimmer-host-core library, loaded: the one implementation of the Shimmer LogAndStream
 * protocol and device model every platform uses. Its engine is a `Core`: in a browser, a worker or
 * Node, the core built as WebAssembly, which needs no imports (`loadWasm`, from the package's
 * `/wasm`); on React Native, which has no WebAssembly, a native module.
 *
 *     const lib = await loadWasm(fetch("shimmer_host_core.wasm"));   // a browser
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

  /** What a host does around a Verisense (C ABI 23): its advertised name, its pairing PIN and
   * passkey, the names of the files it syncs, its charger status and firmware version as text. */
  readonly verisenseUtilities: VerisenseUtilities;

  /** A NeuroLynQ trial's plan (C ABI 42): the slot each node answers in, the channels a spectrum
   * ranks and a survey of sweeps, and the nodes dealt across the Spans. `probePort` says what is at
   * the other end of a port first. */
  readonly neurolynqPlanner: NeuroLynqPlanner;

  /** The library over `core`; throws unless it has the ABI version this binding is written for. */
  constructor(core: Core) {
    const abi = core.abiVersion();
    if (abi !== ABI_VERSION) throw new Error(`the core has ABI version ${abi}; this binding needs ${ABI_VERSION}`);
    this.core = core;
    this.verisenseUtilities = new VerisenseUtilities(core);
    this.neurolynqPlanner = new NeuroLynqPlanner(core);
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

  /** The NeuroLynQ Span, for its port: the USB dongle that polls NeuroLynQ's nodes over an
   * 802.15.4 radio. Close it when done. */
  span(): SpanProtocol {
    return new SpanProtocol(this.core);
  }

  /** A NeuroLynQ node over its own link: a ShimmerGQ in its dock, or a Verisense running
   * NeuroLynQ's node firmware over USB. Close it when done. */
  node(): NodeProtocol {
    return new NodeProtocol(this.core);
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

  /** A reconnect after a link lost at `nowMs`, on the monotonic clock (C ABI 33): the library's
   * policy, or `policy` with the default's in what it leaves out. `ReconnectingSession` runs one over
   * a session. Close it when done. */
  reconnector(nowMs: number, policy?: ReconnectPolicy): Reconnector {
    return new Reconnector(this.core, nowMs, policy);
  }

  /** What to send once reconnected, to put back what was running when the link was lost
   * (`planStreamResume`, C ABI 33). */
  planStreamResume(before: ActivityAtDrop, after: StatusAfter | null): StreamResume {
    return planStreamResume(this.core, before, after);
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

  /** The kinds of file the firmware writes beside a data file (C ABI 22), each with a root of its
   * own on the card and the data file's path under it: events/ for the event file, which has the
   * data file's name, and audio/ for the WAV and the fingerprint file, which add .WAV and .AFP to
   * it. A kind's place here is the `kind` `LogAndStreamProtocol.sdCompanionPath` takes. */
  get sdCompanionKinds(): SdCompanionKind[] {
    const core = this.core;
    return Array.from({ length: core.logandstreamSdCompanionKindCount() }, (_, kind) => ({
      name: core.logandstreamSdCompanionKindName(kind) ?? "",
      extensions: Array.from(
        { length: core.logandstreamSdCompanionExtensionCount(kind) },
        (_, i) => core.logandstreamSdCompanionExtension(kind, i) ?? "",
      ),
    }));
  }

  /** An event file, whole (C ABI 22): the button's and the TTL input's edges the firmware recorded
   * beside a data file. Record 0 is its header: version, header_length, record_length,
   * hardware_version, file_open_ticks (the data file's initial timestamp, which pairs a copied
   * file with its data file), rtc_offset_ticks (a Shimmer3's offset to real-world time, added to a
   * record's ticks), config_time, firmware_identifier, firmware_major, firmware_minor,
   * firmware_internal, first_seq, opened_for (1 the session's start, 2 a split) and inputs; then
   * trailing_bytes (bytes after the last whole record) and complete (1 if it ends with a final
   * record; a file without one was cut short). Each record after it is one event record: kind,
   * flags, seq, ticks, channel, state and dropped, as an `EventRecord`'s, then describe, what it
   * says. */
  parseEventFile(bytes: Uint8Array): FileRecords {
    return readFileRecords(this.core, this.core.logandstreamEventFileParse(bytes));
  }

  /** An audio WAV's header, from the file's first 512 bytes or more of it (C ABI 22). `fileLength`
   * is the whole file's length in bytes, from which a file cut short has its sample count; 0 where
   * it is not known, and then the count is from the bytes given where they are more than the
   * header. One record: format_version, hardware_version, mode, opened_for (0 the session's start,
   * 1 a split), file_number, data_file_ticks (the data file's initial timestamp), config_time,
   * firmware_identifier, firmware_major, firmware_minor, firmware_internal, mac (text),
   * decimation, gain, closed (0 for a file cut short, whose sizes and summary are not to be
   * trusted), fault, escape_drains, write_errors, adf_errors, adf_saturation and adf_overflow; then
   * data_offset, samples_in_header, data_bytes_in_header, samples (the samples the file holds; not
   * there where that is not known), first_sample_ticks, last_sample_ticks and silence_samples.
   * Throws a RangeError for a length that is not a whole number, 0 or more. */
  parseAudioWavHeader(bytes: Uint8Array, fileLength = 0): FileRecords {
    if (!Number.isSafeInteger(fileLength) || fileLength < 0) {
      throw new RangeError(`a file's length is a whole number of bytes, 0 or more, not ${fileLength}`);
    }
    return readFileRecords(this.core, this.core.logandstreamAudioWavHeaderParse(bytes, fileLength));
  }

  /** An audio fingerprint file, whole (C ABI 22): landmark hashes, no audio. Record 0 is its
   * header: a WAV's fields from format_version to adf_overflow, then layout_version,
   * header_length, sample_rate_hz, frame_hop_samples, chunk_header_length, record_length,
   * chunk_samples, chunk_hop_samples, first_chunk_ticks, chunks, last_chunk_ticks, records and
   * chunks_skipped; then last_chunk_truncated (1 where the last chunk holds fewer records than it
   * says: ignore that chunk) and trailing_bytes. Then, in the file's order, a record per chunk, its
   * kind the text CHUNK, with index, start_ticks, declared_records and records (those the file
   * holds), each followed by a record per landmark of it, its kind the text LANDMARK, with raw, t1,
   * dt, df, f1, hash and record_ticks (when it occurred). */
  parseAudioFingerprintFile(bytes: Uint8Array): FileRecords {
    return readFileRecords(this.core, this.core.logandstreamAudioFingerprintFileParse(bytes));
  }

  /** A GQ-format file, whole, checked from its bytes (C ABI 42): a NeuroLynQ node's, or a
   * ShimmerGQ's SD file. Its header against itself and against `mac`, the MAC the device answered
   * over `$`; its length against its blocks; every record's timestamp against the one before.
   * `recordBytes` is the record size for a file whose header does not give it (a ShimmerGQ's: 13
   * with GSR, ECG and the heart rate); a node's is taken from its header. What is wrong with the file is
   * in `problems`; throws only for a file shorter than its header, or a record size no block can
   * hold. */
  checkGqFile(bytes: Uint8Array, opts: CheckGqFileOptions = {}): GqFileCheck {
    return checkGqFile(this.core, bytes, opts);
  }

  /** Every record of a node's file, each whole block's in order (C ABI 42). Throws for a file that
   * is not a node's, a ShimmerGQ's own included, or that `checkGqFile` would throw for. */
  nodeRecords(bytes: Uint8Array, opts: CheckGqFileOptions = {}): NodeRecord[] {
    return nodeRecords(this.core, bytes, opts);
  }

  /** Where each file a NeuroLynQ node listed goes below NeuroLynQ's Backup root (C ABI 42):
   * `<stamp>/<mac>/data/<trialName>_<configTime>/<shimmerName>-<NNN>/<NNN>`, for the device whose
   * MAC is `macId` (as `$ MAC` answered it) and the import stamp `stamp` (this host's local time,
   * yyyy-MM-dd_HH.mm.ss, by default now). Throws `NodeStorageError` for a MAC that is not six bytes
   * of hex; a stamp that is not one folder's name; a folder name the node should never have sent:
   * one a host's folder cannot have, one longer than 24 bytes, or one that is not
   * `<trialName>_<n>` and `<shimmerName>-<NNN>`; and two files with one path, case aside. */
  planNodeBackup<S extends NodeBackupSession>(
    macId: string,
    listed: readonly { session: S; files: readonly NodeBackupFileEntry[] }[],
    stamp?: string,
  ): NodeBackupPlan<S> {
    return planNodeBackup(this.core, macId, listed, stamp);
  }

  /** Checks file `index` of a plan, downloaded whole, before it is staged for publishing (C ABI
   * 42): its own header and blocks, the device it came off (`deviceMac`, as `$ MAC` answered it),
   * and the trial and session it was listed under. Throws `NodeStorageError`, its path from
   * `data/` on and every problem, for a file that is not to be published; then nothing staged is
   * to be published. */
  verifyNodeBackupFile(plan: NodeBackupPlan, index: number, data: Uint8Array, deviceMac: string): void {
    verifyNodeBackupFile(this.core, plan, index, data, deviceMac);
  }

  /** Why a NeuroLynQ node's storage cannot be downloaded in the state and flags its INFO gives (C
   * ABI 42): the orphaned flag, stock Verisense data, logging, formatting or checking, or any state
   * but READY and UNFORMATTED; null for a state a download runs in. */
  nodeStorageRefusal(state: number, flags: number): string | null {
    return this.core.neurolynqNodeStorageRefusal(state, flags);
  }

  /** Whether a value of configuration byte 233, or of its "audio_mode" setting, keeps raw audio
   * (modes 2 and 3, by its bits 0 and 1), which records speech (C ABI 22): ask the user before
   * writing one, and everyone near the device needs to know. Throws a RangeError for a value that
   * is not a byte. */
  audioModeRecordsSpeech(value: number): boolean {
    const records = this.core.logandstreamAudioModeRecordsSpeech(value);
    if (records < 0) throw new RangeError(`an audio mode is a byte, not ${value}`);
    return records === 1;
  }

  /** A value of configuration byte 232, or of its "button_mode" setting, in the two parts a host
   * shows apart (C ABI 23), read as the firmware reads it (corrected first): whether every press
   * and release is recorded, and what a press does to logging. Throws a RangeError for a value that
   * is not a byte. */
  splitButtonMode(raw: number): ButtonModeParts {
    const records = this.core.logandstreamButtonModeRecordsPresses(raw);
    const logging = this.core.logandstreamButtonModeLogging(raw);
    if (records < 0 || logging < 0) throw new RangeError(`a button mode is a byte, not ${raw}`);
    return { recordsPresses: records === 1, logging: logging as ButtonLogging };
  }

  /** The button mode to set for the two parts (C ABI 23); null where the firmware has no mode for
   * them together: presses are recorded only with no press or a double press
   * (`canRecordPressesWith`). Throws a RangeError for a logging that is not a `ButtonLogging`. */
  joinButtonMode(recordsPresses: boolean, logging: ButtonLogging): ButtonMode | null {
    const mode = this.core.logandstreamJoinButtonMode(recordsPresses, logging);
    if (mode === ERROR_REFUSED) return null;
    if (mode < 0) throw new RangeError(`${logging} is not a ButtonLogging`);
    return mode as ButtonMode;
  }

  /** Whether presses can be recorded with this choice of what a press does (C ABI 23): with none
   * or a double press, not as before or a single press. Throws a RangeError for a logging that is
   * not a `ButtonLogging`. */
  canRecordPressesWith(logging: ButtonLogging): boolean {
    const can = this.core.logandstreamCanRecordPressesWith(logging);
    if (can < 0) throw new RangeError(`${logging} is not a ButtonLogging`);
    return can === 1;
  }

  /** A value of configuration byte 232, corrected, with press recording turned on (C ABI 23): a
   * single press moves to a double press, and as before to what Start Logging On Button Press made
   * of it (`userButtonEnable`, byte 217 bit 5). Throws a RangeError for a value that is not a byte. */
  withPressRecording(raw: number, userButtonEnable: boolean): number {
    const value = this.core.logandstreamWithPressRecording(raw, userButtonEnable);
    if (value < 0) throw new RangeError(`a button mode is a byte, not ${raw}`);
    return value;
  }

  /** The choices of what a press does, as a setting offers them, as before first (C ABI 23). */
  buttonLoggingOptions(): ButtonLoggingOption[] {
    const core = this.core;
    return Array.from({ length: core.logandstreamButtonLoggingOptionCount() }, (_, i) => ({
      value: core.logandstreamButtonLoggingOptionValue(i) as ButtonLogging,
      label: core.logandstreamButtonLoggingOptionLabel(i) ?? "",
    }));
  }

  /** The boards to offer when a host programs a sensor's SR number (C ABI 24), in SR order: for a
   * Shimmer3R (hardware version 10) its five fourth-generation boards (SR31, SR38, SR47, SR48,
   * SR49); for any other, a Shimmer3 or a hardware not known, the Shimmer3's sensor boards, never
   * a dock or the Span. `LogAndStreamProtocol.writeExpansionBoard` and
   * `DockProtocol.writeExpansionBoard` program one. */
  srBoards(hardwareVersion: number): SrBoard[] {
    const core = this.core;
    return Array.from({ length: core.logandstreamSrBoardCount(hardwareVersion) }, (_, i) => ({
      id: core.logandstreamSrBoardId(hardwareVersion, i),
      name: core.logandstreamSrBoardName(hardwareVersion, i) ?? "",
      label: core.logandstreamSrBoardLabel(hardwareVersion, i) ?? "",
    }));
  }

  /**
   * Configuration bytes read some other way (a docked device's, a file's), to edit: from a
   * LogAndStream device with this hardware version, firmware version and expansion board (a
   * `DeviceIdentity` will do). Throws for bytes too short to be a configuration, or hardware or
   * firmware this library does not support. A connected device's is `protocol.editConfiguration()`.
   * It offers the event channel's settings and audio recording's once the host says the firmware
   * has them (`Configuration.setEventChannel`, `setAudio`). Close it when done.
   */
  configuration(data: Uint8Array, device: Omit<DeviceIdentity, "firmwareIdentifier">): Configuration {
    const c = this.core.logandstreamConfigNew(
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

  /** A Verisense on one link: its bootstrap, streaming, the operational configuration's write, the
   * logged data's transfer and, from C ABI 23, its operations (the calibration read and written,
   * the PPG LED test, the debug commands and the factory test report). Close it when done. */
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
