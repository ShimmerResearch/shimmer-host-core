/** The values a LogAndStream device's protocol, dock protocol, SD data files and configuration give (a
 * Shimmer3's or a Shimmer3R's), as the C ABI numbers them. */

import { EventType, FactoryTestOutcome, FactoryTestVerdict, eventValue } from "../types.ts";

/** What a `DockProtocol` call asked, by the C ABI's fixed codes (SHIMMER_DOCK_REQUEST_). */
export const DockRequest = {
  READ_BATTERY: 0,
  READ_REAL_TIME_CLOCK: 1,
  SET_REAL_TIME_CLOCK: 2,
  READ_CONFIGURATION: 3,
  WRITE_CONFIGURATION: 4,
  READ_EXPANSION_BOARD_MEMORY: 5,
  WRITE_EXPANSION_BOARD_MEMORY: 6,
  READ_BLUETOOTH_MODULE_VERSION: 7,
  READ_CLOCK_SET_TIME: 8,
  WRITE_EXPANSION_BOARD_ID: 9,
  ENTER_BOOTLOADER: 10,
  /** C ABI 48: the docked calibration's flag, its image in RAM, and the flag cleared. */
  READ_CALIBRATION_FLAGS: 11,
  READ_CALIBRATION_DUMP: 12,
  CLEAR_CALIBRATION_FLAG: 13,
} as const;

export type DockRequest = (typeof DockRequest)[keyof typeof DockRequest];

/** How it ended, by the C ABI's fixed codes (SHIMMER_DOCK_). */
export const DockOutcome = {
  COMPLETE: 0,
  /** BAD_CMD: the device does not take that component and property. */
  BAD_COMMAND: 1,
  /** BAD_ARG: it takes that property with another length or argument. */
  BAD_ARGUMENT: 2,
  /** BAD_CRC: it received the request damaged; asking again may work. */
  BAD_CRC: 3,
  /** No reply within 500 ms. */
  UNANSWERED: 4,
  /** The reply's own CRC failed. */
  DAMAGED_REPLY: 5,
  /** The reply does not hold what its property holds. */
  MALFORMED_REPLY: 6,
  /** The link was lost, or the protocol failed, first. */
  UNFINISHED: 7,
  /** C ABI 48: the calibration image changed while it was read, each of 3 times. */
  CHANGED_DURING_READ: 8,
} as const;

export type DockOutcome = (typeof DockOutcome)[keyof typeof DockOutcome];

/** How a `DockProtocol` request ended: every call but `connect` and `startFactoryTest` ends with
 * exactly one, in the order the calls were made. */
export interface DockResult {
  readonly request: DockRequest;
  readonly outcome: DockOutcome;
  readonly complete: boolean;
  /** What was done, or why not; for a complete READ_BLUETOOTH_MODULE_VERSION, the module's own text
   * (empty if the firmware has none). */
  readonly message: string;
}

export const DockResult = {
  /** A DOCK_RESULT's result; null for any other event. */
  of: eventValue([EventType.DOCK_RESULT], (e) => dockResultFrom(e.values, e.message)),
};

/** From DOCK_RESULT's two values, in the C ABI's order. */
export function dockResultFrom(v: ArrayLike<number>, message: string): DockResult {
  const outcome = v[1] as DockOutcome;
  return { request: v[0] as DockRequest, outcome, complete: outcome === DockOutcome.COMPLETE, message };
}

/** The docked calibration (C ABI 48), as a CALIBRATION_DUMP gives it: while a unit is docked the
 * card is the host's, so a calibration written over Bluetooth stays in RAM, and undocking writes it
 * over the card's calibration file while the flag is set. */
export interface DockCalibrationDump {
  /** The flags: bit 0 (`CALIBRATION_RAM_NEWER`) is `ramNewer`. */
  readonly flags: number;
  /** How many times the image has changed since boot, 8 bits and wrapping. */
  readonly count: number;
  /** The image in RAM: its two length bytes and as many as they say, a calibration dump as the
   * card's file holds one; empty for the flags alone (`DockProtocol.readCalibrationFlags`). */
  readonly image: Uint8Array<ArrayBuffer>;
  /** The flag is set: undocking writes the image in RAM over the card's calibration file. */
  readonly ramNewer: boolean;
}

