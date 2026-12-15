/**
 * The core's C ABI (include/shimmer_host_core.h) one to one, with values where it has pointers:
 * what the classes in this package call, and what an engine implements. The WebAssembly engine is
 * `WasmCore`; a React Native app's is a native module (REACT_NATIVE.md). The classes never see an
 * engine's memory.
 */

/** The ABI version this binding is written for: SHIMMER_HOST_CORE_ABI_VERSION. */
export const ABI_VERSION = 43;

/** What `device` returns: SHIMMER_DEVICE_HARDWARE_VERSION to SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_SPECIAL,
 * 1 to 8 in this order. */
export const DEVICE_ITEMS = 8;

export const OK = 0;
/** A null handle or pointer, or from ABI 23 a number out of its range: nothing was done. */
export const ERROR_ARGUMENT = -1;
/** A bug in the core: the handle can no longer be used. */
export const ERROR_INTERNAL = -2;
/** A configuration change refused: `configMessage` says why. Also a Verisense request or payload
 * (`verisenseRefusal`), operational configuration change (`verisenseConfigRefusal`) or streamed data
 * payload (`verisenseStreamRefusal`). */
export const ERROR_REFUSED = -3;

/** `sdCompanionPath`'s extension for none: a folder, or a kind whose files have none
 * (SHIMMER_LOGANDSTREAM_SD_COMPANION_NO_EXTENSION). */
export const SD_COMPANION_NO_EXTENSION = -1;

/** What `recordedAnswers` returns: SHIMMER_RECORDED_LOGANDSTREAM to _VERISENSE; 0 before a trace. */
export const RECORDED_LOGANDSTREAM = 1;
export const RECORDED_DOCK = 2;
export const RECORDED_SMART_DOCK = 3;
export const RECORDED_VERISENSE = 4;

/** What `recordedNextAction` returns: SHIMMER_RECORDED_ACTION_. */
export const RECORDED_ACTION_NONE = 0;
export const RECORDED_ACTION_SEND = 1;
export const RECORDED_ACTION_CANCEL = 2;
export const RECORDED_ACTION_LOST = 3;
export const RECORDED_ACTION_DROP_AFTER = 4;
export const RECORDED_ACTION_UPDATE_OPENED = 5;
export const RECORDED_ACTION_UPDATE_WRITTEN = 6;
export const RECORDED_ACTION_UPDATE_STATUS = 7;

/** `recordedSetOption`'s settings: SHIMMER_RECORDED_MIN_REPLY_MS to _UPDATE_REFUSE_VERIFY. */
export const RECORDED_MIN_REPLY_MS = 1;
export const RECORDED_UPDATE_STALL_ABOVE = 2;
export const RECORDED_UPDATE_BYTE_DELAY_MS = 3;
export const RECORDED_UPDATE_LATE_RESTART = 4;
export const RECORDED_UPDATE_REFUSE_VERIFY = 5;

/** What `verisenseNextReceived` returns: SHIMMER_VERISENSE_RECEIVED_. */
export const VERISENSE_RECEIVED_NONE = 0;
export const VERISENSE_RECEIVED_MESSAGE = 1;
export const VERISENSE_RECEIVED_DROPPED = 2;

/** What `reconnectorNextAction` returns (ABI 33): SHIMMER_RECONNECT_ACTION_. */
export const RECONNECT_ACTION_NONE = 0;
export const RECONNECT_ACTION_START_ATTEMPT = 1;
export const RECONNECT_ACTION_ABANDON_ATTEMPT = 2;
export const RECONNECT_ACTION_ATTEMPT_FAILED = 3;
export const RECONNECT_ACTION_CLOSE_LATE_LINK = 4;
export const RECONNECT_ACTION_FINISHED = 5;
/** An abandoned try's reason, its action's second value: SHIMMER_RECONNECT_ABANDONED_. */
export const RECONNECT_ABANDONED_TIMEOUT = 1;
export const RECONNECT_ABANDONED_CANCELLED = 2;
/** How a reconnect ended, FINISHED's second value: SHIMMER_RECONNECT_OUTCOME_. */
export const RECONNECT_OUTCOME_CONNECTED = 1;
export const RECONNECT_OUTCOME_CANCELLED = 2;
export const RECONNECT_OUTCOME_GAVE_UP = 3;
/** What `planStreamResume` returns: SHIMMER_STREAM_RESUME_. */
export const STREAM_RESUME_NONE = 0;
export const STREAM_RESUME_START_STREAMING = 1;
export const STREAM_RESUME_START_STREAMING_AND_LOGGING = 2;

/** A protocol, a configuration, an SD data file reader, a Verisense's messages, its operational
 * configuration, its data stream, its files, a data block of either, a module update, a dock, a base,
 * an SD session's reader, a factory test report, a file's records or a reconnect in the core; 0 is
 * none. */
export type Handle = number;

/**
 * The C ABI's functions, named without their `shimmer_host_core_` prefix (a protocol's
 * `shimmer_host_core_logandstream_new` is `protocolNew`, a configuration's `config_*` are `config*`, an SD
 * data file reader's `sd_data_file_*` are `sdDataFile*`, a Verisense's `verisense_*` are
 * `verisense*`, the Bluetooth module's update's `if820_update_*` are `if820Update*`, a dock's
 * `dock_*` are `dock*`, a base's `smart_dock_*` are `smartDock*`, an SD session's `sd_session_*`
 * are `sdSession*`, a factory test report's `factory_test_report_*` are `factoryTestReport*`, a
 * file's records' `file_records_*` are `fileRecords*`, a reconnect's `reconnector_*` are
 * `reconnector*`), and
 * returning what the C function does:
 * a return code, a handle or a number. Where C fills a buffer or an out-parameter, this returns the
 * value: bytes and doubles as copies, strings decoded, and null for C's NULL.
 *
 * Times are milliseconds as whole numbers, monotonic then wall-clock, where C takes uint64_t: well
 * inside 2^53, so that no engine converts to a BigInt on the way. A Verisense's time, an int64_t,
 * is a whole number too.
 */
export interface Core {
  abiVersion(): number;
  version(): string;

