/**
 * The core's C ABI (include/shimmer_host_core.h) one to one, with values where it has pointers:
 * what the classes in this package call, and what an engine implements. The WebAssembly engine is
 * `WasmCore`; a React Native app's is a native module (REACT_NATIVE.md). The classes never see an
 * engine's memory.
 */

/** The ABI version this binding is written for: SHIMMER_HOST_CORE_ABI_VERSION. */
export const ABI_VERSION = 53;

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
/** What `clockDriftAdd` returns (ABI 50): SHIMMER_CLOCK_DRIFT_. */
export const CLOCK_DRIFT_READING = 1;
export const CLOCK_DRIFT_HOST_STEP = 2;
export const CLOCK_DRIFT_DEVICE_STEP = 3;

/** A protocol, a configuration, an SD data file reader, a Verisense's messages, its operational
 * configuration, its data stream, its files, a data block of either, a module update, a dock, a base,
 * an SD session's reader, a factory test report, a file's records, a reconnect or a clock-drift
 * monitor in the core; 0 is none. */
export type Handle = number;

/**
 * The C ABI's functions, named without their `shimmer_host_core_` prefix (a protocol's
 * `shimmer_host_core_logandstream_new` is `protocolNew`, a configuration's `config_*` are `config*`, an SD
 * data file reader's `sd_data_file_*` are `sdDataFile*`, a Verisense's `verisense_*` are
 * `verisense*`, the Bluetooth module's update's `if820_update_*` are `if820Update*`, a dock's
 * `dock_*` are `dock*`, a base's `smart_dock_*` are `smartDock*`, an SD session's `sd_session_*`
 * are `sdSession*`, a factory test report's `factory_test_report_*` are `factoryTestReport*`, a
 * file's records' `file_records_*` are `fileRecords*`, a reconnect's `reconnector_*` are
 * `reconnector*`, a clock-drift monitor's `clock_drift_*` are `clockDrift*`), and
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

  logandstreamNew(): Handle;
  logandstreamFree(p: Handle): void;
  logandstreamConnect(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamReceive(p: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  logandstreamTick(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamStartStreaming(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamStopStreaming(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamStartDataRateTest(p: Handle, durationMs: number, monotonicMs: number, wallMs: number): number;
  logandstreamSetSamplingRate(p: Handle, rateHz: number, monotonicMs: number, wallMs: number): number;
  logandstreamReadBattery(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamReadStatus(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamLinkLost(p: Handle, reason: string, monotonicMs: number, wallMs: number): number;
  logandstreamWriteConfiguration(p: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  logandstreamWriteExgRegisters(p: Handle, registers: Uint8Array, monotonicMs: number, wallMs: number): number;
  /** The offset (3), sensitivity (3) and alignment (9) as C takes them. */
  logandstreamWriteCalibration(
    p: Handle,
    sensorId: number,
    range: number,
    offset: ArrayLike<number>,
    sensitivity: ArrayLike<number>,
    alignment: ArrayLike<number>,
    monotonicMs: number,
    wallMs: number,
  ): number;
  logandstreamReadRealTimeClock(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamSetRealTimeClock(p: Handle, monotonicMs: number, wallMs: number): number;
  /** ABI 27: the clock set to `atMs`, milliseconds since the Unix epoch, a whole number. */
  logandstreamSetRealTimeClockAt(p: Handle, atMs: number, monotonicMs: number, wallMs: number): number;
  /** ABI 27: whether the core sets the device's clock on its own. */
  logandstreamSetAutoClock(p: Handle, on: boolean): number;
  /** 1 or 0; -1 for a null handle. */
  logandstreamAutoClock(p: Handle): number;
  /** ABI 38: whether the core keeps a quiet READY link awake with a status read. */
  logandstreamSetKeepAlive(p: Handle, on: boolean): number;
  /** 1 or 0; -1 for a null handle. */
  logandstreamKeepAlive(p: Handle): number;
  /** ABI 39: whether the core writes to the device every 2 s while streaming. */
  logandstreamSetStreamKeepAlive(p: Handle, on: boolean): number;
  /** 1 or 0; -1 for a null handle. */
  logandstreamStreamKeepAlive(p: Handle): number;
  /** ABI 40: whether a Shimmer3R's first command after the handshake waits for the host's side of
   * the link to be quiet. */
  logandstreamSetFirstStreamQuiet(p: Handle, on: boolean): number;
  /** 1 or 0; -1 for a null handle. */
  logandstreamFirstStreamQuiet(p: Handle): number;
  /** ABI 32: whether a stream gets the RealTime channel, each sample's time on the device's clock. */
  logandstreamSetSensorClockTime(p: Handle, on: boolean): number;
  /** 1 or 0; -1 for a null handle. */
  logandstreamSensorClockTime(p: Handle): number;
  /** ABI 32: how the stream's RealTime values were placed, 5 values: the source (0 not placed yet,
   * 1 the host's clock, 2 estimated, 3 exact), the first sample's ms since 1970, its uncertainty in
   * ms (NaN the host's), the wraps added back, the exact anchor's wrap margin in ms (NaN otherwise).
   * Empty for a null handle. */
  logandstreamTimelineValues(p: Handle): Float64Array;
  logandstreamStartLogging(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamStopLogging(p: Handle, monotonicMs: number, wallMs: number): number;
  /** ABI 19. */
  logandstreamStartStreamingAndLogging(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamStopStreamingAndLogging(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamStartFactoryTest(p: Handle, suite: number, monotonicMs: number, wallMs: number): number;
  logandstreamReadBluetoothModuleVersion(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamToggleLed(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamUpdateSdLogConfig(p: Handle, monotonicMs: number, wallMs: number): number;
  /** ABI 21: the last small commands, and a Shimmer3 before LogAndStream v0.5.4. */
  logandstreamSetCrcMode(p: Handle, mode: number, monotonicMs: number, wallMs: number): number;
  logandstreamCrcMode(p: Handle): number;
  /** ABI 28: the checksum mode the handshake turns on, 0, 1 or 2. */
  logandstreamSetHandshakeCrcMode(p: Handle, mode: number): number;
  /** 0, 1 or 2; -1 for a null handle. */
  logandstreamHandshakeCrcMode(p: Handle): number;
  /** A whole number, as the times are. */
  logandstreamCrcFailures(p: Handle): number;
  logandstreamUpdateCalibrationDump(p: Handle, monotonicMs: number, wallMs: number): number;
  /** ABI 34: the configuration read again from the unit. */
  logandstreamReadConfiguration(p: Handle, monotonicMs: number, wallMs: number): number;
  /** ABI 26: a whole calibration dump, in `calibrationDump`'s form. */
  logandstreamWriteCalibrationDump(p: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  /** ABI 27: the inquiry and the calibration dump read again. */
  logandstreamInquire(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamReadCalibrationDump(p: Handle, monotonicMs: number, wallMs: number): number;
  /** ABI 35: `sensors` is empty (unchanged) or three bytes; -1 leaves `gsrRange` or `internalExpPower`
   * as it is. */
  logandstreamWriteRunningSettings(
    p: Handle,
    rateHz: number,
    sensors: Uint8Array,
    gsrRange: number,
    internalExpPower: number,
    monotonicMs: number,
    wallMs: number,
  ): number;
  /** ABI 24: the SR number, each value a byte. */
  logandstreamWriteExpansionBoard(
    p: Handle,
    boardId: number,
    revision: number,
    specialRevision: number,
    monotonicMs: number,
    wallMs: number,
  ): number;
  logandstreamReadConfigurationMemory(p: Handle, offset: number, length: number, monotonicMs: number, wallMs: number): number;
  logandstreamWriteConfigurationMemory(p: Handle, offset: number, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  logandstreamReadExpansionBoardMemory(p: Handle, offset: number, length: number, monotonicMs: number, wallMs: number): number;
  logandstreamWriteExpansionBoardMemory(p: Handle, offset: number, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  /** Null before a read by address. */
  logandstreamMemoryRead(p: Handle): Uint8Array<ArrayBuffer> | null;
  /** Its command and offset; empty before one. */
  logandstreamMemoryReadValues(p: Handle): Float64Array;
  logandstreamConfigure(p: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  /** ABI 22: the event channel and audio recording. */
  logandstreamProbeEventChannel(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamSetEventStream(p: Handle, enabled: boolean, monotonicMs: number, wallMs: number): number;
  logandstreamReadEventChannelStatus(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamProbeAudio(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamReadAudioStatus(p: Handle, monotonicMs: number, wallMs: number): number;
  /** 1 yes, 0 no, -1 not known yet. */
  logandstreamEventChannel(p: Handle): number;
  logandstreamAudio(p: Handle): number;
  logandstreamSdFreeSpace(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamSdListDirectory(p: Handle, path: string, start: number, monotonicMs: number, wallMs: number): number;
  logandstreamSdFileInfo(p: Handle, path: string, monotonicMs: number, wallMs: number): number;
  logandstreamSdDelete(p: Handle, path: string, monotonicMs: number, wallMs: number): number;
  /** The offset a whole number, as the times are. */
  logandstreamSdDownload(p: Handle, path: string, offset: number, monotonicMs: number, wallMs: number): number;
  logandstreamSdAbort(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamReadNames(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamWriteNames(
    p: Handle,
    btClassic: string,
    ble: string,
    usbProduct: string,
    usbManufacturer: string,
    monotonicMs: number,
    wallMs: number,
  ): number;
  logandstreamRestoreStockNames(p: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamSetRebootOnDisconnect(p: Handle, arm: boolean, monotonicMs: number, wallMs: number): number;

  logandstreamState(p: Handle): number;
  /** On the monotonic clock; negative if nothing is pending. */
  logandstreamNextDeadline(p: Handle): number;
  logandstreamSamplingRate(p: Handle): number;
  logandstreamChannelCount(p: Handle): number;
  logandstreamChannelName(p: Handle, i: number): string | null;
  logandstreamChannelUnits(p: Handle, i: number): string | null;
  logandstreamChannelFormat(p: Handle, i: number): number;
  logandstreamConfiguration(p: Handle): Uint8Array<ArrayBuffer> | null;
  /** ABI 26: the bytes the protocol last read; null until read. The channel IDs are empty, not
   * null, for an inquiry that lists none. */
  logandstreamCalibrationDump(p: Handle): Uint8Array<ArrayBuffer> | null;
  logandstreamInquiryResponse(p: Handle): Uint8Array<ArrayBuffer> | null;
  logandstreamInquiryChannelIds(p: Handle): Uint8Array<ArrayBuffer> | null;
  logandstreamStatusBytes(p: Handle): Uint8Array<ArrayBuffer> | null;
  /** 1 pushed, 0 a reply, -1 before a status. */
  logandstreamStatusPushed(p: Handle): number;
  /** ABI 34: the configuration bytes the firmware rewrites on a write, as runs; each of start,
   * length and mask is -1 past the count. */
  logandstreamConfigRewrittenRangeCount(p: Handle): number;
  logandstreamConfigRewrittenRangeStart(p: Handle, i: number): number;
  logandstreamConfigRewrittenRangeLength(p: Handle, i: number): number;
  logandstreamConfigRewrittenRangeMask(p: Handle, i: number): number;
  logandstreamDevice(p: Handle, item: number): number;
  /** Null when there is none. */
  logandstreamMacAddress(p: Handle): string | null;
  /** The calibrations listed afresh; the other calibration calls read that list. */
  logandstreamCalibrationCount(p: Handle): number;
  /** -1 out of range. */
  logandstreamCalibrationSensorId(p: Handle, i: number): number;
  logandstreamCalibrationRange(p: Handle, i: number): number;
  logandstreamCalibrationSensorKey(p: Handle, i: number): string | null;
  logandstreamCalibrationRangeLabel(p: Handle, i: number): string | null;
  /** Its 33 values; empty out of range. */
  logandstreamCalibrationValues(p: Handle, i: number): Float64Array;
  /** ABI 30: what to tell a person about the device's calibrations, found afresh (0 before the
   * handshake); the other calibration warning calls read that list. Null out of range. */
  logandstreamCalibrationWarningCount(p: Handle): number;
  logandstreamCalibrationWarningKey(p: Handle, i: number): string | null;
  logandstreamCalibrationWarning(p: Handle, i: number): string | null;
  /** The current SD_RESULT's entries. */
  logandstreamSdEntryCount(p: Handle): number;
  logandstreamSdEntryName(p: Handle, i: number): string | null;
  /** Its 4 values; empty out of range. */
  logandstreamSdEntryValues(p: Handle, i: number): Float64Array;
  logandstreamSdBackupPath(p: Handle, cardPath: string, importStamp: string): string | null;
  /** ABI 22: the files written beside a data file. The kinds and their extensions; null or 0 out
   * of range. */
  logandstreamSdCompanionKindCount(): number;
  logandstreamSdCompanionKindName(kind: number): string | null;
  logandstreamSdCompanionExtensionCount(kind: number): number;
  logandstreamSdCompanionExtension(kind: number, i: number): string | null;
  /** `extension`: an index into the kind's, or SD_COMPANION_NO_EXTENSION. Null where there is none. */
  logandstreamSdCompanionPath(p: Handle, dataPath: string, kind: number, extension: number): string | null;
  logandstreamSdDataPathForCompanion(p: Handle, path: string): string | null;
  /** A name of the record last read; null before one is read. */
  logandstreamNames(p: Handle, field: number): string | null;
  /** 1 valid, 0 not, -1 none read. */
  logandstreamNamesValid(p: Handle): number;
  /** ABI 47: the platform that wrote the record last read (NamePlatform); -1 none read. */
  logandstreamNamesPlatform(p: Handle): number;
  logandstreamNameLimit(p: Handle, field: number): number;
  /** Null if the text can be the name. */
  logandstreamNameProblem(p: Handle, field: number, text: string): string | null;
  logandstreamNamePreview(p: Handle, field: number, text: string): string | null;
  logandstreamStockName(p: Handle, field: number): string | null;

  logandstreamNextWrite(p: Handle): Uint8Array<ArrayBuffer> | null;
  logandstreamNextEvent(p: Handle): number;
  logandstreamEventState(p: Handle): number;
  logandstreamEventText(p: Handle): string | null;
  logandstreamEventValues(p: Handle): Float64Array;
  logandstreamEventPacket(p: Handle): Uint8Array<ArrayBuffer> | null;

  logandstreamConfigNewFromDevice(p: Handle): Handle;
  /** ABI 21. */
  logandstreamConfigNewFromOlderDevice(p: Handle): Handle;
  logandstreamConfigNew(
    hardware: number,
    firmwareMajor: number,
    firmwareMinor: number,
    firmwareInternal: number,
    boardId: number,
    boardRevision: number,
    boardSpecial: number,
    data: Uint8Array,
  ): Handle;
  logandstreamConfigFree(c: Handle): void;
  logandstreamConfigBytes(c: Handle): Uint8Array<ArrayBuffer> | null;
  logandstreamConfigSamplingRate(c: Handle): number;
  logandstreamConfigSetSamplingRate(c: Handle, rateHz: number): number;
  logandstreamConfigSettingCount(c: Handle): number;
  logandstreamConfigSettingKey(c: Handle, i: number): string | null;
  logandstreamConfigSettingLabel(c: Handle, i: number): string | null;
  logandstreamConfigSettingIsText(c: Handle, i: number): number;
  logandstreamConfigSettingReadOnly(c: Handle, i: number): string | null;
  logandstreamConfigSettingOptionCount(c: Handle, i: number): number;
  logandstreamConfigSettingOptionValue(c: Handle, i: number, j: number): number;
  logandstreamConfigSettingOptionLabel(c: Handle, i: number, j: number): string | null;
  /** The return code, and the value C writes out (meaningful only for OK). */
  logandstreamConfigGet(c: Handle, key: string): [code: number, value: number];
  logandstreamConfigSet(c: Handle, key: string, value: number): number;
  logandstreamConfigGetText(c: Handle, key: string): string | null;
  logandstreamConfigSetText(c: Handle, key: string, text: string): number;
  logandstreamConfigSensorCount(c: Handle): number;
  logandstreamConfigSensorKey(c: Handle, i: number): string | null;
  logandstreamConfigSensorEnabled(c: Handle, key: string): number;
  logandstreamConfigSetSensorEnabled(c: Handle, key: string, on: boolean): number;
  logandstreamConfigNoteCount(c: Handle): number;
  logandstreamConfigNote(c: Handle, i: number): string | null;
  logandstreamConfigProblemCount(c: Handle): number;
  logandstreamConfigProblem(c: Handle, i: number): string | null;
  logandstreamConfigMessage(c: Handle): string | null;
  /** ABI 22: configuration bytes 232 and 233. */
  /** ABI 34: why a sensor cannot be turned on; null when it can. */
  logandstreamConfigSensorUnavailable(c: Handle, key: string): string | null;
  logandstreamConfigExgModeCount(c: Handle): number;
  logandstreamConfigExgModeLabel(c: Handle, i: number): string | null;
  logandstreamConfigExgModeSensor(c: Handle, i: number): string | null;
  /** The ExG mode the chips are in: its index, -1 for none. */
  logandstreamConfigExgMode(c: Handle): number;
  /** Puts the chips in mode `i`, or off for -1. */
  logandstreamConfigSetExgMode(c: Handle, i: number): number;
  /** ABI 47: replaces ExG chip `chip`'s ten register bytes in the handle. */
  logandstreamConfigSetExgRegisters(c: Handle, chip: number, registers: Uint8Array): number;
  /** ABI 49: gives the configuration a calibration dump (the card's file); the records taken. */
  logandstreamConfigApplyCalibrationDump(c: Handle, data: Uint8Array): number;
  /** ABI 49: a sensor's calibration at one of its ranges, dated `calibTimeMs` (ms since 1970); the
   * offset (3), sensitivity (3) and alignment (9) as C takes them. */
  logandstreamConfigSetCalibrationForRange(
    c: Handle,
    sensorId: number,
    range: number,
    offset: ArrayLike<number>,
    sensitivity: ArrayLike<number>,
    alignment: ArrayLike<number>,
    calibTimeMs: number,
  ): number;
  /** ABI 49: the dump to write back to the card; null until one was given. */
  logandstreamConfigCalibrationDump(c: Handle): Uint8Array<ArrayBuffer> | null;
  logandstreamConfigRateRowCount(c: Handle): number;
  /** The return code, the sensor's key, its rate in hertz and whether it covers the sampling rate (1) or not (0). */
  logandstreamConfigRateRow(c: Handle, i: number): [code: number, sensor: string | null, hz: number, covers: number];
  /** Why a setting is held or hidden; null when it is free. */
  logandstreamConfigSettingGate(c: Handle, key: string): string | null;
  logandstreamConfigSetEventChannel(c: Handle, on: boolean): number;
  logandstreamConfigSetAudio(c: Handle, on: boolean): number;
  /** How many bytes the connected device's firmware's checks changed. */
  logandstreamConfigApplyFirmwareRules(p: Handle, c: Handle): number;
  /** 1 if the value of byte 233 keeps raw audio, else 0. */
  logandstreamAudioModeRecordsSpeech(value: number): number;
  /** ABI 45: the board's SHIMMER_LOGANDSTREAM_BOARD_* or'd; ERROR_ARGUMENT for a null handle. */
  logandstreamConfigBoardSupport(c: Handle): number;
  /** ABI 45: byte 232's SHIMMER_LOGANDSTREAM_BUTTON_* or'd; -1 without the event channel. */
  logandstreamConfigButtonLogModeBehaviour(c: Handle): number;
  /** ABI 45: 1 or 0 from byte 233 as written and as read back; -1 when it asks nothing, or for a
   * value that is not a byte. */
  logandstreamSoundLevelSupportedByReadback(written: number, readBack: number): number;
  /** ABI 45: what a text setting becomes when it is set empty; null for no such text setting. */
  logandstreamConfigDefaultText(c: Handle, key: string): string | null;
  /** ABI 45: 1 if the bytes were never written, else 0; ERROR_ARGUMENT for a null handle. */
  logandstreamConfigBlank(c: Handle): number;
  /** ABI 46: a calibration codec, holding a calibration dump apart from a device. */
  logandstreamCalibrationCodecNew(): Handle;
  logandstreamCalibrationCodecFree(c: Handle): void;
  /** ABI 46: a dump read, in place of the one held; ERROR_ARGUMENT for a null handle. */
  logandstreamCalibrationCodecParseDump(c: Handle, data: Uint8Array): number;
  /** ABI 46: a new dump of a device's version; ERROR_ARGUMENT for numbers past their fields. */
  logandstreamCalibrationCodecStartDump(
    c: Handle,
    hardwareVersion: number,
    firmwareIdentifier: number,
    firmwareMajor: number,
    firmwareMinor: number,
    firmwareInternal: number,
  ): number;
  /** ABI 46: the dump's stated length, then its version's five numbers. */
  logandstreamCalibrationCodecDumpHeader(c: Handle): Float64Array;
  logandstreamCalibrationCodecRecordCount(c: Handle): number;
  /** ABI 46: record i's sensor ID and range; -1 if out of range. */
  logandstreamCalibrationCodecRecordSensorId(c: Handle, i: number): number;
  logandstreamCalibrationCodecRecordRange(c: Handle, i: number): number;
  /** ABI 46: record i's time (8 bytes) and calibration bytes; null if out of range or none. */
  logandstreamCalibrationCodecRecordTime(c: Handle, i: number): Uint8Array<ArrayBuffer> | null;
  logandstreamCalibrationCodecRecordBytes(c: Handle, i: number): Uint8Array<ArrayBuffer> | null;
  /** ABI 46: a record added; ERROR_ARGUMENT unless the time is 8 bytes and the data at most 255. */
  logandstreamCalibrationCodecAddRecord(
    c: Handle,
    sensorId: number,
    range: number,
    time: Uint8Array,
    data: Uint8Array,
  ): number;
  /** ABI 46: the dump's bytes. */
  logandstreamCalibrationCodecDump(c: Handle): Uint8Array<ArrayBuffer> | null;
  /** ABI 46: a 21-byte record's 15 values; empty for one that holds none, or a bad scale. */
  logandstreamCalibrationCodecParseRecord(c: Handle, data: Uint8Array, sensitivityScale: number): Float64Array;
  /** ABI 46: a 21-byte record; null for a bad scale. */
  logandstreamCalibrationCodecRecord(
    c: Handle,
    offset: ArrayLike<number>,
    sensitivity: ArrayLike<number>,
    alignment: ArrayLike<number>,
    sensitivityScale: number,
  ): Uint8Array<ArrayBuffer> | null;
  /** ABI 46: a sensor's 15 default values at a range; empty for a sensor the IMU does not have. */
  logandstreamCalibrationCodecDefault(c: Handle, imu: number, sensorId: number, range: number): Float64Array;
  /** ABI 46: the ranges with defaults, bit r for range r. */
  logandstreamDefaultCalibrationRanges(imu: number, sensorId: number): number;
  /** ABI 46: the range whose defaults apply; -1 for a sensor the IMU does not have. */
  logandstreamDefaultCalibrationRange(imu: number, sensorId: number, range: number): number;
  /** ABI 46: 100 for a gyro, 1 for another inertial sensor, -1 for none. */
  logandstreamCalibrationSensitivityScale(sensorId: number): number;
  /** ABI 46: the calibrated units; null for a sensor ID that is not an inertial sensor's. */
  logandstreamCalibrationUnit(sensorId: number): string | null;
  /** ABI 23: byte 232's button mode in two parts, whether presses are recorded (1 or 0) and what a
   * press does to logging (SHIMMER_BUTTON_LOGGING_*), and joined (SHIMMER_BUTTON_MODE_*, or
   * ERROR_REFUSED where the firmware has no mode for the two). ERROR_ARGUMENT for a value that is
   * not a byte, or a logging that is not one. */
  logandstreamButtonModeRecordsPresses(raw: number): number;
  logandstreamButtonModeLogging(raw: number): number;
  logandstreamJoinButtonMode(recordsPresses: boolean, logging: number): number;
  logandstreamCanRecordPressesWith(logging: number): number;
  logandstreamWithPressRecording(raw: number, userButtonEnable: boolean): number;
  /** The choices of what a press does: -1 and null out of range. */
  logandstreamButtonLoggingOptionCount(): number;
  logandstreamButtonLoggingOptionValue(i: number): number;
  logandstreamButtonLoggingOptionLabel(i: number): string | null;
  /** ABI 24: the boards a host offers for the SR number, for a hardware version (10 a Shimmer3R,
   * any other the Shimmer3's): -1 and null out of range. */
  logandstreamSrBoardCount(hardware: number): number;
  logandstreamSrBoardId(hardware: number, i: number): number;
  logandstreamSrBoardName(hardware: number, i: number): string | null;
  logandstreamSrBoardLabel(hardware: number, i: number): string | null;

  verisenseNew(): Handle;
  verisenseFree(m: Handle): void;
  verisenseRequest(m: Handle, request: number, timeMs: number, data: Uint8Array): number;
  /** ABI 53: a production configuration from its fields, which `verisenseRequestBytes` then gives;
   * the passkey ID, the passkey and the prefix "" where not set. */
  verisenseBuildProductionConfig(
    m: Handle,
    verisenseId: string,
    hardwareMajor: number,
    hardwareMinor: number,
    hardwareInternal: number,
    firmwareMajor: number,
    firmwareMinor: number,
    firmwareInternal: number,
    passkeyId: string,
    passkey: string,
    advertisingNamePrefix: string,
    dfuEnabled: boolean,
  ): number;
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

  logandstreamSdDataFileNew(): Handle;
  logandstreamSdDataFileFree(f: Handle): void;
  logandstreamSdDataFileReceive(f: Handle, data: Uint8Array): number;
  logandstreamSdDataFileFinish(f: Handle): number;
  logandstreamSdDataFileSamplingRate(f: Handle): number;
  logandstreamSdDataFileRecords(f: Handle): number;
  logandstreamSdDataFileDroppedRecords(f: Handle): number;
  logandstreamSdDataFileChannelCount(f: Handle): number;
  logandstreamSdDataFileChannelName(f: Handle, i: number): string | null;
  logandstreamSdDataFileChannelUnits(f: Handle, i: number): string | null;
  logandstreamSdDataFileChannelFormat(f: Handle, i: number): number;
  logandstreamSdDataFileNextEvent(f: Handle): number;
  logandstreamSdDataFileEventText(f: Handle): string | null;
  logandstreamSdDataFileEventValues(f: Handle): Float64Array;
  logandstreamSdDataFileEventPacket(f: Handle): Uint8Array<ArrayBuffer> | null;
  /** ABI 22: the header's bytes 225 and 226, raw; -1 until the header is read. */
  logandstreamSdDataFileButtonLogMode(f: Handle): number;
  logandstreamSdDataFileAudioMode(f: Handle): number;
  /** ABI 30: the header's calibration warnings, as `calibrationWarningCount` and the rest; 0 until
   * the header is read. */
  logandstreamSdDataFileCalibrationWarningCount(f: Handle): number;
  logandstreamSdDataFileCalibrationWarningKey(f: Handle, i: number): string | null;
  logandstreamSdDataFileCalibrationWarning(f: Handle, i: number): string | null;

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
  /** ABI 47: `if820Unsupported`'s reason as a code (If820Unsupported); 0 if the module may be updated. */
  if820UnsupportedReason(p: Handle): number;
  /** ABI 47: the CRC-32 the update's VERIFY carries, unsigned. */
  if820Crc32(data: Uint8Array): number;
  if820ModuleVersion(p: Handle, banner: string): string | null;
  /** 1 or 0. */
  if820UpdateAvailable(banner: string, latest: string): number;
  /** ABI 48: as `if820UnsupportedReason` and `if820Unsupported`, for an image that is a test build
   * when `testBuild`. */
  if820UnsupportedReasonFor(p: Handle, testBuild: boolean): number;
  if820UnsupportedFor(p: Handle, testBuild: boolean): string | null;
  /** ABI 48: the test build an IF820 runs ("test_249"); null for a public release or another module. */
  if820ModuleBuild(p: Handle, banner: string): string | null;
  /** ABI 48: 1 or 0. `build` "" for a public release; `replaces` comma-separated, "" for none. */
  if820UpdateOffered(banner: string, version: string, build: string, replaces: string): number;
  /** ABI 48: 1 or 0. `build` "" for a public release. */
  if820UpdateInstalled(banner: string, version: string, build: string): number;
  /** ABI 48: the Bluetooth module's label from `readBluetoothModuleVersion`'s text; null for none. */
  logandstreamBluetoothModuleLabel(p: Handle, text: string): string | null;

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
  logandstreamPlanStreamResume(streamingBefore: number, sdLoggingBefore: number, streamingAfter: number, sdLoggingAfter: number): number;

  /** The clock drift (ABI 50): a monitor with the library's thresholds, 1 s for a step of the
   * device's clock and 0.5 s for the host's clock being set. */
  clockDriftNew(): Handle;
  /** The host's thresholds, in seconds. */
  clockDriftNewWithThresholds(deviceStepS: number, hostStepS: number): Handle;
  clockDriftFree(m: Handle): void;
  /** CLOCK_DRIFT_*: the two clocks in seconds since the Unix epoch, the round trip and the
   * monotonic clock in ms, which need not be whole. */
  clockDriftAdd(m: Handle, hostS: number, deviceS: number, roundTripMs: number, monotonicMs: number): number;
  /** The step the last reading added showed, in seconds; 0 for none. */
  clockDriftLastStepS(m: Handle): number;
  clockDriftRebaseline(m: Handle): number;
  clockDriftReset(m: Handle): number;
  /** NaN until the series has two readings at different times. */
  clockDriftPpm(m: Handle): number;
  clockDriftElapsedMinutes(m: Handle): number;
  clockDriftDeviceSteps(m: Handle): number;
  clockDriftHostSteps(m: Handle): number;
  clockDriftReadingCount(m: Handle): number;
  /** Reading `index`'s 5 values: the host's clock and the device's in seconds, the round trip and
   * the monotonic clock in ms, the offset in seconds. Empty past the last. */
  clockDriftReading(m: Handle, index: number): Float64Array;
  /** Row `index` of the CSV, 0 the names; null past the last reading. */
  clockDriftCsvRow(m: Handle, index: number): string | null;
  /** "# name: value", the value on one line. */
  clockDriftCsvMetadataRow(m: Handle, name: string, value: string): string | null;

  /** The dock protocol (ABI 17): a handle per serial port, fed and drained as a protocol is. */
  logandstreamDockNew(): Handle;
  logandstreamDockFree(d: Handle): void;
  logandstreamDockConnect(d: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamDockReceive(d: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  logandstreamDockTick(d: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamDockLinkLost(d: Handle, reason: string, monotonicMs: number, wallMs: number): number;
  logandstreamDockReadBattery(d: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamDockReadRealTimeClock(d: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamDockSetRealTimeClock(d: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamDockReadConfiguration(d: Handle, monotonicMs: number, wallMs: number): number;
  logandstreamDockWriteConfiguration(d: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  /** ABI 31: whether a configuration write sets the device's clock first (on by default). Sends
   * nothing. */
  logandstreamDockSetClockWithConfiguration(d: Handle, on: boolean): number;
  /** 1 or 0; -1 for a null handle. */
  logandstreamDockClockWithConfiguration(d: Handle): number;
  logandstreamDockReadExpansionBoardMemory(d: Handle, offset: number, length: number, monotonicMs: number, wallMs: number): number;
  logandstreamDockWriteExpansionBoardMemory(d: Handle, offset: number, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  logandstreamDockReadBluetoothModuleVersion(d: Handle, monotonicMs: number, wallMs: number): number;
  /** ABI 48: as `logandstreamBluetoothModuleLabel`. */
  logandstreamDockBluetoothModuleLabel(d: Handle, text: string): string | null;
  logandstreamDockStartFactoryTest(d: Handle, suite: number, monotonicMs: number, wallMs: number): number;
  /** ABI 21. */
  logandstreamDockReadClockSetTime(d: Handle, monotonicMs: number, wallMs: number): number;
  /** NaN before it is read. */
  logandstreamDockClockSetTime(d: Handle): number;
  logandstreamDockWriteExpansionBoardId(d: Handle, offset: number, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  logandstreamDockEnterBootloader(d: Handle, seconds: number, monotonicMs: number, wallMs: number): number;
  /** ABI 24: the SR number, each value a byte. */
  logandstreamDockWriteExpansionBoard(
    d: Handle,
    boardId: number,
    revision: number,
    specialRevision: number,
    monotonicMs: number,
    wallMs: number,
  ): number;
  logandstreamDockState(d: Handle): number;
  /** On the monotonic clock; negative if nothing is pending. */
  logandstreamDockNextDeadline(d: Handle): number;
  logandstreamDockMacAddress(d: Handle): string | null;
  logandstreamDockConfiguration(d: Handle): Uint8Array<ArrayBuffer> | null;
  logandstreamDockDevice(d: Handle, item: number): number;
  logandstreamConfigNewFromDock(d: Handle): Handle;
  /** ABI 36: the docked device's calibrations, warnings and rewritten bytes, as the protocol's
   * calls give a connection's; the calibrations and warnings 0 before the configuration is read. */
  logandstreamDockCalibrationCount(d: Handle): number;
  logandstreamDockCalibrationSensorId(d: Handle, i: number): number;
  logandstreamDockCalibrationRange(d: Handle, i: number): number;
  logandstreamDockCalibrationSensorKey(d: Handle, i: number): string | null;
  logandstreamDockCalibrationRangeLabel(d: Handle, i: number): string | null;
  logandstreamDockCalibrationValues(d: Handle, i: number): Float64Array;
  logandstreamDockCalibrationWarningCount(d: Handle): number;
  logandstreamDockCalibrationWarningKey(d: Handle, i: number): string | null;
  logandstreamDockCalibrationWarning(d: Handle, i: number): string | null;
  logandstreamDockConfigRewrittenRangeCount(d: Handle): number;
  logandstreamDockConfigRewrittenRangeStart(d: Handle, i: number): number;
  logandstreamDockConfigRewrittenRangeLength(d: Handle, i: number): number;
  logandstreamDockConfigRewrittenRangeMask(d: Handle, i: number): number;
  logandstreamDockNextWrite(d: Handle): Uint8Array<ArrayBuffer> | null;
  logandstreamDockNextEvent(d: Handle): number;
  logandstreamDockEventState(d: Handle): number;
  logandstreamDockEventText(d: Handle): string | null;
  /** Empty for an event without values. */
  logandstreamDockEventValues(d: Handle): Float64Array;
  logandstreamDockEventBytes(d: Handle): Uint8Array<ArrayBuffer> | null;
  logandstreamDockNamesUnsupported(d: Handle): string | null;
  /** 1 valid, 0 not. */
  logandstreamDockReadNames(d: Handle, record: Uint8Array): number;
  /** A name of the record last read; null before one is read. */
  logandstreamDockNames(d: Handle, field: number): string | null;
  logandstreamDockNamesProblem(d: Handle): string | null;
  /** ABI 47: the platform that wrote the record last read (NamePlatform); -1 none read. */
  logandstreamDockNamesPlatform(d: Handle): number;
  /** Null before the device is identified, or for a name it would not take. */
  logandstreamDockBuildNames(
    d: Handle,
    btClassic: string,
    ble: string,
    usbProduct: string,
    usbManufacturer: string,
  ): Uint8Array<ArrayBuffer> | null;
  logandstreamDockNameLimit(d: Handle, field: number): number;
  logandstreamDockNameProblem(d: Handle, field: number, text: string): string | null;
  logandstreamDockNamePreview(d: Handle, field: number, text: string): string | null;
  logandstreamDockStockName(d: Handle, field: number): string | null;

  /** A multi-slot dock's own protocol (ABI 18): a handle per base's command port, fed and drained
   * as a dock is. */
  smartdockNew(): Handle;
  smartdockFree(b: Handle): void;
  smartdockConnect(b: Handle, monotonicMs: number, wallMs: number): number;
  smartdockReceive(b: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  smartdockTick(b: Handle, monotonicMs: number, wallMs: number): number;
  smartdockLinkLost(b: Handle, reason: string, monotonicMs: number, wallMs: number): number;
  smartdockReadOccupancy(b: Handle, monotonicMs: number, wallMs: number): number;
  smartdockReadActiveSlot(b: Handle, monotonicMs: number, wallMs: number): number;
  smartdockSelectSlot(b: Handle, slot: number, access: number, monotonicMs: number, wallMs: number): number;
  smartdockDisconnectAllSlots(b: Handle, monotonicMs: number, wallMs: number): number;
  smartdockState(b: Handle): number;
  /** On the monotonic clock; negative if nothing is pending. */
  smartdockNextDeadline(b: Handle): number;
  /** A SHIMMER_DEVICE_ item of the base's version, 1 to 5; -1 before SDV$ is answered. */
  smartdockBase(b: Handle, item: number): number;
  smartdockSlotCount(b: Handle): number;
  smartdockNextWrite(b: Handle): Uint8Array<ArrayBuffer> | null;
  smartdockNextEvent(b: Handle): number;
  smartdockEventState(b: Handle): number;
  smartdockEventText(b: Handle): string | null;
  /** Empty for an event without values. */
  smartdockEventValues(b: Handle): Float64Array;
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
  logandstreamSdSessionNew(): Handle;
  logandstreamSdSessionFree(s: Handle): void;
  /** The names one per line: how many files chosen, or ERROR_REFUSED (`sdSessionRefusal`). */
  logandstreamSdSessionChooseFiles(s: Handle, names: string): number;
  logandstreamSdSessionFileName(s: Handle, i: number): string | null;
  logandstreamSdSessionRefusal(s: Handle): string | null;
  logandstreamSdSessionStartFile(s: Handle, name: string): number;
  logandstreamSdSessionReceive(s: Handle, data: Uint8Array): number;
  logandstreamSdSessionFinishFile(s: Handle): number;
  logandstreamSdSessionFinish(s: Handle): number;
  logandstreamSdSessionSamplingRate(s: Handle): number;
  logandstreamSdSessionRecords(s: Handle): number;
  logandstreamSdSessionDroppedRecords(s: Handle): number;
  logandstreamSdSessionChannelCount(s: Handle): number;
  logandstreamSdSessionChannelName(s: Handle, i: number): string | null;
  logandstreamSdSessionChannelUnits(s: Handle, i: number): string | null;
  logandstreamSdSessionChannelFormat(s: Handle, i: number): number;
  logandstreamSdSessionNextEvent(s: Handle): number;
  logandstreamSdSessionEventText(s: Handle): string | null;
  logandstreamSdSessionEventValues(s: Handle): Float64Array;
  logandstreamSdSessionEventPacket(s: Handle): Uint8Array<ArrayBuffer> | null;
  /** ABI 22: as an SD data file's, of the session's last file whose header was accepted. */
  logandstreamSdSessionButtonLogMode(s: Handle): number;
  logandstreamSdSessionAudioMode(s: Handle): number;

  /** A factory test report (ABI 19), read from its text; 0 for none. Its records' fields are read
   * as a Verisense payload's are: record 0 the report, then a record per test. */
  logandstreamFactoryTestReportParse(text: string): Handle;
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
  /** ABI 51: a query from READY, ending with one VERISENSE_QUERY_RESULT; `timeMs` what SET_TIME sets,
   * else ignored. ERROR_ARGUMENT for a code that is not a query. */
  verisenseSessionQuery(s: Handle, query: number, timeMs: number, monotonicMs: number): number;
  /** ABI 53: the operations for production and service, each as those of ABI 23. */
  verisenseSessionStopFactoryTestReport(s: Handle, monotonicMs: number): number;
  verisenseSessionWriteProductionConfig(s: Handle, data: Uint8Array, monotonicMs: number): number;
  verisenseSessionRunHardwareTest(
    s: Handle,
    test: number,
    hardwareMajor: number,
    hardwareMinor: number,
    hardwareInternal: number,
    monotonicMs: number,
  ): number;
  verisenseSessionEnterDfuMode(s: Handle, link: number, monotonicMs: number): number;
  verisenseSessionRunThroughputTest(s: Handle, durationMs: number, monotonicMs: number): number;
  verisenseSessionUploadHubFirmware(s: Handle, data: Uint8Array, link: number, monotonicMs: number): number;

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
  logandstreamEventFileParse(data: Uint8Array): Handle;
  logandstreamAudioWavHeaderParse(data: Uint8Array, fileLength: number): Handle;
  logandstreamAudioFingerprintFileParse(data: Uint8Array): Handle;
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