export const DockCalibrationDump = {
  /** A CALIBRATION_DUMP's flags, change count and image; null for any other event. */
  of: eventValue([EventType.CALIBRATION_DUMP], (e) => dockCalibrationDumpFrom(e.values, e.bytes)),
};

/** From CALIBRATION_DUMP's two values, in the C ABI's order, and its bytes. */
export function dockCalibrationDumpFrom(v: ArrayLike<number>, image: Uint8Array<ArrayBuffer>): DockCalibrationDump {
  const flags = v[0]!;
  return { flags, count: v[1]!, image, ramNewer: (flags & 1) !== 0 };
}

/** The device's four names, as the C ABI numbers them (SHIMMER_NAME_). */
export const NameField = {
  /** The Bluetooth Classic name's prefix. */
  BT_CLASSIC: 0,
  /** The BLE name's prefix. */
  BLE: 1,
  /** The USB product name's prefix. */
  USB_PRODUCT: 2,
  /** The USB manufacturer, as it is. */
  USB_MANUFACTURER: 3,
} as const;

export type NameField = (typeof NameField)[keyof typeof NameField];

/** The platform that wrote a name record, as its flags give it (C ABI 47): recorded by the firmware
 * that wrote the names, never enforced. `protocol.namesPlatform`. */
export const NamePlatform = {
  UNKNOWN: 0,
  SHIMMER3: 1,
  SHIMMER3R: 2,
  SHIMMER4_SDK: 3,
} as const;
export type NamePlatform = (typeof NamePlatform)[keyof typeof NamePlatform];

/** The four names, each a prefix the device completes with its MAC's last four hex digits but the
 * manufacturer. */
export interface Names {
  readonly btClassic: string;
  readonly ble: string;
  readonly usbProduct: string;
  readonly usbManufacturer: string;
}

/** The name record as last read: its names as far as they could be read, and whether the firmware
 * takes it (it uses its stock names otherwise). */
export interface NameRecord extends Names {
  readonly valid: boolean;
}

/** How a names read or write ended. */
export interface NamesResult {
  /** 0x69 for a read, 0x67 for a write. */
  readonly command: number;
  /** A read answered; a write read back as written. */
  readonly complete: boolean;
  /** Whether the record read (or read back) is valid; null if none was read. */
  readonly valid: boolean | null;
  readonly message: string;
}

export const NamesResult = {
  /** A NAMES_RESULT's result; null for any other event. */
  of: eventValue([EventType.NAMES_RESULT], (e) => namesResultFrom(e.values, e.message)),
};

/** The SD card's commands: an SD result's `command`. */
export const SdCommand = {
  FREE_SPACE: 0xc8,
  LIST_DIRECTORY: 0xcc,
  FILE_INFO: 0xc2,
  DELETE: 0xca,
  DOWNLOAD: 0xc4,
} as const;

export type SdCommand = (typeof SdCommand)[keyof typeof SdCommand];

/** A file or directory on the card: a listing's entry, or a file's details. */
export interface SdEntry {
  /** Its name in a listing; its path for a file's details. */
  readonly name: string;
  readonly directory: boolean;
  /** It cannot be opened by its name: the card cut it at 64 characters, or it is a name no file on
   * a host can have (`..`, a `/`, a `\` or a `:` in it, and the like), which only a device that is
   * not what it says sends. */
  readonly nameTruncated: boolean;
  readonly size: number;
  /** When it was last written, in milliseconds since the Unix epoch (the card's FAT date and time
   * read as UTC); 0 if it has none. */
  readonly modifiedMs: number;
}

/** How an SD card call ended. */
export interface SdResult {
  readonly command: SdCommand;
  /** The device did it: a one-shot answered OK, a download read to the end of its file. */
  readonly complete: boolean;
  /** The device's status: a one-shot reply's (0xF0 unavailable, 0xF1 busy, 0xF2 bad arguments, or
   * the card's FatFs result), or how a download's last window ended (0 delivered, 1 end of file, 2
   * aborted, 3 card lost, 4 filesystem error, 6 denied, 7 not found); null if the device gave none. */
  readonly status: number | null;
  /** The command's figures: the free and total KiB; a listing's start and 1 if more entries
   * follow; a download's end (where to resume), windows, re-reads and start. Empty otherwise. */
  readonly figures: readonly number[];
  /** A listing's entries, or the file a file's details describe. */
  readonly entries: readonly SdEntry[];
  readonly message: string;
}