  protocolNew(): Handle;
  protocolFree(p: Handle): void;
  connect(p: Handle, monotonicMs: number, wallMs: number): number;
  receive(p: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  tick(p: Handle, monotonicMs: number, wallMs: number): number;
  startStreaming(p: Handle, monotonicMs: number, wallMs: number): number;
  stopStreaming(p: Handle, monotonicMs: number, wallMs: number): number;
  startDataRateTest(p: Handle, durationMs: number, monotonicMs: number, wallMs: number): number;
  setSamplingRate(p: Handle, rateHz: number, monotonicMs: number, wallMs: number): number;
  readBattery(p: Handle, monotonicMs: number, wallMs: number): number;
  readStatus(p: Handle, monotonicMs: number, wallMs: number): number;
  linkLost(p: Handle, reason: string, monotonicMs: number, wallMs: number): number;
  writeConfiguration(p: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  writeExgRegisters(p: Handle, registers: Uint8Array, monotonicMs: number, wallMs: number): number;
  /** The offset (3), sensitivity (3) and alignment (9) as C takes them. */
  writeCalibration(
    p: Handle,
    sensorId: number,
    range: number,
    offset: ArrayLike<number>,
    sensitivity: ArrayLike<number>,
    alignment: ArrayLike<number>,
    monotonicMs: number,
    wallMs: number,
  ): number;
  readRealTimeClock(p: Handle, monotonicMs: number, wallMs: number): number;
  setRealTimeClock(p: Handle, monotonicMs: number, wallMs: number): number;
  /** ABI 27: the clock set to `atMs`, milliseconds since the Unix epoch, a whole number. */
  setRealTimeClockAt(p: Handle, atMs: number, monotonicMs: number, wallMs: number): number;
  /** ABI 27: whether the core sets the device's clock on its own. */
  setAutoClock(p: Handle, on: boolean): number;
  /** 1 or 0; -1 for a null handle. */
  autoClock(p: Handle): number;
  /** ABI 38: whether the core keeps a quiet READY link awake with a status read. */
  setKeepAlive(p: Handle, on: boolean): number;
  /** 1 or 0; -1 for a null handle. */
  keepAlive(p: Handle): number;
  /** ABI 39: whether the core writes to the device every 2 s while streaming. */
  setStreamKeepAlive(p: Handle, on: boolean): number;
  /** 1 or 0; -1 for a null handle. */
  streamKeepAlive(p: Handle): number;
  /** ABI 40: whether a Shimmer3R's first command after the handshake waits for the host's side of
   * the link to be quiet. */
  setFirstStreamQuiet(p: Handle, on: boolean): number;
  /** 1 or 0; -1 for a null handle. */
  firstStreamQuiet(p: Handle): number;
  /** ABI 32: whether a stream gets the RealTime channel, each sample's time on the device's clock. */
  setSensorClockTime(p: Handle, on: boolean): number;
  /** 1 or 0; -1 for a null handle. */
  sensorClockTime(p: Handle): number;
  /** ABI 32: how the stream's RealTime values were placed, 5 values: the source (0 not placed yet,
   * 1 the host's clock, 2 estimated, 3 exact), the first sample's ms since 1970, its uncertainty in
   * ms (NaN the host's), the wraps added back, the exact anchor's wrap margin in ms (NaN otherwise).
   * Empty for a null handle. */
  timelineValues(p: Handle): Float64Array;
  startLogging(p: Handle, monotonicMs: number, wallMs: number): number;
  stopLogging(p: Handle, monotonicMs: number, wallMs: number): number;
  /** ABI 19. */
  startStreamingAndLogging(p: Handle, monotonicMs: number, wallMs: number): number;
  stopStreamingAndLogging(p: Handle, monotonicMs: number, wallMs: number): number;
  startFactoryTest(p: Handle, suite: number, monotonicMs: number, wallMs: number): number;
  readBluetoothModuleVersion(p: Handle, monotonicMs: number, wallMs: number): number;
  toggleLed(p: Handle, monotonicMs: number, wallMs: number): number;
  updateSdLogConfig(p: Handle, monotonicMs: number, wallMs: number): number;
  /** ABI 21: the last small commands, and a Shimmer3 before LogAndStream v0.5.4. */
  setCrcMode(p: Handle, mode: number, monotonicMs: number, wallMs: number): number;
  crcMode(p: Handle): number;
  /** ABI 28: the checksum mode the handshake turns on, 0, 1 or 2. */
  setHandshakeCrcMode(p: Handle, mode: number): number;
  /** 0, 1 or 2; -1 for a null handle. */
  handshakeCrcMode(p: Handle): number;
  /** A whole number, as the times are. */
  crcFailures(p: Handle): number;
  updateCalibrationDump(p: Handle, monotonicMs: number, wallMs: number): number;
  /** ABI 34: the configuration read again from the unit. */
  readConfiguration(p: Handle, monotonicMs: number, wallMs: number): number;
  /** ABI 26: a whole calibration dump, in `calibrationDump`'s form. */
  writeCalibrationDump(p: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  /** ABI 27: the inquiry and the calibration dump read again. */
  inquire(p: Handle, monotonicMs: number, wallMs: number): number;
  readCalibrationDump(p: Handle, monotonicMs: number, wallMs: number): number;
  /** ABI 35: `sensors` is empty (unchanged) or three bytes; -1 leaves `gsrRange` or `internalExpPower`
   * as it is. */
  writeRunningSettings(
    p: Handle,
    rateHz: number,
    sensors: Uint8Array,
    gsrRange: number,
    internalExpPower: number,
    monotonicMs: number,
    wallMs: number,
  ): number;
  /** ABI 24: the SR number, each value a byte. */
  writeExpansionBoard(
    p: Handle,
    boardId: number,
    revision: number,
    specialRevision: number,
    monotonicMs: number,
    wallMs: number,
  ): number;
  readConfigurationMemory(p: Handle, offset: number, length: number, monotonicMs: number, wallMs: number): number;
  writeConfigurationMemory(p: Handle, offset: number, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  readExpansionBoardMemory(p: Handle, offset: number, length: number, monotonicMs: number, wallMs: number): number;
  writeExpansionBoardMemory(p: Handle, offset: number, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  /** Null before a read by address. */
  memoryRead(p: Handle): Uint8Array<ArrayBuffer> | null;
  /** Its command and offset; empty before one. */
  memoryReadValues(p: Handle): Float64Array;
  configure(p: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  /** ABI 22: the event channel and audio recording. */
  probeEventChannel(p: Handle, monotonicMs: number, wallMs: number): number;
  setEventStream(p: Handle, enabled: boolean, monotonicMs: number, wallMs: number): number;
  readEventChannelStatus(p: Handle, monotonicMs: number, wallMs: number): number;
  probeAudio(p: Handle, monotonicMs: number, wallMs: number): number;
  readAudioStatus(p: Handle, monotonicMs: number, wallMs: number): number;
  /** 1 yes, 0 no, -1 not known yet. */
  eventChannel(p: Handle): number;
  audio(p: Handle): number;
  sdFreeSpace(p: Handle, monotonicMs: number, wallMs: number): number;
  sdListDirectory(p: Handle, path: string, start: number, monotonicMs: number, wallMs: number): number;
  sdFileInfo(p: Handle, path: string, monotonicMs: number, wallMs: number): number;
  sdDelete(p: Handle, path: string, monotonicMs: number, wallMs: number): number;
  /** The offset a whole number, as the times are. */
  sdDownload(p: Handle, path: string, offset: number, monotonicMs: number, wallMs: number): number;
  sdAbort(p: Handle, monotonicMs: number, wallMs: number): number;
  readNames(p: Handle, monotonicMs: number, wallMs: number): number;
  writeNames(
    p: Handle,
    btClassic: string,
    ble: string,
    usbProduct: string,
    usbManufacturer: string,
    monotonicMs: number,
    wallMs: number,
  ): number;
  restoreStockNames(p: Handle, monotonicMs: number, wallMs: number): number;
  setRebootOnDisconnect(p: Handle, arm: boolean, monotonicMs: number, wallMs: number): number;

  state(p: Handle): number;
  /** On the monotonic clock; negative if nothing is pending. */
  nextDeadline(p: Handle): number;
  samplingRate(p: Handle): number;
  channelCount(p: Handle): number;
  channelName(p: Handle, i: number): string | null;
  channelUnits(p: Handle, i: number): string | null;
  channelFormat(p: Handle, i: number): number;
  configuration(p: Handle): Uint8Array<ArrayBuffer> | null;
  /** ABI 26: the bytes the protocol last read; null until read. The channel IDs are empty, not
   * null, for an inquiry that lists none. */
  calibrationDump(p: Handle): Uint8Array<ArrayBuffer> | null;
  inquiryResponse(p: Handle): Uint8Array<ArrayBuffer> | null;
  inquiryChannelIds(p: Handle): Uint8Array<ArrayBuffer> | null;
  statusBytes(p: Handle): Uint8Array<ArrayBuffer> | null;
  /** 1 pushed, 0 a reply, -1 before a status. */
  statusPushed(p: Handle): number;
  /** ABI 34: the configuration bytes the firmware rewrites on a write, as runs; each of start,
   * length and mask is -1 past the count. */
  configRewrittenRangeCount(p: Handle): number;
  configRewrittenRangeStart(p: Handle, i: number): number;
  configRewrittenRangeLength(p: Handle, i: number): number;
  configRewrittenRangeMask(p: Handle, i: number): number;
  device(p: Handle, item: number): number;
  /** Null when there is none. */
  macAddress(p: Handle): string | null;
  /** The calibrations listed afresh; the other calibration calls read that list. */
  calibrationCount(p: Handle): number;
  /** -1 out of range. */
  calibrationSensorId(p: Handle, i: number): number;
  calibrationRange(p: Handle, i: number): number;
  calibrationSensorKey(p: Handle, i: number): string | null;
  calibrationRangeLabel(p: Handle, i: number): string | null;
  /** Its 33 values; empty out of range. */
  calibrationValues(p: Handle, i: number): Float64Array;
  /** ABI 30: what to tell a person about the device's calibrations, found afresh (0 before the
   * handshake); the other calibration warning calls read that list. Null out of range. */
  calibrationWarningCount(p: Handle): number;
  calibrationWarningKey(p: Handle, i: number): string | null;
  calibrationWarning(p: Handle, i: number): string | null;
  /** The current SD_RESULT's entries. */
  sdEntryCount(p: Handle): number;
  sdEntryName(p: Handle, i: number): string | null;
  /** Its 4 values; empty out of range. */
  sdEntryValues(p: Handle, i: number): Float64Array;
  sdBackupPath(p: Handle, cardPath: string, importStamp: string): string | null;
  /** ABI 22: the files written beside a data file. The kinds and their extensions; null or 0 out
   * of range. */
  sdCompanionKindCount(): number;
  sdCompanionKindName(kind: number): string | null;
  sdCompanionExtensionCount(kind: number): number;
  sdCompanionExtension(kind: number, i: number): string | null;
  /** `extension`: an index into the kind's, or SD_COMPANION_NO_EXTENSION. Null where there is none. */
  sdCompanionPath(p: Handle, dataPath: string, kind: number, extension: number): string | null;
  sdDataPathForCompanion(p: Handle, path: string): string | null;
  /** A name of the record last read; null before one is read. */
  names(p: Handle, field: number): string | null;
  /** 1 valid, 0 not, -1 none read. */
  namesValid(p: Handle): number;
  nameLimit(p: Handle, field: number): number;
  /** Null if the text can be the name. */
  nameProblem(p: Handle, field: number, text: string): string | null;
  namePreview(p: Handle, field: number, text: string): string | null;
  stockName(p: Handle, field: number): string | null;

  nextWrite(p: Handle): Uint8Array<ArrayBuffer> | null;
  nextEvent(p: Handle): number;
  eventState(p: Handle): number;
  eventText(p: Handle): string | null;
  eventValues(p: Handle): Float64Array;
  eventPacket(p: Handle): Uint8Array<ArrayBuffer> | null;

  configNewFromDevice(p: Handle): Handle;
  /** ABI 21. */
  configNewFromOlderDevice(p: Handle): Handle;
  configNew(
    hardware: number,
    firmwareMajor: number,
    firmwareMinor: number,
    firmwareInternal: number,
    boardId: number,
    boardRevision: number,
    boardSpecial: number,
    data: Uint8Array,
  ): Handle;
  configFree(c: Handle): void;
  configBytes(c: Handle): Uint8Array<ArrayBuffer> | null;
  configSamplingRate(c: Handle): number;
  configSetSamplingRate(c: Handle, rateHz: number): number;
  configSettingCount(c: Handle): number;
  configSettingKey(c: Handle, i: number): string | null;
  configSettingLabel(c: Handle, i: number): string | null;
  configSettingIsText(c: Handle, i: number): number;
  configSettingReadOnly(c: Handle, i: number): string | null;
  configSettingOptionCount(c: Handle, i: number): number;
  configSettingOptionValue(c: Handle, i: number, j: number): number;
  configSettingOptionLabel(c: Handle, i: number, j: number): string | null;
  /** The return code, and the value C writes out (meaningful only for OK). */
  configGet(c: Handle, key: string): [code: number, value: number];
  configSet(c: Handle, key: string, value: number): number;
  configGetText(c: Handle, key: string): string | null;
  configSetText(c: Handle, key: string, text: string): number;
  configSensorCount(c: Handle): number;
  configSensorKey(c: Handle, i: number): string | null;
  configSensorEnabled(c: Handle, key: string): number;
  configSetSensorEnabled(c: Handle, key: string, on: boolean): number;
  configNoteCount(c: Handle): number;
  configNote(c: Handle, i: number): string | null;
  configProblemCount(c: Handle): number;
  configProblem(c: Handle, i: number): string | null;
  configMessage(c: Handle): string | null;
  /** ABI 22: configuration bytes 232 and 233. */
  /** ABI 34: why a sensor cannot be turned on; null when it can. */
  configSensorUnavailable(c: Handle, key: string): string | null;
  configExgModeCount(c: Handle): number;
  configExgModeLabel(c: Handle, i: number): string | null;
  configExgModeSensor(c: Handle, i: number): string | null;
  /** The ExG mode the chips are in: its index, -1 for none. */
  configExgMode(c: Handle): number;
  /** Puts the chips in mode `i`, or off for -1. */
  configSetExgMode(c: Handle, i: number): number;
  configRateRowCount(c: Handle): number;
  /** The return code, the sensor's key, its rate in hertz and whether it covers the sampling rate (1) or not (0). */
  configRateRow(c: Handle, i: number): [code: number, sensor: string | null, hz: number, covers: number];
  /** Why a setting is held or hidden; null when it is free. */
  configSettingGate(c: Handle, key: string): string | null;
  configSetEventChannel(c: Handle, on: boolean): number;
  configSetAudio(c: Handle, on: boolean): number;
  /** How many bytes the connected device's firmware's checks changed. */
  configApplyFirmwareRules(p: Handle, c: Handle): number;
  /** 1 if the value of byte 233 keeps raw audio, else 0. */
  audioModeRecordsSpeech(value: number): number;
  /** ABI 23: byte 232's button mode in two parts, whether presses are recorded (1 or 0) and what a
   * press does to logging (SHIMMER_BUTTON_LOGGING_*), and joined (SHIMMER_BUTTON_MODE_*, or
   * ERROR_REFUSED where the firmware has no mode for the two). ERROR_ARGUMENT for a value that is
   * not a byte, or a logging that is not one. */
  buttonModeRecordsPresses(raw: number): number;
  buttonModeLogging(raw: number): number;
  joinButtonMode(recordsPresses: boolean, logging: number): number;
  canRecordPressesWith(logging: number): number;
  withPressRecording(raw: number, userButtonEnable: boolean): number;
  /** The choices of what a press does: -1 and null out of range. */
  buttonLoggingOptionCount(): number;
  buttonLoggingOptionValue(i: number): number;
  buttonLoggingOptionLabel(i: number): string | null;
  /** ABI 24: the boards a host offers for the SR number, for a hardware version (10 a Shimmer3R,
   * any other the Shimmer3's): -1 and null out of range. */
  srBoardCount(hardware: number): number;
  srBoardId(hardware: number, i: number): number;
  srBoardName(hardware: number, i: number): string | null;
  srBoardLabel(hardware: number, i: number): string | null;

  verisenseNew(): Handle;
  verisenseFree(m: Handle): void;
  verisenseRequest(m: Handle, request: number, timeMs: number, data: Uint8Array): number;
  verisenseRequestBytes(m: Handle): Uint8Array<ArrayBuffer> | null;
  verisenseReceive(m: Handle, data: Uint8Array): number;
  verisenseReset(m: Handle): number;
  verisenseNextReceived(m: Handle): number;
  verisenseReceivedHeader(m: Handle): number;
  verisenseReceivedPayload(m: Handle): Uint8Array<ArrayBuffer> | null;
  verisenseReceivedDropped(m: Handle): number;
  verisenseParsePayload(m: Handle, kind: number, data: Uint8Array): number;
  verisensePayloadRecordCount(m: Handle): number;
  verisensePayloadFieldCount(m: Handle, record: number): number;
  verisensePayloadFieldKey(m: Handle, record: number, i: number): string | null;
  verisensePayloadFieldNumber(m: Handle, record: number, i: number): number;
  verisensePayloadFieldText(m: Handle, record: number, i: number): string | null;
  verisenseRefusal(m: Handle): string | null;
  verisenseCrcCheck(data: Uint8Array): number;
  verisenseConfigNew(
    hardwareMajor: number,
    hardwareMinor: number,
    firmwareMajor: number,
    firmwareMinor: number,
    firmwareInternal: number,
    data: Uint8Array,
  ): Handle;
  verisenseConfigFree(c: Handle): void;
  verisenseConfigBytes(c: Handle): Uint8Array<ArrayBuffer> | null;
  verisenseConfigSettingCount(c: Handle): number;
  verisenseConfigSettingKey(c: Handle, i: number): string | null;
  verisenseConfigSettingLabel(c: Handle, i: number): string | null;
  verisenseConfigSettingOptionCount(c: Handle, i: number): number;
  verisenseConfigSettingOptionValue(c: Handle, i: number, j: number): number;
  verisenseConfigSettingOptionLabel(c: Handle, i: number, j: number): string | null;
  /** The return code, and the value C writes out (meaningful only for OK). */
  verisenseConfigGet(c: Handle, key: string): [code: number, value: number];
  verisenseConfigSet(c: Handle, key: string, value: number): number;
  verisenseConfigSensorCount(c: Handle): number;
  verisenseConfigSensorKey(c: Handle, i: number): string | null;
  verisenseConfigSensorEnabled(c: Handle, key: string): number;
  verisenseConfigSetSensorEnabled(c: Handle, key: string, on: boolean): number;
  verisenseConfigNoteCount(c: Handle): number;
  verisenseConfigNote(c: Handle, i: number): string | null;
  verisenseConfigRefusal(c: Handle): string | null;
  /** 1 if this board and firmware stream the PPG only while the algorithm hub runs, where the board
   * offers the hub (ABI 29). */
  verisenseConfigPpgNeedsAlgorithmHub(c: Handle): number;
  /** The algorithm hub's issues in the bytes as they are, found afresh (ABI 29). */
  verisenseConfigIssueCount(c: Handle): number;
  verisenseConfigIssueKey(c: Handle, i: number): string | null;
  verisenseConfigIssue(c: Handle, i: number): string | null;

  /** A stream from an operational configuration; 0 for none. */
  verisenseStreamNew(config: Handle): Handle;
  verisenseStreamFree(s: Handle): void;
  verisenseStreamDecode(s: Handle, data: Uint8Array): number;
  /** The block decoded; 0 for none. */
  verisenseStreamBlock(s: Handle): Handle;
  verisenseStreamRefusal(s: Handle): string | null;
  verisenseFilesNew(): Handle;
  verisenseFilesFree(f: Handle): void;
  verisenseFilesRead(f: Handle, data: Uint8Array): number;
  verisenseFilesRecoverRtc(f: Handle): number;
  verisenseFilesCount(f: Handle): number;
  verisenseFilesPayloadCount(f: Handle, file: number): number;
  verisenseFilesPayloadFieldCount(f: Handle, file: number, payload: number): number;
  verisenseFilesPayloadFieldKey(f: Handle, file: number, payload: number, i: number): string | null;
  verisenseFilesPayloadFieldNumber(f: Handle, file: number, payload: number, i: number): number;
  verisenseFilesPayloadFieldText(f: Handle, file: number, payload: number, i: number): string | null;
  verisenseFilesBlockCount(f: Handle, file: number, payload: number): number;
  /** 0 for none. */
  verisenseFilesBlock(f: Handle, file: number, payload: number, block: number): Handle;
  verisenseFilesProblemCount(f: Handle, file: number): number;
  verisenseFilesProblemFieldCount(f: Handle, file: number, problem: number): number;
  verisenseFilesProblemFieldKey(f: Handle, file: number, problem: number, i: number): string | null;
  verisenseFilesProblemFieldNumber(f: Handle, file: number, problem: number, i: number): number;
  verisenseFilesProblemFieldText(f: Handle, file: number, problem: number, i: number): string | null;
  verisenseBlockFieldCount(b: Handle): number;
  verisenseBlockFieldKey(b: Handle, i: number): string | null;
  verisenseBlockFieldNumber(b: Handle, i: number): number;
  verisenseBlockFieldText(b: Handle, i: number): string | null;
  verisenseBlockChannelCount(b: Handle): number;
  verisenseBlockChannelName(b: Handle, i: number): string | null;
  verisenseBlockChannelUnits(b: Handle, i: number): string | null;
  verisenseBlockChannelHasRaw(b: Handle, i: number): number;
  /** Every sample's time; empty for none. */
  verisenseBlockTimes(b: Handle): Float64Array;
  /** Every channel's values over the samples, channel by channel. */
  verisenseBlockCalibrated(b: Handle): Float64Array;
  verisenseBlockRaw(b: Handle): Float64Array;

  sdDataFileNew(): Handle;
  sdDataFileFree(f: Handle): void;
  sdDataFileReceive(f: Handle, data: Uint8Array): number;
  sdDataFileFinish(f: Handle): number;
  sdDataFileSamplingRate(f: Handle): number;
  sdDataFileRecords(f: Handle): number;
  sdDataFileDroppedRecords(f: Handle): number;
  sdDataFileChannelCount(f: Handle): number;
  sdDataFileChannelName(f: Handle, i: number): string | null;
  sdDataFileChannelUnits(f: Handle, i: number): string | null;
  sdDataFileChannelFormat(f: Handle, i: number): number;
  sdDataFileNextEvent(f: Handle): number;
  sdDataFileEventText(f: Handle): string | null;
  sdDataFileEventValues(f: Handle): Float64Array;
  sdDataFileEventPacket(f: Handle): Uint8Array<ArrayBuffer> | null;
  /** ABI 22: the header's bytes 225 and 226, raw; -1 until the header is read. */
  sdDataFileButtonLogMode(f: Handle): number;
  sdDataFileAudioMode(f: Handle): number;
  /** ABI 30: the header's calibration warnings, as `calibrationWarningCount` and the rest; 0 until
   * the header is read. */
  sdDataFileCalibrationWarningCount(f: Handle): number;
  sdDataFileCalibrationWarningKey(f: Handle, i: number): string | null;
  sdDataFileCalibrationWarning(f: Handle, i: number): string | null;

  /** The Bluetooth module's update (ABI 16): 0 for a null image, which a Uint8Array never is. */
  if820UpdateNew(image: Uint8Array, firstChunk: number): Handle;
  if820UpdateFree(u: Handle): void;
  if820UpdateStart(u: Handle, monotonicMs: number): number;
  if820UpdateOpened(u: Handle, attempt: number, secure: number, monotonicMs: number): number;
  if820UpdateOpenFailed(u: Handle, attempt: number, why: string, transient: number, monotonicMs: number): number;
  if820UpdateWritten(u: Handle, id: number, ok: number, monotonicMs: number): number;
  if820UpdateStatus(u: Handle, status: number, monotonicMs: number): number;
  if820UpdateLinkLost(u: Handle, monotonicMs: number): number;
  if820UpdateCancel(u: Handle, monotonicMs: number): number;
  if820UpdateTick(u: Handle, monotonicMs: number): number;
  /** -1 for none. */
  if820UpdateNextDeadline(u: Handle): number;
  if820UpdateNextStep(u: Handle): number;
  if820UpdateStepValues(u: Handle): Float64Array;
  if820UpdateStepBytes(u: Handle): Uint8Array<ArrayBuffer> | null;
  if820UpdateStepText(u: Handle): string | null;
  if820Unsupported(p: Handle): string | null;
  if820ModuleVersion(p: Handle, banner: string): string | null;
  /** 1 or 0. */
  if820UpdateAvailable(banner: string, latest: string): number;

  /** Reconnecting after a lost link (ABI 33): the default policy, the link lost at `nowMs`. */
  reconnectorNew(nowMs: number): Handle;
  /** The host's policy, the waits in whole milliseconds; `maxAttempts` and `maxDurationMs` -1 (any
   * negative whole number) for no limit. */
  reconnectorNewWithPolicy(
    initialDelayMs: number,
    retryDelayMs: number,
    backoffFactor: number,
    maxDelayMs: number,
    attemptTimeoutMs: number,
    settleMs: number,
    maxAttempts: number,
    maxDurationMs: number,
    nowMs: number,
  ): Handle;
  reconnectorFree(r: Handle): void;
  /** -1 if nothing is due. */
  reconnectorNextDeadline(r: Handle): number;
  reconnectorTick(r: Handle, nowMs: number): number;
  reconnectorAttemptSucceeded(r: Handle, attempt: number, nowMs: number): number;
  reconnectorAttemptFailed(r: Handle, attempt: number, nowMs: number): number;
  reconnectorCancel(r: Handle): number;
  /** RECONNECT_ACTION_*; NONE when there are no more. */
  reconnectorNextAction(r: Handle): number;
  /** The current action's 3 values: the attempt, the detail, the next try's wait or -1. */
  reconnectorActionValues(r: Handle): Float64Array;
  /** STREAM_RESUME_*: before, 0 or not; after, 1, 0, or -1 for unknown (both -1: no status). */
  planStreamResume(streamingBefore: number, sdLoggingBefore: number, streamingAfter: number, sdLoggingAfter: number): number;

  /** The dock protocol (ABI 17): a handle per serial port, fed and drained as a protocol is. */
  dockNew(): Handle;
  dockFree(d: Handle): void;
  dockConnect(d: Handle, monotonicMs: number, wallMs: number): number;
  dockReceive(d: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  dockTick(d: Handle, monotonicMs: number, wallMs: number): number;
  dockLinkLost(d: Handle, reason: string, monotonicMs: number, wallMs: number): number;
  dockReadBattery(d: Handle, monotonicMs: number, wallMs: number): number;
  dockReadRealTimeClock(d: Handle, monotonicMs: number, wallMs: number): number;
  dockSetRealTimeClock(d: Handle, monotonicMs: number, wallMs: number): number;
  dockReadConfiguration(d: Handle, monotonicMs: number, wallMs: number): number;
  dockWriteConfiguration(d: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  /** ABI 31: whether a configuration write sets the device's clock first (on by default). Sends
   * nothing. */
  dockSetClockWithConfiguration(d: Handle, on: boolean): number;
  /** 1 or 0; -1 for a null handle. */
  dockClockWithConfiguration(d: Handle): number;
  dockReadExpansionBoardMemory(d: Handle, offset: number, length: number, monotonicMs: number, wallMs: number): number;
  dockWriteExpansionBoardMemory(d: Handle, offset: number, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  dockReadBluetoothModuleVersion(d: Handle, monotonicMs: number, wallMs: number): number;
  dockStartFactoryTest(d: Handle, suite: number, monotonicMs: number, wallMs: number): number;
  /** ABI 21. */
  dockReadClockSetTime(d: Handle, monotonicMs: number, wallMs: number): number;
  /** NaN before it is read. */
  dockClockSetTime(d: Handle): number;
  dockWriteExpansionBoardId(d: Handle, offset: number, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  dockEnterBootloader(d: Handle, seconds: number, monotonicMs: number, wallMs: number): number;
  /** ABI 24: the SR number, each value a byte. */
  dockWriteExpansionBoard(
    d: Handle,
    boardId: number,
    revision: number,
    specialRevision: number,
    monotonicMs: number,
    wallMs: number,
  ): number;
  dockState(d: Handle): number;
  /** On the monotonic clock; negative if nothing is pending. */
  dockNextDeadline(d: Handle): number;
  dockMacAddress(d: Handle): string | null;
  dockConfiguration(d: Handle): Uint8Array<ArrayBuffer> | null;
  dockDevice(d: Handle, item: number): number;
  configNewFromDock(d: Handle): Handle;
  /** ABI 36: the docked device's calibrations, warnings and rewritten bytes, as the protocol's
   * calls give a connection's; the calibrations and warnings 0 before the configuration is read. */
  dockCalibrationCount(d: Handle): number;
  dockCalibrationSensorId(d: Handle, i: number): number;
  dockCalibrationRange(d: Handle, i: number): number;
  dockCalibrationSensorKey(d: Handle, i: number): string | null;
  dockCalibrationRangeLabel(d: Handle, i: number): string | null;
  dockCalibrationValues(d: Handle, i: number): Float64Array;
  dockCalibrationWarningCount(d: Handle): number;
  dockCalibrationWarningKey(d: Handle, i: number): string | null;
  dockCalibrationWarning(d: Handle, i: number): string | null;
  dockConfigRewrittenRangeCount(d: Handle): number;
  dockConfigRewrittenRangeStart(d: Handle, i: number): number;
  dockConfigRewrittenRangeLength(d: Handle, i: number): number;
  dockConfigRewrittenRangeMask(d: Handle, i: number): number;
  dockNextWrite(d: Handle): Uint8Array<ArrayBuffer> | null;
  dockNextEvent(d: Handle): number;
  dockEventState(d: Handle): number;
  dockEventText(d: Handle): string | null;
  /** Empty for an event without values. */
  dockEventValues(d: Handle): Float64Array;
  dockEventBytes(d: Handle): Uint8Array<ArrayBuffer> | null;
  dockNamesUnsupported(d: Handle): string | null;
  /** 1 valid, 0 not. */
  dockReadNames(d: Handle, record: Uint8Array): number;
  /** A name of the record last read; null before one is read. */
  dockNames(d: Handle, field: number): string | null;
  dockNamesProblem(d: Handle): string | null;
  /** Null before the device is identified, or for a name it would not take. */
  dockBuildNames(
    d: Handle,
    btClassic: string,
    ble: string,
    usbProduct: string,
    usbManufacturer: string,
  ): Uint8Array<ArrayBuffer> | null;
  dockNameLimit(d: Handle, field: number): number;
  dockNameProblem(d: Handle, field: number, text: string): string | null;
  dockNamePreview(d: Handle, field: number, text: string): string | null;
  dockStockName(d: Handle, field: number): string | null;

  /** A multi-slot dock's own protocol (ABI 18): a handle per base's command port, fed and drained
   * as a dock is. */
  smartDockNew(): Handle;
  smartDockFree(b: Handle): void;
  smartDockConnect(b: Handle, monotonicMs: number, wallMs: number): number;
  smartDockReceive(b: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  smartDockTick(b: Handle, monotonicMs: number, wallMs: number): number;
  smartDockLinkLost(b: Handle, reason: string, monotonicMs: number, wallMs: number): number;
  smartDockReadOccupancy(b: Handle, monotonicMs: number, wallMs: number): number;
  smartDockReadActiveSlot(b: Handle, monotonicMs: number, wallMs: number): number;
  smartDockSelectSlot(b: Handle, slot: number, access: number, monotonicMs: number, wallMs: number): number;
  smartDockDisconnectAllSlots(b: Handle, monotonicMs: number, wallMs: number): number;
  smartDockState(b: Handle): number;
  /** On the monotonic clock; negative if nothing is pending. */
  smartDockNextDeadline(b: Handle): number;
  /** A SHIMMER_DEVICE_ item of the base's version, 1 to 5; -1 before SDV$ is answered. */
  smartDockBase(b: Handle, item: number): number;
  smartDockSlotCount(b: Handle): number;
  smartDockNextWrite(b: Handle): Uint8Array<ArrayBuffer> | null;
  smartDockNextEvent(b: Handle): number;
  smartDockEventState(b: Handle): number;
  smartDockEventText(b: Handle): string | null;
  /** Empty for an event without values. */
  smartDockEventValues(b: Handle): Float64Array;
  /** The NeuroLynQ Span (ABI 41): a handle per Span's port, fed and drained as a dock is. */
  neurolynqSpanNew(): Handle;
  neurolynqSpanFree(s: Handle): void;
  neurolynqSpanConnect(s: Handle, monotonicMs: number, wallMs: number): number;
  neurolynqSpanReceive(s: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  neurolynqSpanTick(s: Handle, monotonicMs: number, wallMs: number): number;
  neurolynqSpanLinkLost(s: Handle, reason: string, monotonicMs: number, wallMs: number): number;
  neurolynqSpanReadSettings(s: Handle, monotonicMs: number, wallMs: number): number;
  neurolynqSpanWriteSettings(
    s: Handle,
    channel: number,
    group: number,
    address: number,
    windowTicks: number,
    monotonicMs: number,
    wallMs: number,
  ): number;
  neurolynqSpanSpectrumScan(s: Handle, monotonicMs: number, wallMs: number): number;
  neurolynqSpanSend(s: Handle, destination: number, payload: Uint8Array, monotonicMs: number, wallMs: number): number;
  neurolynqSpanRequestData(s: Handle, destination: number, monotonicMs: number, wallMs: number): number;
  neurolynqSpanRequestStatus(s: Handle, destination: number, monotonicMs: number, wallMs: number): number;
  neurolynqSpanStartRecording(s: Handle, destination: number, session: number, monotonicMs: number, wallMs: number): number;
  neurolynqSpanStopRecording(s: Handle, destination: number, monotonicMs: number, wallMs: number): number;
  neurolynqSpanStopAll(s: Handle, destination: number, monotonicMs: number, wallMs: number): number;
  neurolynqSpanTestCommand(s: Handle, destination: number, sub: number, led: number, monotonicMs: number, wallMs: number): number;
  neurolynqSpanSync(s: Handle, destination: number, monotonicMs: number, wallMs: number): number;
  neurolynqSpanSetSweep(s: Handle, windowTicks: number, highestAddress: number): number;
  neurolynqSpanState(s: Handle): number;
  /** On the monotonic clock; negative if nothing is pending. */
  neurolynqSpanNextDeadline(s: Handle): number;
  /** A SHIMMER_DEVICE_ item of the Span's version, 1 to 5; -1 until a Span has answered READ VER. */
  neurolynqSpanVersion(s: Handle, item: number): number;
  /** A SHIMMER_NEUROLYNQ_SPAN_SETTING_ item, 0 to 3, as last read; -1 before. */
  neurolynqSpanSettings(s: Handle, item: number): number;
  neurolynqSpanNextWrite(s: Handle): Uint8Array<ArrayBuffer> | null;
  neurolynqSpanNextEvent(s: Handle): number;
  neurolynqSpanEventState(s: Handle): number;
  neurolynqSpanEventText(s: Handle): string | null;
  /** Empty for an event without values. */
  neurolynqSpanEventValues(s: Handle): Float64Array;
  /** A radio event's payload after its AM id; null for another event. */
  neurolynqSpanEventBytes(s: Handle): Uint8Array<ArrayBuffer> | null;

  // A NeuroLynQ node over its own link (ABI 42)
  neurolynqNodeNew(): Handle;
  neurolynqNodeFree(n: Handle): void;
  neurolynqNodeConnect(n: Handle, monotonicMs: number, wallMs: number): number;
  neurolynqNodeReceive(n: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  neurolynqNodeTick(n: Handle, monotonicMs: number, wallMs: number): number;
  neurolynqNodeLinkLost(n: Handle, reason: string, monotonicMs: number, wallMs: number): number;
  neurolynqNodeReadBattery(n: Handle, monotonicMs: number, wallMs: number): number;
  neurolynqNodeReadRealTimeClock(n: Handle, monotonicMs: number, wallMs: number): number;
  neurolynqNodeSetRealTimeClock(n: Handle, monotonicMs: number, wallMs: number): number;
  neurolynqNodeReadClockSetTime(n: Handle, monotonicMs: number, wallMs: number): number;
  neurolynqNodeReadInfomem(n: Handle, offset: number, length: number, monotonicMs: number, wallMs: number): number;
  neurolynqNodeWriteInfomem(n: Handle, offset: number, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  neurolynqNodeReadRadioSettings(n: Handle, monotonicMs: number, wallMs: number): number;
  neurolynqNodeReadLiveRadioSettings(n: Handle, monotonicMs: number, wallMs: number): number;
  neurolynqNodeWriteRadioSettings(
    n: Handle,
    channel: number,
    group: number,
    address: number,
    windowTicks: number,
    monotonicMs: number,
    wallMs: number,
  ): number;
  neurolynqNodeSetLed(n: Handle, state: number, monotonicMs: number, wallMs: number): number;
  neurolynqNodeEnterBootloader(n: Handle, seconds: number, monotonicMs: number, wallMs: number): number;
  /** A Verisense node's storage (ABI 42): NOT_SENT to a ShimmerGQ. */
  neurolynqNodeReadStorageInfo(n: Handle, monotonicMs: number, wallMs: number): number;
  neurolynqNodeReadStorageSession(n: Handle, index: number, monotonicMs: number, wallMs: number): number;
  neurolynqNodeReadStorageFiles(n: Handle, handle: number, monotonicMs: number, wallMs: number): number;
  neurolynqNodeListStorage(n: Handle, monotonicMs: number, wallMs: number): number;
  neurolynqNodeReadStorageWindow(
    n: Handle,
    handle: number,
    file: number,
    offset: number,
    length: number,
    monotonicMs: number,
    wallMs: number,
  ): number;
  neurolynqNodeReadStorageFile(n: Handle, handle: number, file: number, size: number, monotonicMs: number, wallMs: number): number;
  neurolynqNodeDownloadStorage(n: Handle, stamp: string, monotonicMs: number, wallMs: number): number;
  neurolynqNodeEraseStorage(n: Handle, scope: number, handle: number, monotonicMs: number, wallMs: number): number;
  neurolynqNodeFormatStorage(n: Handle, mode: number, monotonicMs: number, wallMs: number): number;
  neurolynqNodeState(n: Handle): number;
  /** Monotonic ms, or -1: none. */
  neurolynqNodeNextDeadline(n: Handle): number;
  /** A SHIMMER_NEUROLYNQ_NODE_KIND_, or -1. */
  neurolynqNodeKind(n: Handle): number;
  /** A SHIMMER_DEVICE_ item of the node's version, or -1. */
  neurolynqNodeVersion(n: Handle, item: number): number;
  neurolynqNodeMac(n: Handle): string | null;
  /** A SHIMMER_NEUROLYNQ_NODE_BOARD_ item, or -1. */
  neurolynqNodeBoard(n: Handle, item: number): number;
  /** A SHIMMER_NEUROLYNQ_SPAN_SETTING_ item of the stored settings, or -1. */
  neurolynqNodeStoredSettings(n: Handle, item: number): number;
  /** ms since 1970, or -1: not read. */
  neurolynqNodeClockSetTime(n: Handle): number;
  neurolynqNodeNextWrite(n: Handle): Uint8Array<ArrayBuffer> | null;
  neurolynqNodeNextEvent(n: Handle): number;
  neurolynqNodeEventState(n: Handle): number;
  neurolynqNodeEventText(n: Handle): string | null;
  neurolynqNodeEventValues(n: Handle): Float64Array;
  neurolynqNodeEventBytes(n: Handle): Uint8Array<ArrayBuffer> | null;
  /** A NeuroLynQ node's files (ABI 42): a GQ-format file checked from its bytes, its header and
   * check read as named fields and a node's records in columns; a node's download planned and each
   * file verified; and the state a download refuses. `recordBytes` 0 takes a node's record size
   * from its header; `mac` "" checks no MAC. */
  neurolynqGqFileCheck(data: Uint8Array, recordBytes: number, mac: string): Handle;
  neurolynqGqFileFree(file: Handle): void;
  /** Null for a file that was checked, whatever its problems. */
  neurolynqGqFileRefusal(file: Handle): string | null;
  neurolynqGqFileFieldCount(file: Handle): number;
  neurolynqGqFileFieldKey(file: Handle, i: number): string | null;
  neurolynqGqFileFieldNumber(file: Handle, i: number): number;
  neurolynqGqFileFieldText(file: Handle, i: number): string | null;
  neurolynqGqFileProblemCount(file: Handle): number;
  neurolynqGqFileProblem(file: Handle, i: number): string | null;
  neurolynqGqFileRecordCount(file: Handle): number;
  /** A GQ_RECORD_ column; empty for a column the file does not have. */
  neurolynqGqFileRecords(file: Handle, column: number): Float64Array;
  neurolynqNodeBackupPlanNew(): Handle;
  neurolynqNodeBackupPlanFree(plan: Handle): void;
  neurolynqNodeBackupPlanAddSession(plan: Handle, handle: number, dbSession: number, trialFolder: string, sessionFolder: string): number;
  neurolynqNodeBackupPlanAddFile(plan: Handle, file: number, size: number): number;
  /** OK, or ERROR_REFUSED with `neurolynqNodeBackupPlanRefusal` saying why. */
  neurolynqNodeBackupPlanMake(plan: Handle, mac: string, stamp: string): number;
  neurolynqNodeBackupPlanRefusal(plan: Handle): string | null;
  neurolynqNodeBackupPlanMac(plan: Handle): string | null;
  neurolynqNodeBackupPlanStamp(plan: Handle): string | null;
  neurolynqNodeBackupPlanBytes(plan: Handle): number;
  neurolynqNodeBackupPlanFileCount(plan: Handle): number;
  neurolynqNodeBackupPlanFilePath(plan: Handle, i: number): string | null;
  neurolynqNodeBackupPlanFileSession(plan: Handle, i: number): number;
  neurolynqNodeBackupPlanFileHandle(plan: Handle, i: number): number;
  neurolynqNodeBackupPlanFileNumber(plan: Handle, i: number): number;
  neurolynqNodeBackupPlanFileSize(plan: Handle, i: number): number;
  /** Null for a file that may be published; otherwise why not. */
  neurolynqNodeBackupPlanVerify(plan: Handle, i: number, data: Uint8Array, deviceMac: string): string | null;
  /** Null for a state a download runs in. */
  neurolynqNodeStorageRefusal(state: number, flags: number): string | null;
  /** A NeuroLynQ trial's plan (ABI 42): slots, channels, a survey and the nodes dealt across the
   * Spans. A spectrum is 86 dBm from 2400 MHz, NaN for a point not measured; `allowed` a mask, bit
   * n for channel n. */
  neurolynqSlotIndex(address: number): number;
  neurolynqAddressesCollide(a: number, b: number): number;
  neurolynqWindowMs(ticks: number): number;
  neurolynqWindowTicks(windowMs: number): number;
  neurolynqSlotOffsetMs(address: number, windowMs: number): number;
  /** The addresses two bytes each, big-endian. */
  neurolynqSweepDurationMs(addresses: Uint8Array, windowMs: number): number;
  neurolynqMaxNodesPerSpan(samplingHz: number, windowMs: number): number;
  neurolynqSlotFitNew(): Handle;
  neurolynqSlotFitFree(f: Handle): void;
  neurolynqSlotFitAdd(f: Handle, address: number, offsetMs: number): number;
  /** [windowMs, interceptMs, slots, residualMs]; empty until two slots have replied. */
  neurolynqSlotFitValues(f: Handle): Float64Array;
  neurolynqChannelValue(spectrum: ArrayLike<number>, channel: number, item: number): number;
  neurolynqChannelRanked(spectrum: ArrayLike<number>, allowed: number, metric: number, place: number): number;
  neurolynqChannelRated(spectrum: ArrayLike<number>, metric: number): number;
  neurolynqChannelAssigned(spectrum: ArrayLike<number>, allowed: number, metric: number, span: number): number;
  neurolynqSpectrumSurveyNew(samplesToGet: number, percentile: number): Handle;
  neurolynqSpectrumSurveyFree(s: Handle): void;
  neurolynqSpectrumSurveyAdd(s: Handle, spectrum: ArrayLike<number>): number;
  neurolynqSpectrumSurveySweeps(s: Handle): number;
  neurolynqSpectrumSurveyComplete(s: Handle): number;
  neurolynqSpectrumSurveyProgress(s: Handle): number;
  /** 86 dBm, NaN for a point read in fewer than half the sweeps; empty before the first sweep. */
  neurolynqSpectrumSurveyReduce(s: Handle): Float64Array;
  neurolynqTrialPlanNew(): Handle;
  neurolynqTrialPlanFree(p: Handle): void;
  neurolynqTrialPlanSet(p: Handle, option: number, value: number): number;
  neurolynqTrialPlanAddIdInUse(p: Handle, channel: number, id: number): number;
  /** Each Span's channel, one byte each. */
  neurolynqTrialPlanPair(p: Handle, channels: Uint8Array, nodes: number): number;
  neurolynqTrialPlanPlan(
    p: Handle,
    spectrum: ArrayLike<number>,
    allowed: number,
    metric: number,
    spans: number,
    nodes: number,
  ): number;
  neurolynqTrialPlanValue(p: Handle, item: number): number;
  neurolynqTrialPlanSpan(p: Handle, span: number, item: number): number;
  neurolynqTrialPlanNode(p: Handle, node: number, item: number): number;
  neurolynqTrialPlanNodeText(p: Handle, node: number): string | null;
  /** A serial port's probe (ABI 42): fed and drained as a protocol is. USB ids 0 for one not
   * known; nativeFirst 1, 0, or -1 by the ids. */
  neurolynqUsbPortKind(vendor: number, product: number): number;
  neurolynqPortProbeNew(usbVendor: number, usbProduct: number, timeoutMs: number, nativeFirst: number): Handle;
  neurolynqPortProbeFree(p: Handle): void;
  neurolynqPortProbeStart(p: Handle, monotonicMs: number): number;
  neurolynqPortProbeReceive(p: Handle, data: Uint8Array, monotonicMs: number): number;
  neurolynqPortProbeTick(p: Handle, monotonicMs: number): number;
  /** On the monotonic clock; negative if nothing is pending. */
  neurolynqPortProbeNextDeadline(p: Handle): number;
  neurolynqPortProbeNextWrite(p: Handle): Uint8Array<ArrayBuffer> | null;
  /** A SHIMMER_NEUROLYNQ_PROBE_ role; -1 until decided. */
  neurolynqPortProbeRole(p: Handle): number;
  /** A SHIMMER_DEVICE_ item, 1 to 5, of the READ VER reply; -1 when none was read. */
  neurolynqPortProbeVersion(p: Handle, item: number): number;
  neurolynqPortProbeStepCount(p: Handle): number;
  neurolynqPortProbeStepText(p: Handle, step: number, item: number): string | null;
  /** An SD session's reader (ABI 19): fed and drained as an SD data file's reader is. */
  sdSessionNew(): Handle;
  sdSessionFree(s: Handle): void;
  /** The names one per line: how many files chosen, or ERROR_REFUSED (`sdSessionRefusal`). */
  sdSessionChooseFiles(s: Handle, names: string): number;
  sdSessionFileName(s: Handle, i: number): string | null;
  sdSessionRefusal(s: Handle): string | null;
  sdSessionStartFile(s: Handle, name: string): number;
  sdSessionReceive(s: Handle, data: Uint8Array): number;
  sdSessionFinishFile(s: Handle): number;
  sdSessionFinish(s: Handle): number;
  sdSessionSamplingRate(s: Handle): number;
  sdSessionRecords(s: Handle): number;
  sdSessionDroppedRecords(s: Handle): number;
  sdSessionChannelCount(s: Handle): number;
  sdSessionChannelName(s: Handle, i: number): string | null;
  sdSessionChannelUnits(s: Handle, i: number): string | null;
  sdSessionChannelFormat(s: Handle, i: number): number;
  sdSessionNextEvent(s: Handle): number;
  sdSessionEventText(s: Handle): string | null;
  sdSessionEventValues(s: Handle): Float64Array;
  sdSessionEventPacket(s: Handle): Uint8Array<ArrayBuffer> | null;
  /** ABI 22: as an SD data file's, of the session's last file whose header was accepted. */
  sdSessionButtonLogMode(s: Handle): number;
  sdSessionAudioMode(s: Handle): number;

  /** A factory test report (ABI 19), read from its text; 0 for none. Its records' fields are read
   * as a Verisense payload's are: record 0 the report, then a record per test. */
  factoryTestReportParse(text: string): Handle;
  factoryTestReportFree(r: Handle): void;
  factoryTestReportRecordCount(r: Handle): number;
  factoryTestReportFieldCount(r: Handle, record: number): number;
  factoryTestReportFieldKey(r: Handle, record: number, i: number): string | null;
  factoryTestReportFieldNumber(r: Handle, record: number, i: number): number;
  factoryTestReportFieldText(r: Handle, record: number, i: number): string | null;
  factoryTestReportFailedCount(r: Handle): number;
  /** -1 out of range. */
  factoryTestReportFailedNumber(r: Handle, i: number): number;
  /** Null where the bit names no test. */
  factoryTestReportFailedTest(r: Handle, i: number): string | null;

  /** A Verisense on one link (ABI 20): fed and drained as a protocol is, on the monotonic clock
   * alone. */
  verisenseSessionNew(): Handle;
  verisenseSessionFree(s: Handle): void;
  verisenseSessionConnect(s: Handle, monotonicMs: number): number;
  verisenseSessionReceive(s: Handle, data: Uint8Array, monotonicMs: number): number;
  verisenseSessionTick(s: Handle, monotonicMs: number): number;
  verisenseSessionLinkLost(s: Handle, monotonicMs: number): number;
  verisenseSessionStartStreaming(s: Handle, monotonicMs: number): number;
  verisenseSessionStopStreaming(s: Handle, monotonicMs: number): number;
  verisenseSessionWriteOperationalConfig(s: Handle, data: Uint8Array, monotonicMs: number): number;
  verisenseSessionSync(s: Handle, monotonicMs: number): number;
  verisenseSessionState(s: Handle): number;
  verisenseSessionNextDeadline(s: Handle): number;
  verisenseSessionProductionFieldCount(s: Handle): number;
  verisenseSessionProductionFieldKey(s: Handle, i: number): string | null;
  verisenseSessionProductionFieldNumber(s: Handle, i: number): number;
  verisenseSessionProductionFieldText(s: Handle, i: number): string | null;
  verisenseSessionOperational(s: Handle): Uint8Array<ArrayBuffer> | null;
  verisenseSessionNextWrite(s: Handle): Uint8Array<ArrayBuffer> | null;
  verisenseSessionWriteWithResponse(s: Handle): number;
  verisenseSessionNextEvent(s: Handle): number;
  verisenseSessionEventState(s: Handle): number;
  verisenseSessionEventText(s: Handle): string | null;
  verisenseSessionEventValues(s: Handle): Float64Array;
  verisenseSessionEventBytes(s: Handle): Uint8Array<ArrayBuffer> | null;
  /** ABI 23: the session's operations, each from READY and ending with one
   * VERISENSE_OPERATION_RESULT; ERROR_ARGUMENT for a number out of its range, nothing done. */
  verisenseSessionReadCalibration(s: Handle, monotonicMs: number): number;
  verisenseSessionWriteCalibration(s: Handle, data: Uint8Array, monotonicMs: number): number;
  verisenseSessionMax86xxxLedTest(s: Handle, start: boolean, monotonicMs: number): number;
  verisenseSessionDebugCommand(s: Handle, command: number, arg0: number, arg1: number, monotonicMs: number): number;
  verisenseSessionRunFactoryTestReport(
    s: Handle,
    hardwareMajor: number,
    hardwareMinor: number,
    hardwareInternal: number,
    suite: number,
    quietMs: number,
    monotonicMs: number,
  ): number;

  /** Whether a host tries a Verisense connection again (ABI 20), across its sessions. */
  verisenseConnectRetryNew(retries: number): Handle;
  verisenseConnectRetryFree(r: Handle): void;
  verisenseConnectRetryBegin(r: Handle): number;
  verisenseConnectRetryCancel(r: Handle): number;
  verisenseConnectRetryFailed(r: Handle, cause: number): number;
  verisenseConnectRetryAgain(r: Handle): number;
  verisenseConnectRetryReason(r: Handle): string | null;

  /** A Verisense's firmware update (ABI 20): an attempt, or the buttonless entry, drained of its
   * steps as a module update is; and the attempts a host makes. */
  verisenseDfuNew(
    transport: number,
    writeSize: number,
    packetGapMs: number,
    init: Uint8Array,
    image: Uint8Array,
    pingId: number,
    objectAttempts: number,
    requestTimeoutMs: number,
  ): Handle;
  verisenseDfuNewButtonless(): Handle;
  verisenseDfuFree(d: Handle): void;
  verisenseDfuStart(d: Handle, monotonicMs: number): number;
  verisenseDfuReceived(d: Handle, data: Uint8Array, monotonicMs: number): number;
  verisenseDfuWritten(d: Handle, id: number, ok: number, monotonicMs: number): number;
  verisenseDfuLinkLost(d: Handle, monotonicMs: number): number;
  verisenseDfuCancel(d: Handle, monotonicMs: number): number;
  verisenseDfuTick(d: Handle, monotonicMs: number): number;
  verisenseDfuNextDeadline(d: Handle): number;
  verisenseDfuWriteSize(d: Handle): number;
  verisenseDfuNextStep(d: Handle): number;
  verisenseDfuStepValues(d: Handle): Float64Array;
  verisenseDfuStepBytes(d: Handle): Uint8Array<ArrayBuffer> | null;
  verisenseDfuStepText(d: Handle): string | null;
  verisenseDfuAttemptsNew(stage: number, total: number): Handle;
  verisenseDfuAttemptsFree(a: Handle): void;
  verisenseDfuAttemptsTotal(a: Handle): number;
  verisenseDfuAttemptsAttempt(a: Handle): number;
  verisenseDfuAttemptsFailed(a: Handle, complete: number, cancelled: number, transient: number): number;
  verisenseDfuAttemptsStatus(a: Handle): string | null;

  /** 1 if this reply header to WRITE_DFU_MODE over USB says the update goes over BLE. */
  verisenseUsbDfuRefused(header: number): number;

  /** A Verisense's calibration blob (ABI 20); a stream's or files' samples calibrated with it. */
  verisenseCalibrationNew(): Handle;
  verisenseCalibrationFree(c: Handle): void;
  verisenseCalibrationParse(c: Handle, data: Uint8Array): number;
  verisenseCalibrationSeed(
    c: Handle,
    hardwareMajor: number,
    hardwareMinor: number,
    firmwareMajor: number,
    firmwareMinor: number,
    firmwareInternal: number,
  ): number;
  verisenseCalibrationRefusal(c: Handle): string | null;
  verisenseCalibrationBytes(c: Handle): Uint8Array<ArrayBuffer> | null;
  verisenseCalibrationValues(c: Handle): Float64Array;
  verisenseCalibrationBlockCount(c: Handle): number;
  verisenseCalibrationBlockValues(c: Handle, i: number): Float64Array;
  verisenseCalibrationBlockData(c: Handle, i: number): Uint8Array<ArrayBuffer> | null;
  verisenseCalibrationImu(c: Handle, sensorId: number, range: number): Float64Array;
  verisenseCalibrationCrc(data: Uint8Array): number;
  verisenseCalibrationSensorCount(hardwareMajor: number, hardwareMinor: number): number;
  verisenseCalibrationSensor(hardwareMajor: number, hardwareMinor: number, i: number): number;
  verisenseCalibrationFirmwareHasBlob(firmwareMajor: number, firmwareMinor: number, firmwareInternal: number): number;
  verisenseStreamSetCalibration(s: Handle, c: Handle): number;
  verisenseFilesSetCalibration(f: Handle, c: Handle): number;

  /** A Verisense's factory test report (ABI 20), read into a factory test report's handle. */
  verisenseFactoryTestReportParse(text: string): Handle;

  /** The files written beside a data file (ABI 22): an event file, an audio WAV's header (with the
   * whole file's length, a whole number, or 0 where it is not known) or an audio fingerprint file,
   * read from its bytes into records of fields, read as a factory test report's are. A file that
   * does not read has no records, and a refusal. */
  eventFileParse(data: Uint8Array): Handle;
  audioWavHeaderParse(data: Uint8Array, fileLength: number): Handle;
  audioFingerprintFileParse(data: Uint8Array): Handle;
  fileRecordsFree(r: Handle): void;
  /** Null for a file that reads. */
  fileRecordsRefusal(r: Handle): string | null;
  fileRecordsRecordCount(r: Handle): number;
  fileRecordsFieldCount(r: Handle, record: number): number;
  fileRecordsFieldKey(r: Handle, record: number, i: number): string | null;
  fileRecordsFieldNumber(r: Handle, record: number, i: number): number;
  fileRecordsFieldText(r: Handle, record: number, i: number): string | null;

  /** A Verisense host's utilities (ABI 23): each that takes a Verisense's messages gives its text,
   * or null where it has none, the messages' `verisenseRefusal` then saying why where the library
   * refused (empty otherwise). Times are whole milliseconds since 1970, which may be negative. */
  verisensePairingPin(m: Handle, uniqueId: string): string | null;
  verisenseDefaultPasskey(passkeyId: string): string | null;
  /** `part`: 0 the prefix, 1 the passkey ID, 2 the ID. */
  verisenseAdvertisedNamePart(m: Handle, name: string, part: number): string | null;
  verisenseBuildAdvertisedName(m: Handle, prefix: string, passkeyId: string, uniqueId: string): string | null;
  verisenseMacIdFromName(m: Handle, name: string): string | null;
  verisenseDeviceFileTag(m: Handle, idOrName: string): string | null;
  verisenseBinaryFileName(m: Handle, uploadTimeMs: number, firstPayloadIndex: number): string | null;
  verisenseCalibrationFileName(m: Handle, readTimeMs: number, calibrationCrc: number): string | null;
  verisenseParsedCsvFileName(m: Handle, startTimeMs: number, dataSource: string, firstPayloadIndex: number): string | null;
  /** `i`: 0 the trial's folder, 1 the participant's, 2 the sensor's. */
  verisenseSensorFolder(m: Handle, trialId: string, participantId: string, sensorUniqueId: string, i: number): string | null;
  verisenseDuplicateFileName(m: Handle, fileName: string, duplicateIndex: number): string | null;
  /** `existing`: the names already there, each UTF-8 and ended by a NUL, one after another. */
  verisenseNextAvailableFileName(m: Handle, fileName: string, existing: Uint8Array): string | null;
  verisenseChargerStatusText(
    hardwareMajor: number,
    hardwareMinor: number,
    hardwareInternal: number,
    statusValue: number,
  ): string | null;
  verisenseFirmwareVersionText(m: Handle, major: number, minor: number, internal: number): string | null;

  // --- The recorded sensor (ABI 25): `recorded_*` ------------------------------------------------
  recordedNew(): Handle;
  recordedFree(r: Handle): void;
  recordedAddTrace(r: Handle, text: string): number;
  recordedAnswers(r: Handle): number;
  recordedSetOption(r: Handle, option: number, value: number): number;
  recordedSetVersionAfterUpdate(r: Handle, text: string): number;
  recordedOpen(r: Handle, monotonicMs: number): number;
  recordedIsOpen(r: Handle): number;
  recordedWrite(r: Handle, data: Uint8Array, monotonicMs: number): number;
  recordedSent(r: Handle, id: number): number;
  recordedClose(r: Handle): number;
  recordedDrop(r: Handle, reason: string): number;
  recordedHold(r: Handle, prefix: Uint8Array): number;
  recordedHeld(r: Handle, hold: number): number;
  recordedRelease(r: Handle, hold: number, monotonicMs: number): number;
  recordedFailNext(r: Handle, prefix: Uint8Array, reply: Uint8Array): number;
  recordedPush(r: Handle, data: Uint8Array, monotonicMs: number): number;
  recordedUpdateOpen(r: Handle, monotonicMs: number): number;
  recordedUpdateReconnect(r: Handle, monotonicMs: number): number;
  recordedUpdateWrite(r: Handle, toData: number, data: Uint8Array, monotonicMs: number): number;
  recordedUpdateClose(r: Handle): number;
  recordedNextAction(r: Handle): number;
  recordedActionId(r: Handle): number;
  recordedActionAfterMs(r: Handle): number;
  recordedActionBytes(r: Handle): Uint8Array<ArrayBuffer> | null;
  recordedActionText(r: Handle): string | null;
  recordedActionStatus(r: Handle): number;
}

/** A board's three values for the SR number's writes (C ABI 24); a RangeError for one that is not
 * a byte, which the C ABI would refuse as an argument. */
export function boardValues(boardId: number, revision: number, specialRevision: number): [number, number, number] {
  const values: [number, number, number] = [boardId, revision, specialRevision];
  const names = ["ID", "revision", "special revision"];
  values.forEach((v, i) => {
    if (!Number.isInteger(v) || v < 0 || v > 0xff) throw new RangeError(`an SR board's ${names[i]} is a byte, not ${v}`);
  });
  return values;
}

/** Throws for a negative return code. */
export function check(code: number, what: string): void {
  if (code === ERROR_INTERNAL) {
    throw new Error(`the shimmer-host-core library failed internally; this ${what} can no longer be used`);
  }
  if (code < 0) throw new Error(`the shimmer-host-core library refused the call (${code})`);
}