export const SdResult = {
  /** An SD_RESULT's result, with its entries; null for any other event. */
  of: eventValue([EventType.SD_RESULT], (e) => sdResultFrom(e.values, e.entries.map((x) => sdEntryFrom(x.name, x.values)), e.message)),
};

/** An entry from its name and the C ABI's four values. */
export function sdEntryFrom(name: string, v: ArrayLike<number>): SdEntry {
  return { name, directory: v[0] !== 0, nameTruncated: v[1] !== 0, size: v[2]!, modifiedMs: v[3]! };
}

/** A result from SD_RESULT's values, its entries and its message. */
export function sdResultFrom(values: ArrayLike<number>, entries: SdEntry[], message: string): SdResult {
  const v = Array.from(values);
  return {
    command: v[1] as SdCommand,
    complete: v[0] !== 0,
    status: v[2]! < 0 ? null : v[2]!,
    figures: v.slice(3),
    entries,
    message,
  };
}

/** A channel's format: `Channel.format`. */
export const Format = {
  /** Calibrated: the Java driver's CAL. */
  CALIBRATED: 0,
  /** As the device sent it: the Java driver's UNCAL. */
  RAW: 1,
} as const;

export type Format = (typeof Format)[keyof typeof Format];

/** One column of every sample: a channel in one format, with its units. Names and units are the
 * Java driver's, and the columns come in its order: each channel calibrated, then raw. */
export interface Channel {
  readonly name: string;
  readonly format: Format;
  readonly units: string;
}

/** What the firmware's data-rate test measured, so far or in the end. */
export interface DataRate {
  /** Bytes received from the device's start ACK to the end of the test, whole packets or not. */
  readonly bytes: number;
  /** Over how long, on the monotonic clock. */
  readonly elapsedMs: number;
  /** Kibibytes per second (bytes / 1024 per second). */
  readonly kibPerS: number;
  /** Whole test packets among those bytes. */
  readonly packets: number;
  /** Packets missing between them, by their counters. */
  readonly missingPackets: number;
  /** Bytes not in a whole test packet: a lost byte makes the rest of its packet unusable. */
  readonly droppedBytes: number;
  /** In a result, whether the test measured for its whole duration and the device then stopped;
   * if not, the event's `message` says why. Always false in progress. */
  readonly complete: boolean;
}

export const DataRate = {
  /** A DATA_RATE_PROGRESS's or DATA_RATE_RESULT's figures; null for any other event. */
  of: eventValue([EventType.DATA_RATE_PROGRESS, EventType.DATA_RATE_RESULT], (e) => dataRateFrom(e.values)),
};

/** How a factory test ended, and the report the device printed. */
export interface FactoryTestResult {
  /** The report's TEST END line came. */
  readonly complete: boolean;
  readonly outcome: FactoryTestOutcome;
  readonly suite: number;
  readonly verdict: FactoryTestVerdict;
  /** The mask the Overall Result line prints, FAIL (0x...), raw: a bit per test, bit n-1 for test
   * n; 0 when it prints none. The firmware's own sum: its SD test can set a bit no test failed. */
  readonly failureMask: number;
  /** The report, from its TEST START line to the end of its TEST END line, or as far as it came. */
  readonly report: string;
}

export const FactoryTestResult = {
  /** A FACTORY_TEST_RESULT's result and report; null for any other event. */
  of: eventValue([EventType.FACTORY_TEST_RESULT], (e) => factoryTestFrom(e.values, e.message)),
};

/**
 * What the handshake read of the device: its hardware, firmware and expansion board. A host that
 * builds configuration bytes needs these to read the device's own (the Java driver's
 * configBytesParse depends on them).
 */
/** Where a calibration was read: calibration values' 32nd (`Calibration.source`). */
export const CalibrationSource = {
  /** Not read: the defaults. */
  NONE: 0,
  /** An SD data file's header. */
  SD_HEADER: 1,
  /** The configuration's calibration blocks. */
  CONFIGURATION: 3,
  /** The calibration dump. */
  DUMP: 4,
} as const;

export type CalibrationSource = (typeof CalibrationSource)[keyof typeof CalibrationSource];

/** An inertial sensor's calibration at one range, as `writeCalibration` takes it. */
export interface CalibrationValues {
  readonly offset: readonly [number, number, number];
  readonly sensitivity: readonly [number, number, number];
  /** Row by row. */
  readonly alignment: readonly [number, number, number, number, number, number, number, number, number];
}

/** One of the device's calibrations (`LogAndStreamProtocol.calibrations`). */
export interface Calibration {
  /** The calibration dump's sensor ID, and the range, as `writeCalibration` takes them. */
  readonly sensorId: number;
  readonly range: number;
  /** The sensor, as `Configuration.sensors` names it: "accel_ln", "gyro", ... */
  readonly sensor: string;
  /** The range, as the configuration's range setting labels it: "+/- 250dps". */
  readonly rangeLabel: string;
  /** The calibration in force: the device's own, each part where it gave it, else the default. */
  readonly inForce: CalibrationValues;
  readonly defaults: CalibrationValues;
  /** All of the device's own is in force. */
  readonly own: boolean;
  readonly source: CalibrationSource;
  /** When it was calibrated, in milliseconds since the Unix epoch; 0 if undated. */
  readonly calibratedAtMs: number;
}

/** Something to tell a person about the device's calibrations (C ABI 30):
 * `LogAndStreamProtocol.calibrationWarnings`, `SdDataFile.calibrationWarnings`. */
export interface CalibrationWarning {
  /** Stable, for a host to tell them apart: "stale_ln_accel_default", a Shimmer3 whose own low-noise
   * accel calibration is the pre-2025 default record. */
  readonly key: string;
  /** What to tell the person. */
  readonly message: string;
}

/** Where a stream's RealTime values come from (C ABI 32): `Timeline.source`. log-and-stream-common's
 * docs/SHIMMER3_TIMEKEEPING.md §7.1 places a stream on an absolute timeline this way. */
export const TimelineSource = {
  /** No clock read since the clock was last set, or a status saying it was never set: the first
   * packet's arrival on the host's clock, as the Java driver's System_Timestamp_Plot. */
  HOST: 1,
  /** A Shimmer3: the clock is the counter plus an offset the firmware never sends over Bluetooth,
   * taken from the clock read's midpoint against the arrival of the packet with the least delay
   * in the stream's first 500 ms, its samples held until then. */
  ESTIMATED: 2,
  /** A Shimmer3R: the packet timestamp is the low 24 bits of the clock the read returned. */
  EXACT: 3,
} as const;

export type TimelineSource = (typeof TimelineSource)[keyof typeof TimelineSource];

/** How a stream's RealTime values were placed (C ABI 32): `LogAndStreamProtocol.timeline`. */
export interface Timeline {
  readonly source: TimelineSource;
  /** The stream's first sample, in milliseconds since the Unix epoch on the device's clock. */
  readonly firstSampleMs: number;
  /** How far that may be off, in ms: 0 exact, half the clock read's round trip estimated, NaN the
   * host's. */
  readonly uncertaintyMs: number;
  /** The counter's wraps that a gap in the stream hid and the host's clock showed, added back. */
  readonly recoveredWraps: number;
  /** Exact only: how far the estimate was, in ms, from the nearest value another wrap would have
   * given (the anchor holds while it is above 0); NaN otherwise. */
  readonly wrapMarginMs: number;
  /** The device's clock minus the host's, in ms, from the clock read that anchored the stream: the
   * value read against the host's clock at the read's midpoint, give or take half its round trip.
   * Above 0 when the device is ahead; NaN the host's (C ABI 37). */
  readonly skewMs: number;
}

/** `timeline_values`' 6 values as a `Timeline`; null when the stream is not placed yet (source 0)
 * or there are no values. */
export function timelineFrom(v: ArrayLike<number>): Timeline | null {
  if (v.length < 6 || v[0] === 0) return null;
  return {
    source: v[0] as TimelineSource,
    firstSampleMs: v[1]!,
    uncertaintyMs: v[2]!,
    recoveredWraps: v[3]!,
    wrapMarginMs: v[4]!,
    skewMs: v[5]!,
  };
}

/** A calibration's 15 values, write_calibration's order, as `CalibrationValues`. */
export function calibrationValuesFrom(v: ArrayLike<number>, at = 0): CalibrationValues {
  const a = (from: number, n: number) => Array.from({ length: n }, (_, k) => v[at + from + k]!);
  return {
    offset: a(0, 3) as unknown as CalibrationValues["offset"],
    sensitivity: a(3, 3) as unknown as CalibrationValues["sensitivity"],
    alignment: a(6, 9) as unknown as CalibrationValues["alignment"],
  };
}

/** What a read by address read (C ABI 21): `LogAndStreamProtocol.memoryRead`. */
export interface MemoryRead {
  /** GET_INFOMEM (0x8E) for the configuration memory, GET_DAUGHTER_CARD_MEM (0x69) for the
   * expansion board's. */
  readonly command: number;
  /** The first byte's offset, as the call gave it. */
  readonly offset: number;
  readonly bytes: Uint8Array<ArrayBuffer>;
}

/** An ExG mode a configuration offers (C ABI 34): `Configuration.exgModes`. */
export interface ExgMode {
  /** What a picker shows: "ECG", "EMG", "Test signal"... */
  readonly label: string;
  /** The sensor key `Configuration.setSensorEnabled` takes for the same mode. */
  readonly sensor: string;
}

/** One enabled sensor's own rate against the sampling rate (C ABI 34): `Configuration.rateRows`. */
export interface RateRow {
  /** The sensor's key: "gyro", "accel_wr" or "mag". */
  readonly sensor: string;
  readonly hz: number;
  /** The sensor takes a sample at least as often as the stream's. */
  readonly covers: boolean;
}

/** A run of configuration bytes the firmware rewrites itself on a write (C ABI 34):
 * `LogAndStreamProtocol.configRewrittenRanges`. A read-back that differs from what was written
 * only there is no fault. */
export interface RewrittenRange {
  /** The first byte's offset in the configuration. */
  readonly start: number;
  readonly length: number;
  /** The bits of each byte that are the firmware's: 0xFF the whole byte. */
  readonly mask: number;
}

export interface DeviceIdentity {
  /** The Java driver's HW_ID: 3 Shimmer3, 10 Shimmer3R. */
  readonly hardwareVersion: number;
  /** The Java driver's FW_ID: 3 LogAndStream. */
  readonly firmwareIdentifier: number;
  readonly firmwareMajor: number;
  readonly firmwareMinor: number;
  readonly firmwareInternal: number;
  /** The board's SR number, e.g. 48 for SR48-8-1. */
  readonly expansionBoardId: number;
  readonly expansionBoardRevision: number;
  readonly expansionBoardSpecial: number;
}

/** The device's status bytes, as the Java driver's parseStatusByte reads them. */
export interface DeviceStatus {
  readonly docked: boolean;
  readonly sensing: boolean;
  readonly rtcSet: boolean;
  readonly sdLogging: boolean;
  readonly streaming: boolean;
  readonly sdPresent: boolean;
  readonly sdError: boolean;
  readonly redLedOn: boolean;
  /** null when the firmware does not say: only a Shimmer3R from LogAndStream v1.00.024 does. */
  readonly usbPluggedIn: boolean | null;
  /** The device is recording audio (C ABI 22); null when the firmware does not send the status
   * byte that holds it, as `usbPluggedIn`. Firmware that does not record audio sends false, so
   * false is the device's word only where `LogAndStreamProtocol.audio` is true. */
  readonly audioRecording: boolean | null;
  /** The audio recorder faulted this session (C ABI 22): it stays set after logging stops, until
   * the next session starts. null and false as `audioRecording`. */
  readonly audioFault: boolean | null;
}

export const DeviceStatus = {
  /** A STATUS event's status; null for any other event. */
  of: eventValue([EventType.STATUS], (e) => deviceStatusFrom(e.values)),
};

/** How an event channel probe, opt-in or opt-out ended (C ABI 22): EVENT_STREAM_RESULT's
 * `eventStream`. */
export interface EventStreamResult {
  /** The device acknowledged it. */
  readonly complete: boolean;
  /** What was asked: true for an opt-in, false for an opt-out or the probe. */
  readonly enabled: boolean;
  /** What happened. */
  readonly message: string;
}

export const EventStreamResult = {
  /** An EVENT_STREAM_RESULT's result; null for any other event. */
  of: eventValue([EventType.EVENT_STREAM_RESULT], (e) => eventStreamResultFrom(e.values, e.message)),
};

/** One record of the event channel (C ABI 22): EVENT_RECORD's `record`. A record can come after
 * packets sampled later than its edge: order by its `ticks`. */
export interface EventRecord {
  /** 1 an edge, 2 the inputs' state, 3 a heartbeat, 4 edges lost. */
  readonly kind: number;
  /** Bit 0 a time latched by hardware, bit 1 an edge put back by the debounce, bit 2 read late,
   * bit 7 the last record of a file. */
  readonly flags: number;
  /** The link's own sequence number, from 0 at the opt-in: a gap is records the link lost. */
  readonly seq: number;
  /** When, on the device's clock, 32768 ticks a second. */
  readonly ticks: number;
  /** 0 the button, 1 the TTL input, 255 none. */
  readonly channel: number;
  /** Every input's state after it: bit 0 the button held, bit 1 the TTL input high. */
  readonly state: number;
  /** The edges dropped since the opt-in. */
  readonly dropped: number;
  /** What it is: "Button pressed", "TTL low", "Initial state". */
  readonly message: string;
}

export const EventRecord = {
  /** An EVENT_RECORD's record; null for any other event. */
  of: eventValue([EventType.EVENT_RECORD], (e) => eventRecordFrom(e.values, e.message)),
};

/** The event channel's status (C ABI 22): EVENT_CHANNEL_STATUS's `eventChannelStatus`. */
export interface EventChannelStatus {
  /** The inputs the configuration enables: bit 0 the button, bit 1 the TTL input. */
  readonly inputsEnabled: number;
  /** Records are sent to this link. */
  readonly streaming: boolean;
  /** An event file is open. */
  readonly fileOpen: boolean;
  /** The event file was stopped by an error. */
  readonly fileError: boolean;
  /** The TTL input is armed. */
  readonly ttlArmed: boolean;
  /** The TTL input was switched off after a flood. */
  readonly ttlThrottled: boolean;
  /** Each input's state now: bit 0 the button held, bit 1 the TTL input high. */
  readonly state: number;
  /** The link's next sequence number. */
  readonly nextSeq: number;
  /** The edges dropped this session. */
  readonly sessionDropped: number;
  /** The records the link lost. */
  readonly linkLost: number;
  /** A summary. */
  readonly message: string;
}

export const EventChannelStatus = {
  /** An EVENT_CHANNEL_STATUS's status; null for any other event. */
  of: eventValue([EventType.EVENT_CHANNEL_STATUS], (e) => eventChannelStatusFrom(e.values, e.message)),
};

/** Whether the firmware records audio (C ABI 22): AUDIO_SUPPORT's `audioSupport`. */
export interface AudioSupport {
  /** true if it does, false if not; null if the probe could not finish (the link lost, the protocol
   * failed). */
  readonly supported: boolean | null;
  /** What happened. */
  readonly message: string;
}

export const AudioSupport = {
  /** An AUDIO_SUPPORT's answer; null for any other event. */
  of: eventValue([EventType.AUDIO_SUPPORT], (e) => audioSupportFrom(e.values, e.message)),
};

/** The audio recorder's status (C ABI 22): AUDIO_STATUS's `audioStatus`. */
export interface AudioStatus {
  /** The payload's version (1). */
  readonly version: number;
  /** The mode configured: 0 off, 1 the fingerprint, 2 the fingerprint and raw audio, 3 raw audio. */
  readonly mode: number;
  /** 0 off, 1 starting, 2 recording, 3 stopped, 4 stopped by a fault. */
  readonly state: number;
  /** The session's first fault: 0 none, 1 a file could not be made, 2 the microphone would not
   * start, 3 a write failed, 4 the card fell behind and silence was written, 5 the fingerprint
   * fell behind and skipped chunks. */
  readonly fault: number;
  /** The seconds recorded. */
  readonly seconds: number;
  /** The samples written as silence. */
  readonly silenceSamples: number;
  readonly escapeDrains: number;
  readonly writeErrors: number;
  readonly adfErrors: number;
  /** Those of the ADF errors that were saturation. */
  readonly adfSaturation: number;
  readonly fingerprintChunks: number;
  /** Those of the fingerprint chunks that were skipped. */
  readonly fingerprintChunksSkipped: number;
  /** A summary. */
  readonly message: string;
}

export const AudioStatus = {
  /** An AUDIO_STATUS's status; null for any other event. */
  of: eventValue([EventType.AUDIO_STATUS], (e) => audioStatusFrom(e.values, e.message)),
};

/** A kind of file the firmware writes beside a data file (C ABI 22): one of
 * `sdCompanionKinds`. */
export interface SdCompanionKind {
  /** The root of its tree on the card, with the data file's path under it: "events", "audio". */
  readonly name: string;
  /** What its files add to the data file's name, with the dot, one file each (".WAV", ".AFP");
   * none where its file has the data file's own name. */
  readonly extensions: readonly string[];
}

/** Configuration byte 232's button mode (bits 0-2), as the firmware acts on it
 * (SHIMMER_BUTTON_MODE_): what a press does to logging, and whether every press and release is
 * recorded. `joinButtonMode` makes one from its two parts (C ABI 23). */
export const ButtonMode = {
  /** As before: Start Logging On Button Press (byte 217 bit 5) decides. */
  LEGACY: 0,
  DISABLED: 1,
  /** A press starts and stops logging. */
  SINGLE_PRESS: 2,
  /** A double press starts and stops logging. */
  DOUBLE_PRESS: 3,
  /** A double press, and every press recorded. */
  DOUBLE_RECORDED: 4,
  /** Every press recorded, logging untouched. */
  RECORDED: 5,
} as const;

export type ButtonMode = (typeof ButtonMode)[keyof typeof ButtonMode];

/** What a press does to logging, the button mode's second part (SHIMMER_BUTTON_LOGGING_, C ABI 23). */
export const ButtonLogging = {
  /** Start Logging On Button Press decides (mode 0). */
  AS_BEFORE: 0,
  /** Nothing (modes 1 and 5). */
  NONE: 1,
  /** A press starts and stops logging (mode 2). */
  SINGLE_PRESS: 2,
  /** A double press does (modes 3 and 4). */
  DOUBLE_PRESS: 3,
} as const;

export type ButtonLogging = (typeof ButtonLogging)[keyof typeof ButtonLogging];

/** A value of the button mode in its two parts, as a host shows them apart (C ABI 23):
 * `splitButtonMode`. */
export interface ButtonModeParts {
  /** Every press and release is recorded. */
  readonly recordsPresses: boolean;
  /** What a press does to logging. */
  readonly logging: ButtonLogging;
}

/** What a configuration's device's board supports of the event channel's inputs (C ABI 45):
 * `Configuration.boardSupport`. A Shimmer3R with an SR48-6-0 board has neither; every other board
 * has both. */
export interface BoardSupport {
  /** The board passes the button's presses to the firmware, which can record them. */
  readonly recordsPresses: boolean;
  /** The board has the TTL input. */
  readonly ttlInput: boolean;
}

/** What configuration byte 232 does on a device as the bytes stand, as the firmware works it out
 * with byte 217 and the board (C ABI 45): `Configuration.buttonLogModeBehaviour`. */
export interface ButtonLogModeBehaviour {
  /** A press starts and stops logging. */
  readonly pressTogglesLogging: boolean;
  /** It takes a double press. */
  readonly doublePress: boolean;
  /** Every press is recorded in the event file. */
  readonly recordsPresses: boolean;
  /** Undocking starts logging. */
  readonly undockStartsLogging: boolean;
  /** Nothing can start SD logging. */
  readonly loggingDisabled: boolean;
  /** The button does nothing, its LED included. */
  readonly buttonDisabled: boolean;
}

/** One choice of what a press does, as a setting offers it (C ABI 23):
 * `buttonLoggingOptions`. */
export interface ButtonLoggingOption {
  readonly value: ButtonLogging;
  readonly label: string;
}

/** A board a host offers when it programs a sensor's SR number (C ABI 24):
 * `srBoards`. */
export interface SrBoard {
  /** The SR number, e.g. 47. */
  readonly id: number;
  /** "ECG/EMG/Resp" (the Java driver's ShimmerVerDetails.mMapOfShimmerHardware). */
  readonly name: string;
  /** "ECG/EMG/Resp (SR47)", as Consensys lists the boards. */
  readonly label: string;
}

/** From DATA_RATE_PROGRESS's or DATA_RATE_RESULT's seven values, in the C ABI's order. */
export function dataRateFrom(v: ArrayLike<number>): DataRate {
  return {
    bytes: v[0]!,
    elapsedMs: v[1]!,
    kibPerS: v[2]!,
    packets: v[3]!,
    missingPackets: v[4]!,
    droppedBytes: v[5]!,
    complete: v[6] !== 0,
  };
}

/** From FACTORY_TEST_RESULT's five values, in the C ABI's order, and its report. */
export function factoryTestFrom(v: ArrayLike<number>, report: string): FactoryTestResult {
  return {
    complete: v[0] !== 0,
    outcome: v[1]! as FactoryTestOutcome,
    suite: v[2]!,
    verdict: v[3]! as FactoryTestVerdict,
    failureMask: v[4]!,
    report,
  };
}

/** From STATUS's eleven values, in the C ABI's order. */
export function deviceStatusFrom(v: ArrayLike<number>): DeviceStatus {
  return {
    docked: v[0] !== 0,
    sensing: v[1] !== 0,
    rtcSet: v[2] !== 0,
    sdLogging: v[3] !== 0,
    streaming: v[4] !== 0,
    sdPresent: v[5] !== 0,
    sdError: v[6] !== 0,
    redLedOn: v[7] !== 0,
    usbPluggedIn: v[8]! < 0 ? null : v[8] !== 0,
    audioRecording: v[9]! < 0 ? null : v[9] !== 0,
    audioFault: v[10]! < 0 ? null : v[10] !== 0,
  };
}

/** From EVENT_STREAM_RESULT's two values, in the C ABI's order, and its text. */
export function eventStreamResultFrom(v: ArrayLike<number>, message: string): EventStreamResult {
  return { complete: v[0] !== 0, enabled: v[1] !== 0, message };
}

/** From EVENT_RECORD's seven values, in the C ABI's order, and its text. */
export function eventRecordFrom(v: ArrayLike<number>, message: string): EventRecord {
  return { kind: v[0]!, flags: v[1]!, seq: v[2]!, ticks: v[3]!, channel: v[4]!, state: v[5]!, dropped: v[6]!, message };
}

/** From EVENT_CHANNEL_STATUS's ten values, in the C ABI's order, and its text. */
export function eventChannelStatusFrom(v: ArrayLike<number>, message: string): EventChannelStatus {
  return {
    inputsEnabled: v[0]!,
    streaming: v[1] !== 0,
    fileOpen: v[2] !== 0,
    fileError: v[3] !== 0,
    ttlArmed: v[4] !== 0,
    ttlThrottled: v[5] !== 0,
    state: v[6]!,
    nextSeq: v[7]!,
    sessionDropped: v[8]!,
    linkLost: v[9]!,
    message,
  };
}

/** From AUDIO_SUPPORT's one value and its text. */
export function audioSupportFrom(v: ArrayLike<number>, message: string): AudioSupport {
  return { supported: v[0]! < 0 ? null : v[0] !== 0, message };
}

/** From AUDIO_STATUS's twelve values, in the C ABI's order, and its text. */
export function audioStatusFrom(v: ArrayLike<number>, message: string): AudioStatus {
  return {
    version: v[0]!,
    mode: v[1]!,
    state: v[2]!,
    fault: v[3]!,
    seconds: v[4]!,
    silenceSamples: v[5]!,
    escapeDrains: v[6]!,
    writeErrors: v[7]!,
    adfErrors: v[8]!,
    adfSaturation: v[9]!,
    fingerprintChunks: v[10]!,
    fingerprintChunksSkipped: v[11]!,
    message,
  };
}

/** From NAMES_RESULT's three values, in the C ABI's order, and its text. */
export function namesResultFrom(v: ArrayLike<number>, message: string): NamesResult {
  return { command: v[1]!, complete: v[0] !== 0, valid: v[2]! < 0 ? null : v[2] === 1, message };
}
