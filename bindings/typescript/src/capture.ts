/**
 * What Shimmer Capture computes and writes, apart from how it shows it (bindings/CAPTURE.md): a
 * stream's figures, the recording's file name, columns and rows, the data-rate test's steady rate,
 * the factory test's verdict, the clock-drift fit, the SD download's import stamp and check and
 * the files written beside a data file that go with it, the event markers and audio view's state
 * (its list, its markers on the plot, its CSV and the files it opens), and what Write does before a
 * configuration goes out. The package's `/capture`, with no platform in it, so that the web's
 * Capture page and React Native's compute and write the same.
 */

import type { DockSession } from "./logandstream/dockSession.ts";
import type { HostCore } from "./library.ts";
import type { LogAndStreamProtocol } from "./logandstream/protocol.ts";
import type { ConfigurationResult, ShimmerSession } from "./logandstream/session.ts";
import { SdDataFile } from "./logandstream/sdDataFile.ts";
import { sdCompanionKinds } from "./logandstream/sdCompanions.ts";
import {
  EventType,
  FactoryTestOutcome,
  FactoryTestVerdict,
  State,
  type Battery,
  type Event,
  type FieldRecord,
  type Setting,
} from "./types.ts";
import { Configuration, audioModeRecordsSpeech } from "./logandstream/configuration.ts";
import {
  AudioSupport,
  EventRecord,
  EventStreamResult,
  Format,
  NamePlatform,
  TimelineSource,
  type Calibration,
  type CalibrationWarning,
  type Channel,
  type DataRate,
  type DeviceIdentity,
  type DeviceStatus,
  type FactoryTestResult,
  type RewrittenRange,
  type SdEntry,
  type SdResult,
  type Timeline,
} from "./logandstream/types.ts";
import { FileRecords } from "./fileRecords.ts";
import { If820Unsupported } from "./if820/update.ts";

// --- Formatting ---------------------------------------------------------------------------------

export function fmtBytes(n: number | null | undefined): string {
  if (n == null || !Number.isFinite(n)) return "–";
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`;
  return `${(n / 1024 / 1024 / 1024).toFixed(2)} GB`;
}

export function fmtHz(hz: number | null | undefined): string {
  if (hz == null || !Number.isFinite(hz)) return "–";
  if (hz >= 10000) return `${(hz / 1000).toFixed(hz % 1000 === 0 ? 0 : 2)} kHz`;
  if (Number.isInteger(hz)) return `${hz} Hz`;
  return `${hz.toFixed(hz < 10 ? 2 : 1)} Hz`;
}

/** Elapsed time from milliseconds: `12.3 s`, `4:07`, `1:02:33`. */
export function fmtDuration(ms: number | null | undefined): string {
  if (ms == null || !Number.isFinite(ms)) return "–";
  const total = Math.max(0, Math.floor(ms / 1000));
  if (ms < 60000) return `${(ms / 1000).toFixed(1)} s`;
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const p2 = (n: number): string => String(n).padStart(2, "0");
  return h ? `${h}:${p2(m)}:${p2(s)}` : `${m}:${p2(s)}`;
}

const p2 = (n: number): string => String(n).padStart(2, "0");

/** This host's local time as Consensys names an import's folder: 2026-11-03_14.25.01. */
export function importStamp(ms = Date.now()): string {
  const d = new Date(ms);
  return `${d.getFullYear()}-${p2(d.getMonth() + 1)}-${p2(d.getDate())}_${p2(d.getHours())}.${p2(d.getMinutes())}.${p2(d.getSeconds())}`;
}

/** A time in this host's local time, to the minute: 2026-10-02 16:00. */
export function localMinute(ms: number): string {
  const d = new Date(ms);
  return `${d.getFullYear()}-${p2(d.getMonth() + 1)}-${p2(d.getDate())} ${p2(d.getHours())}:${p2(d.getMinutes())}`;
}

// --- A stream's figures ---------------------------------------------------------------------------

/** A gap in the device's timestamps: when, after which sample, and how many samples it lacks. */
export interface StreamGap {
  readonly atMs: number;
  readonly afterSample: number;
  readonly missing: number;
}

/** One figure as Capture shows it: its label, its value as text, and whether it warns. */
export interface Figure {
  readonly label: string;
  readonly value: string;
  readonly warn: boolean;
}

/** How `StreamFigures` measures its window. */
export interface StreamFiguresOptions {
  /** The bytes of one data packet on the link, for the throughput; none, or 0, for no throughput. */
  readonly packetBytes?: number;
  /** The window the device-clock rate and the throughput are measured over, in ms. 2000 if not given. */
  readonly windowMs?: number;
}

/**
 * A stream's counters, from its samples: how many, at what rate over the last second, the share the
 * library says arrived (Packet_Reception_Rate_Trial), and the samples missing by the device's own
 * timestamps (a step longer than one and a half periods lacks round(step / period) - 1). Times are
 * this host's monotonic milliseconds.
 */
export class StreamFigures {
  /** Where the plot's x comes from: the host's plot time if the library gives it, else the device's
   * clock; -1 for neither. */
  readonly xAt: number;
  readonly xIsUnix: boolean;
  samples = 0;
  missing = 0;
  discarded = 0;
  received = NaN;
  readonly gaps: StreamGap[] = [];
  readonly startedMs: number;

  private readonly receivedAt: number;
  private readonly deviceAt: number;
  private readonly periodMs: number;
  private lastDeviceMs = NaN;
  private rate: { at: number; samples: number; hz: number };
  private readonly windowMs: number;
  private readonly packetBytes: number;
  /** The window: each sample's arrival time and its time on the device's clock, oldest first from
   * `head`, with at least the last two kept to tell a stall by. */
  private arrivals: { t: number; dev: number }[] = [];
  private head = 0;

  constructor(channels: readonly Channel[], rateHz: number, nowMs: number, options: StreamFiguresOptions = {}) {
    const find = (name: string): number => channels.findIndex((c) => c.name === name && c.format === Format.CALIBRATED);
    const unixAt = find("System_Timestamp_Plot");
    this.deviceAt = find("Timestamp");
    this.xAt = unixAt >= 0 ? unixAt : this.deviceAt;
    this.xIsUnix = unixAt >= 0;
    this.receivedAt = find("Packet_Reception_Rate_Trial");
    this.periodMs = 1000 / rateHz;
    this.startedMs = nowMs;
    this.rate = { at: nowMs, samples: 0, hz: NaN };
    this.windowMs = options.windowMs ?? 2000;
    this.packetBytes = options.packetBytes ?? 0;
  }

  /** Each sample, one value per channel, as it arrives. */
  sample(values: ArrayLike<number>, nowMs: number): void {
    this.samples++;
    if (this.receivedAt >= 0) this.received = values[this.receivedAt]!;
    if (this.deviceAt >= 0) {
      const t = values[this.deviceAt]!;
      const step = t - this.lastDeviceMs;
      if (step > this.periodMs * 1.5) {
        const missing = Math.round(step / this.periodMs) - 1;
        this.missing += missing;
        // Kept to the first 100: enough to see the pattern, bounded on a bad link.
        if (this.gaps.length < 100) this.gaps.push({ atMs: nowMs, afterSample: this.samples - 1, missing });
      }
      this.lastDeviceMs = t;
    }
    this.arrivals.push({ t: nowMs, dev: this.deviceAt >= 0 ? values[this.deviceAt]! : NaN });
    this.prune(nowMs);
  }

  /** Drops the arrivals that fell out of the window, keeping the last two. */
  private prune(nowMs: number): void {
    const cutoff = nowMs - this.windowMs;
    const a = this.arrivals;
    while (a.length - this.head > 2 && a[this.head]!.t < cutoff) this.head++;
    if (this.head > 1024 && this.head * 2 > a.length) {
      this.arrivals = a.slice(this.head);
      this.head = 0;
    }
  }

  /** No packet for longer than the window, or than three of the window's intervals. */
  private stalled(nowMs: number): boolean {
    const n = this.arrivals.length - this.head;
    if (n === 0) return true;
    const first = this.arrivals[this.head]!.t;
    const newest = this.arrivals[this.arrivals.length - 1]!.t;
    const interval = n >= 2 ? (newest - first) / (n - 1) : this.windowMs;
    return nowMs - newest > Math.max(this.windowMs, 3 * interval);
  }

  /** The sampling rate over the window, in Hz, measured on the device's clock: the samples over the
   * span of their own timestamps, so a link that delivers packets in bursts neither raises nor
   * lowers it, as `rateHz`'s count of arrivals does. 0 once the stream has stalled, or with no
   * device timestamps. */
  deviceRateHz(nowMs: number): number {
    this.prune(nowMs);
    if (this.stalled(nowMs)) return 0;
    let first = Infinity;
    let last = -Infinity;
    for (let i = this.head; i < this.arrivals.length; i++) {
      const dev = this.arrivals[i]!.dev;
      if (!Number.isFinite(dev)) continue;
      if (dev < first) first = dev;
      if (dev > last) last = dev;
    }
    const n = this.arrivals.length - this.head;
    const span = last - first;
    return span > 0 && n > 1 ? ((n - 1) / span) * 1000 : 0;
  }

  /** The bytes per second over the window: the packets that arrived after its first arrival, over
   * the span from that arrival to the last. A link that delivers packets in bursts opens the window
   * with a whole burst at its first arrival time, and none of that burst counts: it arrived before
   * the span began. 0 once the stream has stalled, or with no packet size given. */
  throughputBps(nowMs: number): number {
    this.prune(nowMs);
    const a = this.arrivals;
    const n = a.length - this.head;
    if (n < 2 || this.packetBytes <= 0 || this.stalled(nowMs)) return 0;
    const first = a[this.head]!.t;
    const span = a[a.length - 1]!.t - first;
    if (span <= 0) return 0;
    let atFirst = 1;
    while (atFirst < n && a[this.head + atFirst]!.t === first) atFirst++;
    return ((n - atFirst) * this.packetBytes * 1000) / span;
  }

  /** The samples received over the last second, in Hz, measured afresh once a second has passed. */
  rateHz(nowMs: number): number {
    if (nowMs - this.rate.at >= 1000) {
      this.rate.hz = ((this.samples - this.rate.samples) * 1000) / (nowMs - this.rate.at);
      this.rate.at = nowMs;
      this.rate.samples = this.samples;
    }
    return this.rate.hz;
  }

  /** The figures, as the page shows them; `expectedHz` is the device's sampling rate. */
  figures(nowMs: number, expectedHz: number): Figure[] {
    const hz = this.rateHz(nowMs);
    const low = Number.isFinite(hz) && hz < expectedHz * 0.9;
    return [
      { label: "Samples", value: String(this.samples), warn: false },
      { label: "Rate", value: fmtHz(Number.isFinite(hz) ? Math.round(hz * 10) / 10 : NaN), warn: low },
      { label: "Expected", value: fmtHz(expectedHz), warn: false },
      {
        label: "Received",
        value: Number.isFinite(this.received) ? `${this.received.toFixed(1)} %` : "–",
        warn: this.received < 99,
      },
      { label: "Streaming for", value: fmtDuration(nowMs - this.startedMs), warn: false },
      { label: "Discarded", value: String(this.discarded), warn: this.discarded > 0 },
    ];
  }
}

// --- The recording -------------------------------------------------------------------------------

// The recording, as shimmer-capture-web writes it (bindings/CAPTURE.md): a row of names
// (HostTime_ms, TIMESTAMP, each channel _CAL or _RAW), a row of units, then a row per sample; RFC
// 4180 cells, CRLF.

/** A cell as RFC 4180 has it: runs of white space made one space, quoted if it holds a comma or a quote. */
export function csvCell(value: unknown): string {
  const text = String(value ?? "")
    .replace(/\s+/g, " ")
    .trim();
  return /[",]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text;
}

export const csvLine = (cells: readonly unknown[]): string => cells.map(csvCell).join(",") + "\r\n";

/** `Shimmer3R_2F31_20261103_142501.csv`: the platform, the MAC's last four digits, local time. */
export function recordingName(identity: string | null | undefined, macAddress: string | null | undefined, startedMs: number): string {
  const platform = identity?.startsWith("Shimmer3R") ? "Shimmer3R" : "Shimmer3";
  const mac = (macAddress ?? "").replace(/[^0-9A-Fa-f]/g, "");
  const d = new Date(startedMs);
  const stamp = `${d.getFullYear()}${p2(d.getMonth() + 1)}${p2(d.getDate())}_${p2(d.getHours())}${p2(d.getMinutes())}${p2(d.getSeconds())}`;
  return `${platform}_${mac ? mac.slice(-4).toUpperCase() : "0000"}_${stamp}.csv`;
}

/** The recording's columns: the raw device timestamp leads as TIMESTAMP, then every other channel
 * once per format. */
export interface RecordingColumns {
  readonly ticks: number;
  /** A column's `i` is its channel's place in a sample's values; -1 is `Timestamp_Unix_CAL`, which
   * `recordingRow` is given instead. */
  readonly columns: readonly { readonly i: number; readonly header: string; readonly units: string }[];
  /** Where the calibrated `Timestamp` is in a sample (its unwrapped milliseconds); -1 if none. */
  readonly timestampCal?: number;
}

export function recordingColumns(channels: readonly Channel[]): RecordingColumns {
  const ticks = channels.findIndex((c) => c.name === "Timestamp" && c.format !== Format.CALIBRATED);
  const seen = new Set<string>();
  const columns: { i: number; header: string; units: string }[] = [];
  channels.forEach((c, i) => {
    const header = `${c.name}_${c.format === Format.CALIBRATED ? "CAL" : "RAW"}`;
    if (i === ticks || seen.has(header)) return;
    seen.add(header);
    columns.push({ i, header, units: c.units });
  });
  return { ticks, columns };
}

/** The recording's two header lines: the names, then the units. */
export function recordingHeader(r: RecordingColumns): string {
  return csvLine(["HostTime_ms", "TIMESTAMP", ...r.columns.map((c) => c.header)]) + csvLine(["ms", "ticks", ...r.columns.map((c) => c.units)]);
}

/** One sample's line, at this host's wall-clock time; `unixMs` fills the `Timestamp_Unix_CAL` column
 * where the layout has one. */
export function recordingRow(r: RecordingColumns, values: ArrayLike<number>, hostMs: number, unixMs?: number): string {
  return csvLine([hostMs, r.ticks >= 0 ? values[r.ticks] : "", ...r.columns.map((c) => (c.i < 0 ? unixMs ?? "" : values[c.i]))]);
}

// --- The recording, in shimmer-capture-web's layout (DEV-1542, row 18) ----------------------------

/** The recording's CSV layout: the library's channels as they come, or as shimmer-capture-web writes them. */
export type CsvLayout = "library" | "capture-web";

export const DEFAULT_CSV_LAYOUT: CsvLayout = "capture-web";

export const parseCsvLayout = (value: unknown): CsvLayout => (value === "library" ? "library" : DEFAULT_CSV_LAYOUT);

/** The platform a session's identity names, as the file name and the channel names need it. */
export const platformOf = (identity: string | null | undefined): "Shimmer3" | "Shimmer3R" =>
  identity?.startsWith("Shimmer3R") ? "Shimmer3R" : "Shimmer3";

/** What shimmer-capture-web calls a channel, and where the sensor's channel list puts it: its channel
 * ID. `cal` is how its calibrated column is ordered (see `recordingLayoutCaptureWeb`). */
interface SdkChannel {
  readonly name: string;
  /** Where it sorts when the packet's order is not given: its channel ID, but for one exception. */
  readonly id: number;
  /** Its channel ID in the inquiry, where `id` is not. */
  readonly wire?: number;
  readonly cal: "scalar" | "gsr" | "pressure" | "inertial" | "none";
  /** The calibrated order of a GSR's three, a pressure's two, or an inertial group's index. */
  readonly rank?: number;
  /** The channel has no raw column in shimmer-capture-web. */
  readonly noRaw?: boolean;
  /** Its raw column's name, where it is not `name`'s. */
  readonly rawName?: string;
}

const axes = (lib: string, sdk: string, id: number, group: number): [string, SdkChannel][] =>
  ["X", "Y", "Z"].map((a, k) => [`${lib}_${a}`, { name: `${sdk}_${a}`, id: id + k, cal: "inertial", rank: group }]);

// The inertial groups, in the order its calibration adds them: low-noise accel, wide-range accel, gyro,
// magnetometer, then a Shimmer3R's high-g accel and second magnetometer.
const INERTIAL_NAMES: [string, SdkChannel][] = [
  ...axes("Accel_LN", "LN_ACCEL", 0x00, 0),
  ...axes("Accel_WR", "WR_ACCEL", 0x04, 1),
  // The live page lists a Shimmer3's raw gyro right after the low-noise accel, ahead of the wide-range accel
  // and the magnetometer (recorded from a Shimmer3 GSR+ over Classic): the packet's order, which a
  // Shimmer3's firmware gives as its MCU's ADCs, then the gyro, then the wide-range accel and the
  // magnetometer. Without the packet's order, its sort position stands in for it.
  ...axes("Gyro", "GYRO", 0x0a, 2).map(([n, c], k): [string, SdkChannel] => [n, { ...c, id: 3.1 + k * 0.01, wire: 0x0a + k }]),
  ...axes("Mag", "MAG", 0x07, 3),
  ...axes("Accel_HighG", "HG_ACCEL", 0x14, 4),
  ...axes("Mag_Alt", "ALT_MAG", 0x17, 5),
  // A Shimmer3's MPU9x50 accel and mag on the same IDs: raw only, as the Java driver decodes them.
  ...axes("Accel_MPU", "HG_ACCEL", 0x14, 4),
  ...axes("Mag_MPU", "ALT_MAG", 0x17, 5),
];

const scalar = (name: string, id: number): SdkChannel => ({ name, id, cal: "scalar" });

const COMMON_NAMES: [string, SdkChannel][] = [
  ...INERTIAL_NAMES,
  ["Battery", scalar("BATTERY", 0x03)],
  ["Bridge_Amp_High", scalar("BRIDGE_AMP_HIGH", 0x27)],
  ["Bridge_Amp_Low", scalar("BRIDGE_AMP_LOW", 0x28)],
  ["PPG", scalar("PPG", 0x12)],
  ["Sound_Level", scalar("SOUND_LEVEL", 0x38)],
  ["GSR_Skin_Conductance", { name: "GSR", id: 0x1c, cal: "gsr", rank: 0, noRaw: true }],
  // The raw resistance is the counts on the wire (no units), which shimmer-capture-web writes as
  // GSR_RAW; the raw conductance is in microsiemens, as the Java driver adds it.
  ["GSR_Skin_Resistance", { name: "GSR_RESISTANCE", id: 0x1c, cal: "gsr", rank: 1, rawName: "GSR" }],
  ["GSR_Range", { name: "GSR_RANGE", id: 0x1c, cal: "gsr", rank: 2, noRaw: true }],
];

// The ADC block's IDs mean different lines on the two platforms; the library names them for the
// line, shimmer-capture-web for the ID. ID 0x12 is its PPG on both.
const ADC_SHIMMER3: [string, string, number][] = [
  ["Ext_Exp_A7", "EXT_EXP_ADC_A7", 0x0d],
  ["Ext_Exp_A6", "EXT_EXP_ADC_A6", 0x0e],
  ["Ext_Exp_A15", "EXT_EXP_ADC_A15", 0x0f],
  ["Int_Exp_A1", "INT_EXP_ADC_A1", 0x10],
  ["Int_Exp_A12", "INT_EXP_ADC_A12", 0x11],
  ["Int_Exp_A13", "PPG", 0x12],
  ["Int_Exp_A14", "INT_EXP_ADC_A14", 0x13],
];
const ADC_SHIMMER3R: [string, string, number][] = [
  ["Ext_Exp_A0", "EXT_ADC_0", 0x0d],
  ["Ext_Exp_A1", "EXT_ADC_1", 0x0e],
  ["Ext_Exp_A2", "EXT_ADC_2", 0x0f],
  ["Int_Exp_A3", "INT_ADC_3", 0x10],
  ["Int_Exp_A0", "INT_ADC_0", 0x11],
  ["Int_Exp_A1", "PPG", 0x12],
  ["Int_Exp_A2", "INT_ADC_2", 0x13],
];

/** The library's own channels that shimmer-capture-web has no column for. */
const LIBRARY_ONLY =
  /^(Clock 3_LSB|RealTime|Batt_Percentage|Packet_Reception_Rate_(Current|Trial)|System_Timestamp(_Plot(_Zeroed)?)?|Event_Marker|ECGtoHR_FW|ECG_LL-LA_(24|16)BIT)$/;

/**
 * The ADC line a derived sensor's channel is on, by the library's name for the line. With a derived
 * sensor set, the library names an internal ADC line for what is on it, as the Java driver does: a
 * PPG for its line (`PPG_A13`, `PPG1_A0`, `PPG2_A3`), the resistance amplifier on ID 0x10's. Their
 * values are the line's own, so shimmer-capture-web's column is the one it names for the ID.
 * `Skin_Temperature` is not among them: its calibrated value is degrees Celsius, not the line's
 * millivolts, so it keeps the library's name.
 */
function adcLineOf(adcs: readonly [string, string, number][], name: string): string {
  const ppg = /^PPG[12]?_(A\d+)$/.exec(name);
  if (ppg) return `Int_Exp_${ppg[1]}`;
  if (name === "Resistance_Amp") return adcs.find(([, , id]) => id === 0x10)![0];
  return name;
}

function sdkChannelOf(platform: "Shimmer3" | "Shimmer3R", name: string): SdkChannel | undefined {
  for (const [lib, c] of COMMON_NAMES) if (lib === name) return c;
  const adcs = platform === "Shimmer3R" ? ADC_SHIMMER3R : ADC_SHIMMER3;
  const line = adcLineOf(adcs, name);
  for (const [lib, sdk, id] of adcs) if (lib === line) return scalar(sdk, id);
  if (/^Pressure_BMP\d+$/.test(name)) return { name: "PRESSURE", id: 0x1b, cal: "pressure", rank: 0 };
  if (/^Temperature_BMP\d+$/.test(name)) return { name: "TEMPERATURE", id: 0x1a, cal: "pressure", rank: 1 };
  return undefined;
}

/** shimmer-capture-web's ExG channels are named for the chip, the channel and the width, whatever the
 * mode names them in the library: after a chip's status come its two channels, each as a calibrated
 * and a raw column. */
function exgNames(channels: readonly Channel[]): Map<number, SdkChannel> {
  const found = new Map<number, SdkChannel>();
  let chip = 0;
  let names: string[] = [];
  channels.forEach((c, i) => {
    const status = /^ECG_EMG_Status([12])$/.exec(c.name);
    if (status) {
      chip = Number(status[1]);
      names = [];
      found.set(i, scalar(`Exg${chip}_Status`, chip === 1 ? 0x1d : 0x20));
      return;
    }
    const width = /(24|16)BIT$/i.exec(c.name)?.[1];
    if (chip === 0 || !width) {
      chip = 0;
      return;
    }
    if (!names.includes(c.name)) names.push(c.name);
    const ch = names.indexOf(c.name) + 1;
    if (ch > 2) return;
    const base = chip === 1 ? (width === "16" ? 0x23 : 0x1e) : width === "16" ? 0x25 : 0x21;
    found.set(i, scalar(`Exg${chip}_CH${ch}_${width}Bit`, base + ch - 1));
  });
  return found;
}

export interface CaptureWebLayout extends RecordingColumns {
  /** The library's channels the layout has no name for, left under the library's. */
  readonly unmapped: readonly string[];
}

/**
 * The recording's columns as shimmer-capture-web writes them (its recorder over its SDK's frame):
 * `HostTime_ms`, `TIMESTAMP` (the raw ticks), then, in the order the SDK adds them to a frame,
 * `TIMESTAMP_CAL`, `Timestamp_Unix_CAL` where there is one, every channel's `_RAW` in the packet's
 * order, then every `_CAL`: the single-value channels (battery, ADCs, bridge amplifier, ExG) in the
 * packet's order, GSR's three, pressure and temperature, then the inertial groups (low-noise accel,
 * wide-range accel, gyro, magnetometer, high-g accel, second magnetometer). Names are the SDK's
 * (`LN_ACCEL_X`, `GYRO_X`, `BATTERY`, `EXT_ADC_0`), upper case; units are the library's, which are
 * the SDK's strings. Dropped, because the SDK's frame has no such field: the clock channel, the
 * battery percentage, the packet reception rates, the system timestamps, the event marker, and the
 * library's own ECG heart rate and derived lead (`LIBRARY_ONLY`). An ADC line with a PPG or the
 * resistance amplifier on it is the column of its ID (`PPG_A1` on a Shimmer3R is `PPG`, `PPG_A0`
 * is `INT_ADC_0`), as shimmer-capture-web names it whatever is on the line. `GSR_RAW` is the counts, the
 * library's raw `GSR_Skin_Resistance`. `withUnix` adds the `Timestamp_Unix_CAL` column, whose values
 * are the library's plot time when the stream is placed on the sensor's clock (`RealTime` channel
 * of `LogAndStreamProtocol.timeline`).
 *
 * `packetIds` is the packet's order: the inquiry's channel IDs (`LogAndStreamProtocol.inquiryChannelIds`),
 * which the firmware lists as it fills the packet, its MCU's ADCs, then the I2C sensors, then the
 * SPI ones (log-and-stream-common `ShimSens_configureChannels`). So a Shimmer3R's magnetometer
 * comes before its gyro and low-noise accel. Without it, the columns sort by channel ID, which
 * matches a Shimmer3 IMU-only stream and not every other.
 */
export function recordingLayoutCaptureWeb(
  channels: readonly Channel[],
  platform: "Shimmer3" | "Shimmer3R",
  withUnix: boolean,
  packetIds?: readonly number[] | null,
): CaptureWebLayout {
  const isCal = (c: Channel) => c.format === Format.CALIBRATED;
  const ticks = channels.findIndex((c) => c.name === "Timestamp" && !isCal(c));
  const timestampCal = channels.findIndex((c) => c.name === "Timestamp" && isCal(c));
  const exg = exgNames(channels);
  const unmapped = new Set<string>();
  type Entry = { i: number; header: string; units: string; group: number; id: number; rank: number; at: number };
  const inPacket = new Map<number, number>();
  packetIds?.forEach((id, k) => {
    if (!inPacket.has(id)) inPacket.set(id, k);
  });
  const byPacket = inPacket.size > 0;
  /** Its place in the packet; after every channel that has one, if it has none. */
  const placeOf = (sdk: SdkChannel): number => inPacket.get(sdk.wire ?? sdk.id) ?? Infinity;
  const raws: Entry[] = [];
  const cals: Entry[] = [];
  const seen = new Set<string>();
  const CAL_GROUP = { scalar: 0, gsr: 1, pressure: 2, inertial: 3, none: 4 } as const;
  channels.forEach((c, i) => {
    if (c.name === "Timestamp" || LIBRARY_ONLY.test(c.name)) return;
    let sdk = exg.get(i) ?? sdkChannelOf(platform, c.name);
    if (!sdk) {
      unmapped.add(c.name);
      sdk = { name: c.name, id: 0x100, cal: "none" };
    }
    if (!isCal(c) && sdk.noRaw) return;
    const header = isCal(c) ? `${sdk.name}_CAL` : `${sdk.rawName ?? sdk.name}_RAW`;
    if (seen.has(header)) return;
    seen.add(header);
    const entry = { i, header, units: c.units, group: CAL_GROUP[sdk.cal], id: sdk.id, rank: sdk.rank ?? 0, at: placeOf(sdk) };
    (isCal(c) ? cals : raws).push(entry);
  });
  // Sorts are stable, so channels that share a place keep the library's order.
  const order = (a: Entry, b: Entry): number => (byPacket ? a.at - b.at || a.id - b.id : a.id - b.id);
  raws.sort(order);
  cals.sort((a, b) => a.group - b.group || (a.group === 0 || a.group === 4 ? order(a, b) : a.rank - b.rank || a.id - b.id));
  const head: { i: number; header: string; units: string }[] = [];
  if (timestampCal >= 0) head.push({ i: timestampCal, header: "TIMESTAMP_CAL", units: channels[timestampCal]!.units });
  if (withUnix) head.push({ i: -1, header: "Timestamp_Unix_CAL", units: "ms" });
  return {
    ticks,
    timestampCal,
    columns: [...head, ...raws, ...cals].map(({ i, header, units }) => ({ i, header, units })),
    unmapped: [...unmapped],
  };
}

/** The recording's columns in the layout asked for. */
export function recordingLayout(
  layout: CsvLayout,
  channels: readonly Channel[],
  platform: "Shimmer3" | "Shimmer3R",
  withUnix: boolean,
  packetIds?: readonly number[] | null,
): RecordingColumns {
  return layout === "capture-web" ? recordingLayoutCaptureWeb(channels, platform, withUnix, packetIds) : recordingColumns(channels);
}

// --- Tests and measurements ----------------------------------------------------------------------

/** The data-rate test's steady rate, counted from `from` (its progress 1 s in); NaN before a
 * second of it has passed. */
export function steadyKibPerS(from: DataRate | null | undefined, d: DataRate): number {
  if (!from || d.elapsedMs - from.elapsedMs < 1000) return NaN;
  return (d.bytes - from.bytes) / 1024 / ((d.elapsedMs - from.elapsedMs) / 1000);
}

/** The factory test's suites, as the firmware numbers them. */
export const FACTORY_SUITES = ["everything", "the LEDs", "the chips", "the LED operating states"];

/** A factory test's result in a few words, and its tone: "on" passed, "err" failed, "warn" refused. */
export function factoryVerdict(r: FactoryTestResult): { text: string; tone: "on" | "err" | "warn" | "" } {
  const suite = FACTORY_SUITES[r.suite] ?? `suite ${r.suite}`;
  switch (r.outcome) {
    case FactoryTestOutcome.COMPLETE:
      if (r.verdict === FactoryTestVerdict.PASS) return { text: `${suite}: PASS`, tone: "on" };
      if (r.verdict === FactoryTestVerdict.FAIL)
        return { text: `${suite}: FAIL (0x${r.failureMask.toString(16).toUpperCase()})`, tone: "err" };
      return { text: `${suite}: done, no verdict: the LEDs are checked by eye`, tone: "" };
    case FactoryTestOutcome.REFUSED:
      return { text: `${suite}: refused, the sensor is streaming or logging`, tone: "warn" };
    case FactoryTestOutcome.UNANSWERED:
      return { text: `${suite}: not answered`, tone: "err" };
    case FactoryTestOutcome.INCOMPLETE:
      return { text: `${suite}: the report did not finish`, tone: "err" };
    default:
      return { text: `${suite}: the link was lost`, tone: "err" };
  }
}

/** The clock drift: the least-squares slope of the device's offset from this host's clock against
 * this host's time, from 3 samples on; NaN before. */
export function driftSlope(samples: readonly { readonly hostMs: number; readonly offsetMs: number }[]): number {
  if (samples.length < 3) return NaN;
  const n = samples.length;
  const mx = samples.reduce((a, p) => a + p.hostMs, 0) / n;
  const my = samples.reduce((a, p) => a + p.offsetMs, 0) / n;
  let sxy = 0;
  let sxx = 0;
  for (const p of samples) {
    sxy += (p.hostMs - mx) * (p.offsetMs - my);
    sxx += (p.hostMs - mx) ** 2;
  }
  return sxx > 0 ? sxy / sxx : NaN;
}

// --- The configuration and the SD card ------------------------------------------------------------

/** A setting's label made plain: the Java driver's HTML taken out. */
export const plainLabel = (label: string): string => label.replace(/<br\s*\/?>/gi, " ").replace(/<[^>]+>/g, "").trim();

/** How many bytes `next` changes of `now`. */
export function changedBytes(now: ArrayLike<number>, next: ArrayLike<number>): number {
  let n = 0;
  for (let i = 0; i < next.length; i++) if (next[i] !== now[i]) n++;
  return n;
}

export const sdChild = (dir: string, name: string): string => (dir === "/" ? name : `${dir}/${name}`);
export const sdParent = (path: string): string => (path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "/");

/** What Write asks before a configuration whose Audio Recording keeps raw audio goes out. */
export const SPEECH_QUESTION =
  "This Audio Recording keeps raw audio, which records speech. Everyone near the sensor needs to know. Write it?";

/** Whether a configuration's Audio Recording keeps raw audio; false where it has no such setting
 * (the firmware does not record audio, or has not been asked). */
export function keepsRawAudio(lib: HostCore, c: Configuration): boolean {
  return c.settings.some((s) => s.key === "audio_mode") && audioModeRecordsSpeech(lib, c.get("audio_mode"));
}

/** What a checked write did. */
export interface CheckedWrite {
  /** How many bytes of the edit the firmware's checks changed. */
  readonly corrected: number;
  /** The question about raw audio was put. */
  readonly asked: boolean;
  /** The ExG registers' own write, where they changed; null where they did not. */
  readonly exg: ConfigurationResult | null;
  /** The configuration write's result; null where nothing was written: the answer was no. */
  readonly result: ConfigurationResult | null;
}

/**
 * Write, over Bluetooth, as bindings/CAPTURE.md has it. The firmware's own checks are made on the
 * edit first (what the device would correct when it takes it, so that what is written is what reads
 * back); `onChecked` hears how many bytes they changed. Where the edit's Audio Recording then keeps
 * raw audio and the device's own configuration does not already, `confirmSpeech` is asked
 * `SPEECH_QUESTION`, and nothing is written on a no. Then the ExG registers if they changed, which
 * the chips take from their own command, then the configuration, read back. A register write that is
 * not complete throws its message.
 */
export async function writeChecked(
  lib: HostCore,
  session: ShimmerSession,
  edit: Configuration,
  confirmSpeech: (question: string) => boolean | Promise<boolean>,
  onChecked?: (corrected: number) => void,
  onExg?: (result: ConfigurationResult) => void,
): Promise<CheckedWrite> {
  const corrected = edit.applyFirmwareRules(session.protocol);
  onChecked?.(corrected);
  let asked = false;
  if (keepsRawAudio(lib, edit)) {
    const own = session.editConfiguration();
    const already = own !== null && keepsRawAudio(lib, own);
    own?.close();
    if (!already) {
      asked = true;
      if (!(await confirmSpeech(SPEECH_QUESTION))) return { corrected, asked, exg: null, result: null };
    }
  }
  const held = session.configuration;
  const bytes = edit.bytes;
  let exg: ConfigurationResult | null = null;
  if (bytes.length >= 30 && held.length >= 30 && bytes.subarray(10, 30).some((b, i) => b !== held[10 + i])) {
    exg = await session.writeExgRegisters(bytes.slice(10, 30));
    if (!exg.complete) throw new Error(exg.message);
    onExg?.(exg);
  }
  return { corrected, asked, exg, result: await session.writeConfiguration(bytes) };
}

// --- Event markers and audio recording -------------------------------------------------------------

/** What a probe said of the firmware, as a device shows it: yes, no, or not asked yet. */
export const askedText = (has: boolean | null | undefined): string => (has == null ? "not asked yet" : has ? "yes" : "no");

/** The device's clock ticks this many times a second: an event record's `ticks`. */
export const TICKS_PER_SECOND = 32768;

/** One event marker as it is listed: its sequence number, its time on the device's clock in
 * seconds, and what it is, in the library's words. */
export interface Marker {
  readonly seq: number;
  readonly seconds: number;
  readonly text: string;
}

/** A record's sequence number is 16 bits: 0 follows 65535. */
export const SEQUENCE_NUMBERS = 65536;

/** Where the list's records are from: the device, as they arrive, or an event file opened. */
export type EventSource = "live" | "file";

/** The event markers a device sends once they are turned on, as the view lists them: the newest
 * first, at most the last 200, and how many records the link lost, by the gaps in their sequence
 * numbers, which are 16 bits: 0 follows 65535 with nothing lost. Or an event file's records, which
 * replace them until a live record arrives and starts the list afresh. Every record since the list
 * was last cleared is kept for Save as CSV, not just the 200 shown. */
export class EventMarkers {
  static readonly KEPT = 200;
  /** The markers kept, the newest first. */
  readonly list: Marker[] = [];
  /** Every record since the list was last cleared, the oldest first: what Save as CSV writes. */
  readonly records: EventRecord[] = [];
  /** Where the records are from. */
  source: EventSource = "live";
  /** The event file the list shows, by its name, and its header's offset to real-world time
   * (`rtc_offset_ticks`); null for live records. */
  file: { readonly name: string; readonly offsetTicks: number } | null = null;
  /** Records the link lost, since the markers were last turned on or the list was last cleared. */
  lost = 0;
  /** The sequence number the next record has if none is lost; null before it is known. */
  private next: number | null = null;

  /** The markers were turned on: the link numbers its records from 0 again. */
  opened(): void {
    this.next = 0;
    this.lost = 0;
  }

  /** A record, as it arrives. One after an event file's records clears them first. */
  add(record: EventRecord): void {
    if (this.source === "file") this.clear();
    if (this.next !== null) this.lost += (((record.seq - this.next) % SEQUENCE_NUMBERS) + SEQUENCE_NUMBERS) % SEQUENCE_NUMBERS;
    this.next = (record.seq + 1) % SEQUENCE_NUMBERS;
    this.keep(record);
  }

  /** An event file's records in place of the list, the oldest first as the file has them. */
  showFile(name: string, offsetTicks: number, records: readonly EventRecord[]): void {
    this.clear();
    this.source = "file";
    this.file = { name, offsetTicks };
    for (const record of records) this.keep(record);
  }

  private keep(record: EventRecord): void {
    this.records.push(record);
    this.list.unshift({ seq: record.seq, seconds: record.ticks / TICKS_PER_SECOND, text: record.message });
    if (this.list.length > EventMarkers.KEPT) this.list.length = EventMarkers.KEPT;
  }

  /** Empties the list, the records and the count of records lost; the list is live again. */
  clear(): void {
    this.list.length = 0;
    this.records.length = 0;
    this.lost = 0;
    this.source = "live";
    this.file = null;
  }

  /** Save as CSV: the file's name, saved at `savedMs`, and its text, every record kept. */
  csv(savedMs: number): { name: string; text: string } {
    const offset = this.file?.offsetTicks ?? 0;
    return {
      name: eventsCsvName(this.source, savedMs),
      text: csvLine(EVENTS_CSV_COLUMNS) + this.records.map((r) => eventsCsvRow(this.source, r, offset)).join(""),
    };
  }
}

// The list saved as CSV, as shimmer-capture-web writes it (bindings/CAPTURE.md): a row of names, then
// a row per record, the oldest first; the recording's cells, CRLF.

/** The CSV's names. */
export const EVENTS_CSV_COLUMNS = ["source", "seq", "type", "event", "channel", "button", "ttl", "flags", "ticks", "unix_ms", "time_utc", "dropped"] as const;

/** `events_live_2026-11-16T09-30-00-125Z.csv`: where the records are from, and when the list was
 * saved, in UTC, as ISO 8601 with `:` and `.` as `-`. */
export const eventsCsvName = (source: EventSource, savedMs: number): string =>
  `events_${source}_${new Date(savedMs).toISOString().replace(/[:.]/g, "-")}.csv`;

/** A record's time in milliseconds since the Unix epoch: its ticks and the event file's offset to
 * real-world time (0 for a live record), at 32.768 ticks a millisecond. */
export const eventUnixMs = (ticks: number, offsetTicks = 0): number => (ticks + offsetTicks) / (TICKS_PER_SECOND / 1000);

/** One record's row: where it is from, its sequence number, type and words, its input (0 the button,
 * 1 the TTL input, empty for none), the button held and the TTL input high (1 or 0), its flags in
 * hex, its ticks, its time since the Unix epoch in ms to three decimals and in UTC, and the edges
 * dropped. */
export function eventsCsvRow(source: EventSource, r: EventRecord, offsetTicks = 0): string {
  const unixMs = eventUnixMs(r.ticks, offsetTicks);
  return csvLine([
    source,
    r.seq,
    r.kind,
    r.message,
    r.channel === EVENT_INPUT_NONE ? "" : r.channel,
    r.state & 1 ? 1 : 0,
    r.state & 2 ? 1 : 0,
    `0x${r.flags.toString(16).padStart(2, "0")}`,
    r.ticks,
    unixMs.toFixed(3),
    new Date(unixMs).toISOString(),
    r.dropped,
  ]);
}

/** A record's `channel` for neither input. */
export const EVENT_INPUT_NONE = 255;

/** An event file's record (a `FileRecords.parseEventFile` record after its header) as the device
 * sends one live. */
export function eventRecordOf(fields: FieldRecord): EventRecord {
  const n = (key: string): number => Number(fields[key] ?? NaN);
  return {
    kind: n("kind"),
    flags: n("flags"),
    seq: n("seq"),
    ticks: n("ticks"),
    channel: n("channel"),
    state: n("state"),
    dropped: n("dropped"),
    message: String(fields["describe"] ?? ""),
  };
}

// --- The event markers on the plot -----------------------------------------------------------------

/** A packet's raw Timestamp is the low 24 bits of the device's clock, which an event record's ticks
 * count in full. */
const TIMESTAMP_TICKS = 0x1000000;

/** Where a record is drawn on the plot's time axis, in seconds (bindings/CAPTURE.md): the low 24
 * bits of its ticks less the latest sample's raw Timestamp, taken as a signed 24-bit difference
 * (-8388608 to 8388607 ticks), at 32768 ticks a second, added to where that sample is (`sampleX`).
 * The records and the packets' timestamps are the one clock, so this holds on any time axis, and
 * for a record that arrives after packets sampled later than its edge. */
export function markerX(ticks: number, sampleTimestamp: number, sampleX: number): number {
  let delta = (((ticks - sampleTimestamp) % TIMESTAMP_TICKS) + TIMESTAMP_TICKS) % TIMESTAMP_TICKS;
  if (delta >= TIMESTAMP_TICKS / 2) delta -= TIMESTAMP_TICKS;
  return sampleX + delta / TICKS_PER_SECOND;
}

/** The input a marker is coloured for: the button, the TTL input, or neither. */
export type MarkerInput = "button" | "ttl" | "none";

/** One record drawn on the plot: where, its words beside the line, and its input. */
export interface PlotMarker {
  readonly x: number;
  readonly label: string;
  readonly input: MarkerInput;
}

/** The record types drawn: an edge (1) and edges lost (4); the inputs' state (2) and heartbeats (3)
 * are listed, not drawn. */
const DRAWN_KINDS = new Set([1, 4]);

/** The space a label needs on the plot: one closer than this to the one drawn before it is left
 * out, its line still drawn. */
export const MARKER_LABEL_GAP_PX = 40;

/** Which markers' labels are drawn, the markers at these pixels in order: each not closer than
 * `MARKER_LABEL_GAP_PX` to the label drawn before it. */
export function markerLabels(px: readonly number[]): boolean[] {
  let last = -Infinity;
  return px.map((p) => {
    if (p - last < MARKER_LABEL_GAP_PX) return false;
    last = p;
    return true;
  });
}

/**
 * The event markers on the plot (bindings/CAPTURE.md): each edge and each loss of edges a device
 * sends while it streams, placed by its distance from the latest sample (`markerX`), in time order,
 * at most the last 500, the oldest dropped first. A record before the stream's first sample, or
 * while it is not streaming, is not drawn. The plot's Clear empties them with the samples.
 */
export class PlotMarkers {
  static readonly KEPT = 500;
  /** The markers, in order along the time axis. */
  readonly list: PlotMarker[] = [];
  /** The latest sample's raw Timestamp and where it is on the plot; null while none is. */
  private latest: { readonly timestamp: number; readonly x: number } | null = null;

  /** A sample, as the plot takes it: its raw Timestamp, and where it is on the time axis. */
  sample(timestamp: number, x: number): void {
    if (Number.isFinite(timestamp) && Number.isFinite(x)) this.latest = { timestamp, x };
  }

  /** The stream stopped: no sample is the latest until the next stream's first. */
  stopped(): void {
    this.latest = null;
  }

  /** A record as it arrives; the marker it drew, or null for one not drawn. */
  add(record: EventRecord): PlotMarker | null {
    const at = this.latest;
    if (at === null || !DRAWN_KINDS.has(record.kind)) return null;
    const marker: PlotMarker = {
      x: markerX(record.ticks, at.timestamp, at.x),
      label: record.message,
      input: record.channel === 0 ? "button" : record.channel === 1 ? "ttl" : "none",
    };
    // A record can arrive after packets sampled later than its edge: kept in time order.
    let i = this.list.length;
    while (i > 0 && this.list[i - 1]!.x > marker.x) i--;
    this.list.splice(i, 0, marker);
    if (this.list.length > PlotMarkers.KEPT) this.list.splice(0, this.list.length - PlotMarkers.KEPT);
    return marker;
  }

  /** Empties them, as the plot's Clear does its samples. */
  clear(): void {
    this.list.length = 0;
  }
}

/** A stream's raw Timestamp, where its channels have one: the index of its values; -1 for none. */
export const rawTimestampAt = (channels: readonly Channel[]): number =>
  channels.findIndex((c) => c.name === "Timestamp" && c.format !== Format.CALIBRATED);

// --- A file opened from this host ------------------------------------------------------------------

/** What a file opened is, by the name's extension in any case: `.WAV`, `.AFP`, and anything else an
 * event file. */
export type OpenedKind = "event file" | "WAV" | "fingerprint file";

export function openedKind(name: string): OpenedKind {
  const lower = name.toLowerCase();
  return lower.endsWith(".wav") ? "WAV" : lower.endsWith(".afp") ? "fingerprint file" : "event file";
}

/** A file opened, as the view shows it: its name, what it is, and either what the library read
 * (`lines`: the name, each field of its header `key: value`, and for a fingerprint file the count
 * of its CHUNK and its LANDMARK records) or why it does not read. */
export interface OpenedFile {
  readonly name: string;
  readonly kind: OpenedKind;
  readonly refusal: string | null;
  readonly lines: readonly string[];
  /** Its records, the header first; empty for one that does not read. */
  readonly records: readonly FieldRecord[];
}

/** Reads a file whole by the library's parser for what its name says it is: an event file
 * (`FileRecords.parseEventFile`), a WAV (`parseAudioWavHeader`, with its length) or a fingerprint file
 * (`parseAudioFingerprintFile`). */
export function readOpenedFile(lib: HostCore, name: string, bytes: Uint8Array): OpenedFile {
  const kind = openedKind(name);
  const read =
    kind === "WAV" ? FileRecords.parseAudioWavHeader(lib, bytes, bytes.length)
    : kind === "fingerprint file" ? FileRecords.parseAudioFingerprintFile(lib, bytes)
    : FileRecords.parseEventFile(lib, bytes);
  if (read.refusal !== null) return { name, kind, refusal: read.refusal, lines: [name, read.refusal], records: [] };
  const header = read.records[0] ?? {};
  const lines = [name, ...Object.entries(header).map(([key, value]) => `${key}: ${String(value)}`)];
  if (kind === "fingerprint file") {
    for (const what of ["CHUNK", "LANDMARK"]) lines.push(`${what} records: ${read.records.filter((r) => r["kind"] === what).length}`);
  }
  return { name, kind, refusal: null, lines, records: read.records };
}

/**
 * The event markers and audio view's state for one device (bindings/CAPTURE.md): what the two probes
 * said, the markers' result and list, the markers on the plot, the file opened last, and the two
 * statuses, each in the library's words. It hears the session's events, and the plot's samples
 * (`plot.sample`); the commands are the session's own (`setEventStream`, `readEventChannelStatus`,
 * `readAudioStatus`), each from READY and only where its probe said yes (`eventsBlocked`,
 * `audioBlocked`).
 */
export class MarkersView {
  /** Whether the firmware has the event markers: true, false, or null, not asked yet. */
  eventChannel: boolean | null = null;
  /** Whether the firmware records audio: true, false, or null, not asked yet. */
  audio: boolean | null = null;
  /** Whether the markers are on, as the last result the device acknowledged said; null before one. */
  streaming: boolean | null = null;
  /** The last event stream result. */
  streamResult: string | null = null;
  /** The event channel's status, as last read. */
  eventStatus: string | null = null;
  /** The audio recorder's status, as last read. */
  audioStatus: string | null = null;
  readonly markers = new EventMarkers();
  /** The edges and losses drawn on the plot while the device streams; a new stream starts them
   * afresh. */
  readonly plot = new PlotMarkers();
  /** The file opened last, as the view shows it; null before one. */
  opened: OpenedFile | null = null;

  /** Opens a file from this host, read whole by the library (`readOpenedFile`). An event file's
   * records replace the list; a file that does not read leaves it as it was. */
  openFile(lib: HostCore, name: string, bytes: Uint8Array): OpenedFile {
    const file = readOpenedFile(lib, name, bytes);
    this.opened = file;
    if (file.refusal === null && file.kind === "event file") {
      const offset = Number(file.records[0]?.["rtc_offset_ticks"] ?? 0);
      this.markers.showFile(name, Number.isFinite(offset) ? offset : 0, file.records.slice(1).map(eventRecordOf));
    }
    return file;
  }

  /** Why the event markers cannot be turned on or off, nor the event status read; null where the
   * firmware said it has them. */
  get eventsBlocked(): string | null {
    return this.eventChannel === true ? null : this.eventChannel === false ? "this firmware has no event markers" : "the firmware has not been asked whether it has event markers";
  }

  /** Why the audio status cannot be read; null where the firmware said it records audio. */
  get audioBlocked(): string | null {
    return this.audio === true ? null : this.audio === false ? "this firmware does not record audio" : "the firmware has not been asked whether it records audio";
  }

  /** One of the session's events; true if it was one of the view's, which then shows something new.
   * A record is also drawn on the plot where it is one drawn (`PlotMarkers.add`). */
  onEvent(e: Event, session: Pick<ShimmerSession, "eventChannel">): boolean {
    switch (e.type) {
      case EventType.STATE_CHANGED:
        if (e.state === State.STREAMING) this.plot.clear();
        else this.plot.stopped();
        return false;
      case EventType.AUDIO_SUPPORT:
        this.audio = AudioSupport.of(e).supported;
        return true;
      case EventType.EVENT_STREAM_RESULT: {
        this.eventChannel = session.eventChannel;
        this.streamResult = e.message;
        const result = EventStreamResult.of(e);
        if (result.complete) {
          this.streaming = result.enabled;
          if (result.enabled) this.markers.opened();
        }
        return true;
      }
      case EventType.EVENT_RECORD: {
        const record = EventRecord.of(e);
        this.markers.add(record);
        this.plot.add(record);
        return true;
      }
      case EventType.EVENT_CHANNEL_STATUS:
        this.eventStatus = e.message;
        return true;
      case EventType.AUDIO_STATUS:
        this.audioStatus = e.message;
        return true;
      default:
        return false;
    }
  }
}

/** The two probes, asked once at READY: whether the firmware records audio, then whether it has the
 * event markers. Neither changes the device. They decide which settings its configuration has, so
 * the configuration is taken afresh after them. */
export async function probeMarkersAndAudio(session: ShimmerSession): Promise<void> {
  await session.probeAudio();
  await session.probeEventChannel();
}

/** Why a downloaded file is not the card's, or null: its size, and whether the library reads it. */
export function sdUnverified(lib: HostCore, bytes: Uint8Array, size: number): string | null {
  if (bytes.length !== size) return `${bytes.length} bytes where the card has ${size}`;
  const reader = new SdDataFile(lib);
  try {
    reader.receive(bytes);
    reader.finish();
    return reader.records > 0 ? null : "no records";
  } catch (e) {
    return e instanceof Error ? e.message : String(e);
  } finally {
    reader.close();
  }
}

// --- The files written beside a data file, in the SD card view --------------------------------------

/** A file a download takes: its path on the card and its size; for a file written beside a data
 * file, its kind's name (`events`, `audio`: the root of its tree on the card), and none for the
 * rest. */
export interface SdFile {
  readonly path: string;
  readonly size: number;
  readonly companion?: string;
}

/** The kinds of file written beside a data file that a device has (bindings/CAPTURE.md), by their
 * place in `sdCompanionKinds`: the event file where it said it has the event channel,
 * the WAV and the fingerprint file where it said it records audio; not asked, none. */
export function sdCompanionKindsOf(lib: HostCore, has: { readonly eventChannel: boolean | null; readonly audio: boolean | null }): number[] {
  const said: Readonly<Record<string, boolean | null>> = { events: has.eventChannel, audio: has.audio };
  return sdCompanionKinds(lib).flatMap((k, i) => (said[k.name] === true ? [i] : []));
}

/** The roots a delete may leave a folder empty in, and take it: `data`, and each kind's the device
 * has. The firmware deletes nothing else. */
export const sdDeletableRoots = (lib: HostCore, kinds: readonly number[]): string[] => [
  "data",
  ...kinds.map((k) => sdCompanionKinds(lib)[k]!.name),
];

/** Whether `path` is inside one of `roots`. */
export const sdInside = (path: string, roots: readonly string[]): boolean => roots.some((r) => path.startsWith(`${r}/`));

/** A session's folder listed under one kind's root, before a download: its entries; null where the
 * card has no such folder (not found: FatFs FR_NO_FILE or FR_NO_PATH, which is not a failure), or
 * where it refused the listing otherwise (`refusal`, shown), the session then having none of that
 * kind in this download. */
export interface SdCompanionListing {
  /** The session's folder under `data/`. */
  readonly session: string;
  /** The kind's place in `sdCompanionKinds`. */
  readonly kind: number;
  /** The folder listed: the session's under the kind's root. */
  readonly path: string;
  readonly entries: readonly SdEntry[] | null;
  readonly refusal: string | null;
}

/** A listing's statuses that mean the card has no such folder: FatFs FR_NO_FILE and FR_NO_PATH. */
export const SD_NOT_FOUND: readonly number[] = [4, 5];

/** A file `sdWalk` found: its path on the card, size and date (ms since the Unix epoch). */
export interface SdWalkFile extends SdFile {
  readonly modifiedMs: number;
}

/** A folder's tree, as `sdWalk` lists it. */
export interface SdTree {
  /** The folders under the root, each before the folders and files inside it. */
  readonly dirs: string[];
  /** The files under the root, in the order the card lists them, folder by folder. */
  readonly files: SdWalkFile[];
  /** Entries whose name is longer than the card gives in a listing: they cannot be named by path,
   * so are not walked or taken. */
  readonly skipped: string[];
  /** Folders deeper than `maxDepth`: listed in `dirs`, not walked. */
  readonly tooDeep: string[];
  /** The files' bytes. */
  readonly totalBytes: number;
}

/**
 * Lists a folder's whole tree on the card, depth-first: each folder's entries in the order the card
 * gives them, a folder walked as it comes. `held` holds listings already made, by path, which are
 * not asked for again; `onListed` is told of each listing made. A listing that fails rejects with
 * the `SdListingError` that `sdListAll` gives, which carries the firmware's status (a root the card
 * does not have is FR_NO_PATH, `SD_NOT_FOUND`). Folders deeper than `maxDepth` (8, by default, a
 * guard against a damaged directory table) are not walked; the root is depth 0.
 */
export async function sdWalk(
  session: Pick<ShimmerSession, "sdListAll">,
  root: string,
  {
    maxDepth = 8,
    held = new Map(),
    onListed,
  }: {
    readonly maxDepth?: number;
    readonly held?: ReadonlyMap<string, readonly SdEntry[]>;
    readonly onListed?: (path: string, entries: readonly SdEntry[]) => void;
  } = {},
): Promise<SdTree> {
  const tree = { dirs: [] as string[], files: [] as SdWalkFile[], skipped: [] as string[], tooDeep: [] as string[], totalBytes: 0 };
  const walk = async (dir: string, depth: number): Promise<void> => {
    let entries = held.get(dir);
    if (entries === undefined) {
      entries = await session.sdListAll(dir);
      onListed?.(dir, entries);
    }
    for (const e of entries) {
      const path = sdChild(dir, e.name);
      if (e.nameTruncated) tree.skipped.push(path);
      else if (e.directory) {
        tree.dirs.push(path);
        if (depth + 1 > maxDepth) tree.tooDeep.push(path);
        else await walk(path, depth + 1);
      } else {
        tree.files.push({ path, size: e.size, modifiedMs: e.modifiedMs });
        tree.totalBytes += e.size;
      }
    }
  };
  await walk(root, 0);
  return tree;
}

/**
 * Lists the folders a download's files written beside its data files are in (bindings/CAPTURE.md),
 * once the ticked entries are walked and before any file is downloaded, with Consensys backup layout
 * on or off: the folder of each session a file under `data/` is taken from, under each kind's root
 * the device has (`kinds`, from `sdCompanionKindsOf`), as a folder is, 16 at a time; the sessions in
 * the order their first files come, and for each, the kinds in the library's order. A folder the view
 * already holds (`held`, by path) is not listed again, as a folder opened again is not; Read the card
 * lists afresh.
 */
export async function sdListCompanions(
  session: Pick<ShimmerSession, "sdListDirectory"> & { readonly protocol: Pick<LogAndStreamProtocol, "sdCompanionPath"> },
  files: readonly SdFile[],
  kinds: readonly number[],
  held: ReadonlyMap<string, readonly SdEntry[]> = new Map(),
): Promise<SdCompanionListing[]> {
  const sessions: string[] = [];
  for (const f of files) {
    const folder = sdParent(f.path);
    if (f.path.startsWith("data/") && !sessions.includes(folder)) sessions.push(folder);
  }
  const listings: SdCompanionListing[] = [];
  for (const folder of sessions) {
    for (const kind of kinds) {
      const path = session.protocol.sdCompanionPath(folder, kind);
      if (path === null) continue;
      const known = held.get(path);
      if (known !== undefined) {
        listings.push({ session: folder, kind, path, entries: [...known], refusal: null });
        continue;
      }
      let entries: SdEntry[] | null = [];
      let refusal: string | null = null;
      for (;;) {
        const r = await session.sdListDirectory(path, entries.length);
        if (!r.complete) {
          // Not found on the first ask is none of that kind; anything else is said.
          if (!(entries.length === 0 && r.status !== null && SD_NOT_FOUND.includes(r.status))) refusal = r.message;
          entries = null;
          break;
        }
        entries.push(...r.entries);
        if (r.figures[1] !== 1 || r.entries.length === 0) break;
      }
      listings.push({ session: folder, kind, path, entries, refusal });
    }
  }
  return listings;
}

/**
 * What a download takes, and how many files written beside its data files stay on the card
 * (bindings/CAPTURE.md). With Consensys backup layout off, each data file, then its companions: for
 * each kind listed, in the library's order of kinds and extensions (the event file; the WAV, then
 * the fingerprint file), the file `sdCompanionPath` names, where its session's listing has it. With
 * the layout on, the files as they are (Consensys' importer reads the first folder under a device's
 * as data), and `left` counts the companions those listings have of the data files taken. A
 * companion ticked itself (`sdDataPathForCompanion` knows its path) goes as one: with the layout off
 * at its path, read by its kind's parser; with it on, it stays on the card. No file is taken twice.
 */
export function sdDownloadPlan(
  lib: HostCore,
  protocol: Pick<LogAndStreamProtocol, "sdCompanionPath" | "sdDataPathForCompanion">,
  files: readonly SdFile[],
  listings: readonly SdCompanionListing[],
  consensys: boolean,
): { files: SdFile[]; left: number } {
  const kinds = sdCompanionKinds(lib);
  const out: SdFile[] = [];
  const seen = new Set<string>();
  const take = (f: SdFile): void => {
    if (seen.has(f.path)) return;
    seen.add(f.path);
    out.push(f);
  };
  let left = 0;
  for (const f of files) {
    if (protocol.sdDataPathForCompanion(f.path) !== null) {
      // A companion ticked itself: its kind's name is its tree's root.
      if (!consensys) take({ path: f.path, size: f.size, companion: f.path.split("/")[0]! });
      continue;
    }
    take(f);
    if (!f.path.startsWith("data/")) continue;
    for (const listing of listings.filter((l) => l.session === sdParent(f.path))) {
      const kind = kinds[listing.kind]!;
      const extensions = kind.extensions.length ? kind.extensions.map((_, i) => i) : [null];
      for (const extension of extensions) {
        const path = protocol.sdCompanionPath(f.path, listing.kind, extension);
        const entry = listing.entries?.find((e) => !e.directory && sdChild(listing.path, e.name) === path);
        if (!path || !entry) continue;
        if (consensys) left++;
        else take({ path, size: entry.size, companion: kind.name });
      }
    }
  }
  return { files: out, left };
}

/**
 * Delete verified from the card (bindings/CAPTURE.md): `sdDelete` of each file, in the order given
 * (the order they were downloaded), then of each folder that leaves empty, deepest first, inside
 * `roots` (`sdDeletableRoots`), as far as `folders` (each folder the view has listed, by its path)
 * shows it empty; at one depth, in the order their files came, so a folder under `data/` before its
 * companions' under `events/` and `audio/`. A folder not listed stays, and the card refuses one that
 * is not empty. `folders` is kept as the card now is. Each result goes to `said`, and one that is
 * not complete leaves its path and the rest carries on. The paths deleted, files then folders.
 */
export async function sdDeleteVerified(
  session: Pick<ShimmerSession, "sdDelete">,
  paths: readonly string[],
  folders: Map<string, SdEntry[]>,
  roots: readonly string[],
  said: (r: SdResult) => void,
): Promise<string[]> {
  const deleted: string[] = [];
  const emptied: string[] = [];
  const gone = (path: string): void => {
    deleted.push(path);
    const dir = sdParent(path);
    const left = folders.get(dir);
    if (left) folders.set(dir, left.filter((e) => sdChild(dir, e.name) !== path));
    if (!emptied.includes(dir)) emptied.push(dir);
  };
  for (const path of paths) {
    const r = await session.sdDelete(path);
    said(r);
    if (r.complete) gone(path);
  }
  // A stable sort: at one depth, the order their files came.
  const depth = (p: string): number => p.split("/").length;
  while (emptied.length) {
    emptied.sort((a, b) => depth(b) - depth(a));
    const dir = emptied.shift()!;
    if (!sdInside(dir, roots) || folders.get(dir)?.length !== 0) continue;
    const r = await session.sdDelete(dir);
    said(r);
    if (!r.complete) continue;
    folders.delete(dir);
    gone(dir);
  }
  return deleted;
}

/** Why a file written beside a data file and downloaded is not the card's, or null: its size, and
 * whether the library's parser for its kind reads it (`readOpenedFile`: the WAV by its header,
 * with its length). */
export function sdCompanionUnverified(lib: HostCore, path: string, bytes: Uint8Array, size: number): string | null {
  if (bytes.length !== size) return `${bytes.length} bytes where the card has ${size}`;
  return readOpenedFile(lib, path, bytes).refusal;
}

// --- What the page tells the person, which rules decide (DEV-1542) -----------------------------

/** Why controls that need the sensor stopped are held while a stop this page sent is finishing
 * (DEV-1553), word for word on every one of them. */
export const STOP_FINISHING_REASON =
  "The sensor is still finishing the stop. This waits until the sensor says it has stopped sensing.";

/**
 * Why the device's clock is not set now, or null if it may be (DEV-1549). While the device senses,
 * released firmware up to v1.01.027 steps the running session's timestamps, and newer firmware
 * holds the set until sensing stops, so on every firmware the set waits: a clock meant for a
 * session is set before the session starts. And not while a stop this page sent is still finishing.
 * `streaming` is the session's state; `sdLogging` is the device's own word, from its status.
 */
export function clockSetHeldReason(streaming: boolean, sdLogging: boolean, stopping: boolean): string | null {
  if (!(streaming || sdLogging)) return stopping ? STOP_FINISHING_REASON : null;
  const what = streaming && sdLogging ? "the stream and SD logging" : streaming ? "the stream" : "SD logging";
  return (
    `Stop ${what} first, or set the clock before you start. While the sensor is sensing, released ` +
    "firmware up to v1.01.027 steps the running session's timestamps, and newer firmware holds the " +
    "set until sensing stops."
  );
}

/**
 * Why the device would not start a log, or null if nothing known stands in the way. The firmware
 * starts a log only with logging allowed by the configuration (log triggers not None), a card in
 * and without a file error, and the device neither docked nor on USB power; otherwise a start
 * still gets its ACK and nothing says it did not log, so the device's own status is the word.
 * `loggingDisabled` is the stored configuration's log triggers saying None, null if not known.
 * What the status does not say (`usbPluggedIn` null) is never inferred.
 */
export function sdLogBlockedReason(status: DeviceStatus | null, loggingDisabled: boolean | null): string | null {
  if (status?.docked === true) {
    return "The sensor is docked, and it doesn't log to its SD card while docked. Undock it to log.";
  }
  if (status?.usbPluggedIn === true) {
    return "The sensor is on USB power, and it doesn't log to its SD card while USB is plugged in. Unplug it to log.";
  }
  if (status?.sdPresent === false) return "There's no SD card in the sensor.";
  if (status?.sdError === true) return "The sensor reports an SD file error, so it won't start a log.";
  if (loggingDisabled === true) {
    return "SD logging is turned off in the sensor's configuration (What Else Starts Logging: None).";
  }
  return null;
}

/** The library's key for a Shimmer3 whose low-noise accelerometer still has the pre-2025
 * KXTC9-2050 default calibration (`calibrationWarnings`, C ABI 30; over the dock, C ABI 36). The
 * library decides it and words it; a host only shows it. */
export const STALE_LN_ACCEL_DEFAULT = "stale_ln_accel_default";

/** The library's warning that a Shimmer3's low-noise accelerometer still has the pre-2025 default,
 * among `warnings` (a session's `calibrationWarnings`), or null. */
export function staleLnAccelWarning(warnings: readonly CalibrationWarning[] | undefined): CalibrationWarning | null {
  return warnings?.find((w) => w.key === STALE_LN_ACCEL_DEFAULT) ?? null;
}

/** The calibration groups a stream's numbers can come from: how each reads in the summary, and the
 * channel that says the stream carries it. */
const CALIBRATION_GROUPS: Record<string, { readonly label: string; readonly carried: (name: string) => boolean }> = {
  accel_ln: { label: "low-noise accelerometer", carried: (n) => n.startsWith("Accel_LN_") },
  gyro: { label: "gyroscope", carried: (n) => n.startsWith("Gyro_") },
  accel_wr: { label: "wide-range accelerometer", carried: (n) => n.startsWith("Accel_WR_") },
  mag: { label: "magnetometer", carried: (n) => /^Mag_[XYZ]$/.test(n) },
  alt_accel: { label: "high-g accelerometer", carried: (n) => n.startsWith("Accel_HighG_") },
  alt_mag: { label: "second magnetometer", carried: (n) => n.startsWith("Mag_Alt_") },
};

/**
 * One line saying what a stream's numbers mean: for each inertial group the stream carries, its
 * range in use and whether the calibration in force is the device's own or the part's defaults, marking a
 * Shimmer3 still on the pre-2025 KXTC9-2050 default, as the library's `warnings` say. Null if the stream carries none of them. It is
 * the line to compare against Consensys.
 */
export function calibrationSummary(
  calibrations: readonly Calibration[],
  channelNames: readonly string[],
  warnings: readonly CalibrationWarning[] | undefined,
  rangeInUse: (sensor: string) => number | null = () => null,
): string | null {
  const staleLn = staleLnAccelWarning(warnings) !== null;
  const parts: string[] = [];
  const done = new Set<string>();
  for (const c of calibrations) {
    const group = CALIBRATION_GROUPS[c.sensor];
    if (!group || done.has(c.sensor) || !channelNames.some(group.carried)) continue;
    // One range per group: the one in use, else the first the device reports (a sensor with one range).
    const inUse = rangeInUse(c.sensor);
    if (inUse !== null && c.range !== inUse && calibrations.some((o) => o.sensor === c.sensor && o.range === inUse)) continue;
    done.add(c.sensor);
    const source = c.own ? "the device's own" : c.source === 0 ? "the part's defaults" : "the device's own for some parts, defaults for the rest";
    const stale = staleLn && c.sensor === "accel_ln" && c.own;
    parts.push(`${group.label} ${c.rangeLabel} (${source}${stale ? ", pre-2025 default, reads about 17 % high" : ""})`);
  }
  return parts.length === 0 ? null : `calibration: ${parts.join(" · ")}`;
}

/** What a browser offers for reaching a sensor: `transportAdvice`'s input. */
export interface PlatformSupport {
  readonly isIOS: boolean;
  readonly isAndroid: boolean;
  readonly webBluetooth: boolean;
  readonly webSerial: boolean;
}

/** The link a connection needs: Web Bluetooth (BLE), Web Serial over Bluetooth's serial profile
 * (Classic), or Web Serial over a wired port (USB). */
export type TransportNeed = "ble" | "classic" | "usb";

/** Reads the platform from a user agent string and the APIs the browser has; iPadOS says Macintosh,
 * with touch points. */
export function platformSupport(
  userAgent: string,
  maxTouchPoints: number,
  webBluetooth: boolean,
  webSerial: boolean,
): PlatformSupport {
  return {
    isIOS: /iPhone|iPad|iPod/.test(userAgent) || (/Macintosh/.test(userAgent) && maxTouchPoints > 1),
    isAndroid: /Android/.test(userAgent),
    webBluetooth,
    webSerial,
  };
}

/**
 * What to tell a person whose browser cannot make a connection, or will make it only after a step
 * that is easy to miss; null where nothing needs saying. The BLE alternative is offered only as
 * "a sensor that also supports BLE": a Shimmer3 with only Classic Bluetooth cannot be reached from
 * iOS by any route, and a wired-only sensor has no Bluetooth to pair.
 */
export function transportAdvice(p: PlatformSupport, need: TransportNeed): string | null {
  if (need === "ble") {
    if (p.webBluetooth) return null;
    return p.isIOS
      ? "Web Bluetooth is not available on iOS: every iOS browser uses WebKit, which does not implement it. " +
          "Bluefy or WebBLE (App Store) bundle their own BLE stack and can run this page."
      : "Web Bluetooth is not available in this browser. Use Chrome or Edge, on a desktop or Android, " +
          "over HTTPS or on localhost.";
  }
  if (!p.webSerial) {
    if (p.isIOS) {
      const route = p.webBluetooth
        ? "A sensor that also supports BLE can be reached that way instead."
        : "A sensor that also supports BLE can be reached with Bluefy or WebBLE (App Store).";
      return need === "classic"
        ? `Classic Bluetooth cannot be reached from iOS at all: iOS gives apps no Classic Bluetooth serial access. ${route} A sensor with only Classic Bluetooth cannot be used from iOS.`
        : `Web Serial is not available on iOS, so a wired port cannot be opened. ${route}`;
    }
    return need === "classic"
      ? "Web Serial is not available in this browser, so Classic Bluetooth cannot be used. Use Chrome or Edge on a desktop, or Chrome 138 or later on Android, over HTTPS or on localhost."
      : "Web Serial is not available in this browser, so a USB connection cannot be used. Use Chrome or Edge on a desktop, over HTTPS or on localhost.";
  }
  if (p.isAndroid) {
    if (need === "usb") {
      return (
        "Android Chrome exposes Web Serial for paired Bluetooth devices only, so a wired USB connection will " +
        "most likely find nothing. A sensor that supports Classic Bluetooth can be paired and reached that way instead."
      );
    }
    return (
      "Pair the sensor in Android Settings, Bluetooth, first: Android Chrome exposes Web Serial for paired " +
      "Bluetooth devices only. If a sensor that also has a BLE radio is paired and still missing, Android has " +
      "most likely bonded it over BLE rather than Classic Bluetooth. To fix it: disable the sensor's BLE radio, " +
      "unpair it on the phone, pair again from Bluetooth settings, then enable BLE again; the Classic bond survives."
    );
  }
  return null;
}

/** What to add to a failed Bluetooth Classic connection: the port picked may not be the sensor's. */
export const WRONG_CLASSIC_PORT_HINT =
  "The serial port picked did not answer as a Shimmer. The chooser lists every serial port, each paired " +
  "Bluetooth device's among them, so the right one can take a try: pick the port of this sensor's " +
  "pairing, keep it awake and in range, and pair it first if it is not.";

/** What to add to a USB connect that failed because the port was silent: a Shimmer3's dock lists two
 * USB serial ports with the same name (one FTDI chip, two channels), and only one speaks the dock
 * protocol. */
export const SILENT_DOCK_PORT_HINT =
  "That port did not answer the dock protocol. A Shimmer3's dock lists two USB serial ports with the same " +
  "name; the unit is on the other one (the second of the two on the machine tested), so try the other.";

/** Whether a failed USB connect was a silent port: the dock's first read went unanswered, as the library
 * words it ("no reply to READ MAIN_PROCESSOR MAC within 500 ms"). */
export function isSilentDockPort(message: string): boolean {
  return /no reply to READ MAIN_PROCESSOR MAC/i.test(message);
}

/** A battery reading as the Device panel shows it: volts and percent, or why not a percent. */
export function batteryText(b: Battery): string {
  const percent = b.percent < 0 ? "not a battery" : `${b.percent.toFixed(0)} %`;
  const charger =
    b.chargerStatus === 0x80
      ? ", charging"
      : b.chargerStatus === 0x40
        ? ", fully charged"
        : b.chargerStatus === 0xc0
          ? ", charger suspended"
          : "";
  return `${b.volts.toFixed(2)} V, ${percent}${charger}`;
}

/** What Apply says when it stopped part-way: the stored and the running configuration may now
 * disagree. The session holds the configuration it last read or wrote, not a fresh read, so the
 * person is told to connect again to read the sensor's own. `step` counts from 1. */
export function applyStoppedText(step: number, steps: number, why: string): string {
  return (
    `Apply stopped at step ${step} of ${steps}: ${why}. The sensor's stored and running configuration may ` +
    "disagree. Connect again to read the sensor's own; Revert shows what this page holds."
  );
}

/** The toast for a recording whose file stopped taking writes: rows were lost. */
export function recordingFailedText(name: string, why: string): string {
  return `Recording stopped: ${name} is INCOMPLETE (a write failed: ${why}). The rows after the failure were lost.`;
}

/** True when an SD result's message says the link was lost (the library words it that way). */
export const sdLinkLost = (message: string): boolean => /link (was lost|dropped)/i.test(message);

/**
 * What the app says when an SD download did not finish. The library's own message (which says the
 * link was lost, or the person aborted) is logged once where the event arrives; this is the line
 * that names the file and, for a lost link, the likely cause. The firmware drops the Bluetooth link
 * when a read of the SD card stalls, so a damaged card or file looks like a dropped link here.
 * `linkLost` is whether the session ended during the download.
 */
export function sdDownloadStoppedText(path: string, doneBytes: number, size: number, message: string, linkLost: boolean): string {
  const got = `${fmtBytes(doneBytes)} of ${fmtBytes(size)} held`;
  if (linkLost || sdLinkLost(message)) {
    return (
      `SD download stopped at ${path} (${got}): the link ended while reading it. If the unit dropped it, a damaged card or ` +
      "file can be the cause, as the firmware drops the Bluetooth link when a card read stalls. After the sensor " +
      "reconnects, Resume carries on from the bytes held; if it drops at the same place again, copy that file " +
      "off the card with a card reader."
    );
  }
  return `SD download stopped at ${path} (${got}): ${message}`;
}

/**
 * Why this sensor cannot transfer SD files over Bluetooth, from its hardware and firmware version
 * as it reported them, or null when it can. Each case has its own fix, so each its own sentence:
 * telling a Shimmer3's owner to update to Shimmer3R firmware sends them after a release that cannot
 * be installed on it. The wording is shimmer-capture-web's (its `sdTransferRefusal`); the rule is
 * the library's (`Protocol::sd_refusal`, src/logandstream/protocol.rs, which also refuses the commands itself:
 * only a Shimmer3R on LogAndStream v1.01.011 or later serves them), and a test keeps the two in step.
 * `fw` is null when the sensor did not report one.
 */
export function sdTransferRefusal(
  hardwareVersion: number | null | undefined,
  fw: { readonly major: number; readonly minor: number; readonly internal: number } | null | undefined,
): string | null {
  if (hardwareVersion === 3) {
    return "Wireless transfer of SD-logged files is only supported on Shimmer3R. Dock this Shimmer3 and import the card with Consensys instead.";
  }
  if (hardwareVersion == null) {
    return "The sensor did not report its hardware version, so this page cannot tell whether it serves SD file transfer. Only a Shimmer3R does, on LogAndStream v1.01.011 or later. Reconnect to ask again.";
  }
  if (hardwareVersion !== 10) {
    return `This sensor reports hardware version ${hardwareVersion}, and only a Shimmer3R serves SD file transfer.`;
  }
  if (fw == null) {
    return "The sensor did not report its firmware version, so this page cannot tell whether it transfers SD files intact. That needs LogAndStream v1.01.011 or later. Reconnect to ask again.";
  }
  const label = `LogAndStream v${fw.major}.${String(fw.minor).padStart(2, "0")}.${String(fw.internal).padStart(3, "0")}`;
  const code = fw.major * 1_000_000 + fw.minor * 1_000 + fw.internal;
  if (code < 1_001_009) return `${label} does not serve SD file transfer. It needs LogAndStream v1.01.011 or later.`;
  if (code < 1_001_011) {
    return `${label} cannot transfer SD files intact. It needs LogAndStream v1.01.011 or later: v1.01.009 and v1.01.010 corrupt every block they send.`;
  }
  return null;
}

// --- The configuration image (DEV-1542, row 23) -------------------------------------------------

/** The bytes in a hex view's row. */
export const HEX_COLUMNS = 16;

export interface HexByte {
  readonly at: number;
  /** Two lowercase digits. */
  readonly hex: string;
  /** Differs from the sensor's own image. */
  readonly changed: boolean;
  /** 0x00 or 0xFF: an unset byte, shown dim. */
  readonly blank: boolean;
  /** What a read from the device gave differs from the page's copy here (set only with that read). */
  readonly differs?: boolean;
}

export interface HexRow {
  /** The row's first offset, four upper-case hex digits. */
  readonly address: string;
  /** `HEX_COLUMNS` entries at most; a short last row has fewer. */
  readonly bytes: readonly HexByte[];
}

/** The configuration image as rows for a hex view, marking the bytes that differ from `device`'s. */
export function hexRows(image: Uint8Array, device: Uint8Array | null = null, read: Uint8Array | null = null): HexRow[] {
  const rows: HexRow[] = [];
  for (let offset = 0; offset < image.length; offset += HEX_COLUMNS) {
    const bytes: HexByte[] = [];
    for (let at = offset; at < Math.min(offset + HEX_COLUMNS, image.length); at++) {
      const b = image[at]!;
      const byte: HexByte = { at, hex: b.toString(16).padStart(2, "0"), changed: device !== null && device[at] !== b, blank: b === 0x00 || b === 0xff };
      bytes.push(read === null ? byte : { ...byte, differs: read[at] !== (device ?? image)[at] });
    }
    rows.push({ address: offset.toString(16).toUpperCase().padStart(4, "0"), bytes });
  }
  return rows;
}

/** `Shimmer3R_2F31_config_20261103_142501.bin`: as `recordingName`, for a configuration image. */
export function configurationImageName(identity: string | null | undefined, macAddress: string | null | undefined, ms: number): string {
  return recordingName(identity, macAddress, ms).replace(/_(\d{8}_\d{6})\.csv$/, "_config_$1.bin");
}

/** Why a file cannot be the working configuration image, or null if it can: a configuration is
 * the device's own length, and a file of another length is not one for this sensor. */
export function configurationImageProblem(fileBytes: number, deviceBytes: number): string | null {
  if (fileBytes === deviceBytes) return null;
  return `this file holds ${fileBytes} byte(s), and this sensor's configuration is ${deviceBytes}: it is not a configuration image for this sensor`;
}

// A docked unit's calibration file (C ABI 49): the unit gives its configuration and no
// calibrations over the dock, which are on its card, a calibration dump byte for byte. The page
// gives the file to the configuration under edit (`Configuration.applyCalibrationDump`).

/** The name a unit's firmware gives its calibration file on its card (C ABI 49): `calib_` and the
 * last four hex digits of its MAC, in `/Calibration` (or `/calibration`). Null with no MAC. */
export function cardCalibrationFileName(macAddress: string | null | undefined): string | null {
  const hex = (macAddress ?? "").replace(/[^0-9a-fA-F]/g, "").toUpperCase();
  return hex.length >= 4 ? `calib_${hex.slice(-4)}` : null;
}

/** Why a file given as a docked unit's calibration file is not named for it, or null if it is (or
 * the unit's MAC is not known): the page warns, and still gives it. */
export function cardCalibrationFileNameProblem(name: string, macAddress: string | null | undefined): string | null {
  const own = cardCalibrationFileName(macAddress);
  if (own === null || name.toLowerCase() === own.toLowerCase()) return null;
  return `${name} is not named for this unit (${own})`;
}

/** What the page says of a calibration file given to a docked configuration: the records it took,
 * or that the file is not this device's calibration dump and nothing was taken. */
export function cardCalibrationFileText(name: string, taken: number): string {
  return taken > 0
    ? `Calibration file ${name}: ${taken} records taken`
    : `Calibration file ${name} is not this device's calibration dump: nothing taken`;
}

export interface ReadBackVerdict {
  readonly tone: "ok" | "warn" | "err";
  readonly text: string;
  /** Offsets that read back differently, outside what the firmware rewrites. */
  readonly differing: readonly number[];
}

/** What a configuration write's read-back says: the bytes read back against the bytes written,
 * apart from those the firmware rewrites on purpose, which the library says
 * (`ShimmerSession.configRewrittenRanges`: the Bluetooth MAC and the SD configuration-file flag's
 * bit, C ABI 34). A different length is a failure. Given no ranges, every byte must match. */
export function readBackVerdict(
  written: ArrayLike<number>,
  readBack: ArrayLike<number>,
  rewritten: readonly RewrittenRange[],
): ReadBackVerdict {
  if (written.length !== readBack.length) {
    return { tone: "err", differing: [], text: `Not verified: the configuration read back is ${readBack.length} byte(s) and what was written is ${written.length}.` };
  }
  // The bits of byte `at` that must match: all, but the firmware's own.
  const compared = (at: number): number => {
    const run = rewritten.find((r) => at >= r.start && at < r.start + r.length);
    return run ? ~run.mask & 0xff : 0xff;
  };
  const differing: number[] = [];
  for (let i = 0; i < written.length; i++) if (((written[i]! ^ readBack[i]!) & compared(i)) !== 0) differing.push(i);
  if (differing.length === 0) {
    return {
      tone: "ok",
      differing,
      text: "Verified: the configuration read back matches what was written, apart from the bytes the firmware rewrites (the MAC address and the configuration-file flag).",
    };
  }
  const first = differing[0]!;
  return {
    tone: "err",
    differing,
    text:
      `${differing.length} byte${differing.length === 1 ? "" : "s"} read back differently from what was written ` +
      `(first at offset ${first}, 0x${first.toString(16).toUpperCase()}). The sensor may have corrected them, or the write may not have taken; read the configuration again to see its own.`,
  };
}

// --- A calibration file (DEV-1542, row 26) ------------------------------------------------------
//
// shimmer-capture-web saves the calibration dump's raw bytes as a `.bin`; the library hands those out
// since C ABI 34 (`ShimmerSession.calibrationDump`, `writeCalibrationDump`), and the page saves and
// loads that `.bin` too (below). This JSON file holds each calibration's offset, sensitivity and
// alignment, per sensor and range, as the card shows them. Loading it fills the card; only Write,
// which asks, reaches the sensor.

export const CALIBRATION_FILE_FORMAT = "shimmer-capture-calibration";

export interface CalibrationFileEntry {
  readonly sensorId: number;
  readonly range: number;
  /** As `Configuration.sensors` names it ("gyro"), for a person reading the file. */
  readonly sensor: string;
  readonly offset: readonly number[];
  readonly sensitivity: readonly number[];
  readonly alignment: readonly number[];
}

/** `Shimmer3R_2F31_calibration_20261126_142501.json`. */
export function calibrationFileName(identity: string | null | undefined, macAddress: string | null | undefined, ms: number): string {
  return recordingName(identity, macAddress, ms).replace(/_([0-9]{8}_[0-9]{6})[.]csv$/, "_calibration_$1.json");
}

/** The calibration file's text: the entries, with the sensor they came from and when. */
export function calibrationFileText(entries: readonly CalibrationFileEntry[], identity: string | null | undefined, savedMs: number): string {
  return (
    JSON.stringify(
      { format: CALIBRATION_FILE_FORMAT, version: 1, from: identity ?? null, savedAt: new Date(savedMs).toISOString(), calibrations: entries },
      null,
      2,
    ) + "\n"
  );
}

/** What a calibration file holds, or why it is not one. Every number is finite and every list the
 * length the library writes (3, 3 and 9); nothing else is checked here: the library refuses what it
 * cannot store when the person writes. */
export function parseCalibrationFile(text: string): { entries: CalibrationFileEntry[]; problem: string | null } {
  const bad = (problem: string) => ({ entries: [], problem });
  let doc: unknown;
  try {
    doc = JSON.parse(text);
  } catch {
    return bad("it is not a calibration file (not JSON; a calibration dump .bin is loaded as a dump)");
  }
  const d = doc as { format?: unknown; version?: unknown; calibrations?: unknown };
  if (d === null || typeof d !== "object" || d.format !== CALIBRATION_FILE_FORMAT) return bad("it is not a calibration file saved by this page");
  if (d.version !== 1) return bad(`it is version ${String(d.version)} of the calibration file, and this page reads version 1`);
  if (!Array.isArray(d.calibrations)) return bad("it holds no list of calibrations");
  const entries: CalibrationFileEntry[] = [];
  for (const [i, raw] of d.calibrations.entries()) {
    const e = raw as Record<string, unknown>;
    const numbers = (key: string, n: number): readonly number[] | null => {
      const v = e?.[key];
      return Array.isArray(v) && v.length === n && v.every((x) => typeof x === "number" && Number.isFinite(x)) ? (v as number[]) : null;
    };
    const offset = numbers("offset", 3);
    const sensitivity = numbers("sensitivity", 3);
    const alignment = numbers("alignment", 9);
    if (!Number.isInteger(e?.sensorId) || !Number.isInteger(e?.range) || !offset || !sensitivity || !alignment) {
      return bad(`calibration ${i + 1} is not a sensor, a range, 3 offsets, 3 sensitivities and 9 alignment values`);
    }
    entries.push({ sensorId: e.sensorId as number, range: e.range as number, sensor: typeof e.sensor === "string" ? e.sensor : "", offset, sensitivity, alignment });
  }
  return { entries, problem: null };
}

// --- The calibration dump as a `.bin` (DEV-1542, C ABI 34) --------------------------------------
//
// The raw bytes of the sensor's calibration dump, as shimmer-capture-web saves them: what
// `calibrationDump` hands out, written back whole by `writeCalibrationDump`. Loading one only holds
// its bytes on the page; Write dump, which asks as a write does, is the only way they reach the
// sensor.

/** The shortest and longest calibration dumps the library writes (`MIN_CALIB_DUMP_WRITE`..=`MAX_CALIB_DUMP_WRITE`). */
export const CALIBRATION_DUMP_MIN_BYTES = 10;
export const CALIBRATION_DUMP_MAX_BYTES = 1024;

/** `Shimmer3R_2F31_calibration_dump_20261126_142501.bin`: as `recordingName`, for a dump. */
export function calibrationDumpName(identity: string | null | undefined, macAddress: string | null | undefined, ms: number): string {
  return recordingName(identity, macAddress, ms).replace(/_(\d{8}_\d{6})\.csv$/, "_calibration_dump_$1.bin");
}

/** What a file chosen for Load is: by its name's extension (`.bin` a dump, `.json` the page's
 * calibration file), and by its first byte that is not white space (a brace) when the name says
 * neither. */
export function calibrationFileKind(name: string, bytes: Uint8Array): "json" | "dump" {
  const lower = name.toLowerCase();
  if (lower.endsWith(".bin")) return "dump";
  if (lower.endsWith(".json")) return "json";
  for (const b of bytes) {
    if (b === 0x20 || b === 0x09 || b === 0x0a || b === 0x0d) continue;
    return b === 0x7b ? "json" : "dump";
  }
  return "dump";
}

/** Why bytes cannot be a calibration dump, or null if they can: a dump holds its own length in its
 * first two bytes (not counting those two), and is between `CALIBRATION_DUMP_MIN_BYTES` and
 * `CALIBRATION_DUMP_MAX_BYTES` bytes. */
export function calibrationDumpProblem(bytes: Uint8Array): string | null {
  if (bytes.length === 0) return "it is empty";
  if (bytes.length < CALIBRATION_DUMP_MIN_BYTES) {
    return `it holds ${bytes.length} byte(s), too few for a calibration dump (minimum ${CALIBRATION_DUMP_MIN_BYTES})`;
  }
  if (bytes.length > CALIBRATION_DUMP_MAX_BYTES) {
    return `it holds ${bytes.length} byte(s), and a calibration dump is at most ${CALIBRATION_DUMP_MAX_BYTES}`;
  }
  const declared = bytes[0]! | (bytes[1]! << 8);
  if (declared + 2 !== bytes.length) {
    return `its first two bytes say ${declared + 2} byte(s) and it holds ${bytes.length}: it is not a calibration dump as the sensor holds one`;
  }
  return null;
}

// --- The stream clock line (DEV-1542, row 28's other half) --------------------------------------

/**
 * The line logged about a stream's time axis, from what the library says placed it
 * (`LogAndStreamProtocol.timeline`, with the session's `sensorClockTime` on): the sensor's own
 * real-time clock, read before the stream (exact to the tick on a Shimmer3R, to half the read's round
 * trip on a Shimmer3), or the host's clock at the first packet when no read was made. `timeline` is
 * null until the stream's first sample, or when the stream carries no RealTime channel (`hasClock`
 * false).
 */
export function streamClockText(timeline: Timeline | null, hasClock: boolean): string {
  if (!hasClock || timeline === null) return "stream clock: not anchored on the sensor's clock: the axis shows this host's clock";
  switch (timeline.source) {
    case TimelineSource.EXACT:
      return "stream clock: the sensor's own real-time clock, read before the stream and aligned to its packet counter (exact to the tick)";
    case TimelineSource.ESTIMATED:
      return `stream clock: the sensor's own real-time clock, read before the stream and taken forward (within ±${Math.round(timeline.uncertaintyMs)} ms)`;
    default:
      return "stream clock: this host's clock, set from the first packet received; each sample's own time is added to it, so it drifts from the host's by the sensor's clock error. The sensor's own real-world clock has not been read (Read the clock on the General tab)";
  }
}

// --- The configuration form (DEV-1542, row 21) --------------------------------------------------
//
// The rules are the library's (`Configuration.setSensorEnabled`'s conflicts, notes and defaults,
// `problems`, `applyFirmwareRules`); nothing here decides what may be turned on. This is layout:
// which sensors sit together, and which ExG mode is on.

export interface SensorGroup {
  readonly id: string;
  readonly title: string;
  readonly keys: readonly string[];
}

const SENSOR_GROUP_DEFS: readonly { id: string; title: string; keys: readonly string[] }[] = [
  { id: "inertial", title: "Inertial", keys: ["accel_ln", "accel_wr", "alt_accel", "gyro", "mag", "alt_mag"] },
  { id: "environment", title: "Environment and power", keys: ["pressure", "battery"] },
  { id: "bio", title: "Biophysical", keys: ["gsr", "ppg", "bridge_amp", "resistance_amp", "skin_temperature_probe"] },
  { id: "exg", title: "ExG", keys: ["ecg", "emg", "exg_test", "exg_respiration", "exg_three_unipolar", "exg_custom"] },
  { id: "external", title: "External ADC (expansion connector)", keys: ["ext_exp_adc_a7", "ext_exp_adc_a6", "ext_exp_adc_a15"] },
  { id: "internal", title: "Internal ADC", keys: ["int_exp_adc_a1", "int_exp_adc_a12", "int_exp_adc_a13", "int_exp_adc_a14"] },
];

/** The sensors each group lays out that this device does not offer (`Configuration.sensors` has not
 * got them), by group, for the form to show held with the library's reason
 * (`Configuration.sensorUnavailable`). A group none of whose sensors the device offers is still named,
 * so that a board without ExG shows its ExG sensors held. */
export function heldSensors(keys: readonly string[]): SensorGroup[] {
  const have = new Set(keys);
  return SENSOR_GROUP_DEFS.map((g) => ({ id: g.id, title: g.title, keys: g.keys.filter((k) => !have.has(k)) })).filter((g) => g.keys.length);
}

/** The settings a form shows as held, when the library says why (`Configuration.settingGate`), with the
 * names they would have. The event channel's, the audio ones and the TCXO. */
export const GATED_SETTINGS: readonly { readonly key: string; readonly name: string }[] = [
  { key: "button_mode", name: "Button mode" },
  { key: "log_triggers", name: "What else starts logging" },
  { key: "ttl_input", name: "Record TTL input" },
  { key: "audio_mode", name: "Audio recording" },
  { key: "sound_level", name: "Sound level" },
  { key: "tcxo", name: "TCXO" },
];

/** The device's sensors (`Configuration.sensors`) in groups, in the groups' order and each group's;
 * a sensor named in none lands in "Other sensors", so that none is ever left without a checkbox. A
 * group with none of the device's sensors is left out. */
export function sensorGroups(keys: readonly string[]): SensorGroup[] {
  const have = new Set(keys);
  const placed = new Set<string>();
  const groups: SensorGroup[] = [];
  for (const g of SENSOR_GROUP_DEFS) {
    const mine = g.keys.filter((k) => have.has(k));
    mine.forEach((k) => placed.add(k));
    if (mine.length) groups.push({ id: g.id, title: g.title, keys: mine });
  }
  const rest = keys.filter((k) => !placed.has(k));
  if (rest.length) groups.push({ id: "other", title: "Other sensors", keys: rest });
  return groups;
}

// --- The ExG card (DEV-1542, bindings/CAPTURE.md "The ExG card") --------------------------------
//
// Every rule is the library's (`exgModes`, `exgMode`, `setExgMode`, `sensorUnavailable`); this lays
// the card out: which modes it offers, what the chips hold, which ExG settings sit up front, and the
// two chips' register banks as hex and an edit of them.

/**
 * The ExG modes a unit may hold but the card does not offer to pick: they show only while held.
 * Custom alone: three unipolar inputs are offered, as Consensys's ECG/EMG tile offers them.
 */
export const EXG_HELD_ONLY: ReadonlySet<string> = new Set(["exg_custom"]);
/** The ExG settings the card shows up front; the rest are under Advanced. */
export const EXG_FRONT: readonly string[] = ["exg_gain", "exg_resolution"];

/** One choice of the card's mode: Off (`at` -1) or a mode of `exgModes` by its index. */
export interface ExgChoice {
  /** The mode's sensor key; "" for Off. */
  readonly key: string;
  readonly label: string;
  readonly at: number;
  readonly chosen: boolean;
}

/** Off and the board's modes, in their order; custom only while held. */
export function exgChoices(c: Configuration): ExgChoice[] {
  const current = c.exgMode;
  const all = [{ key: "", label: "Off", at: -1 }, ...c.exgModes.map((m, at) => ({ key: m.sensor, label: m.label, at }))];
  return all.filter((m) => !EXG_HELD_ONLY.has(m.key) || m.at === current).map((m) => ({ ...m, chosen: m.at === current }));
}

/** What the chips hold: the mode that is on, or Off. */
export function exgHolds(c: Configuration): { readonly sensor: string; readonly label: string } {
  const current = c.exgMode;
  const mode = current >= 0 ? c.exgModes[current] : undefined;
  return mode ? { sensor: mode.sensor, label: mode.label } : { sensor: "", label: "Off" };
}

/** The ExG modes the library holds on this board (respiration without its circuit), with why. */
export function exgHeldModes(c: Configuration): { readonly sensor: string; readonly why: string }[] {
  const modes = c.exgModes;
  const out: { sensor: string; why: string }[] = [];
  for (const k of c.sensors) {
    if (!(k === "ecg" || k === "emg" || k.startsWith("exg_")) || modes.some((m) => m.sensor === k)) continue;
    const why = c.sensorUnavailable(k);
    if (why) out.push({ sensor: k, why });
  }
  return out;
}

/** The library's ExG settings, as it lists them: the gain and resolution up front, the rest for
 * Advanced. */
export function exgSettings(c: Configuration): { readonly front: Setting[]; readonly advanced: Setting[] } {
  const all = c.settings.filter((st) => st.key.startsWith("exg_"));
  const front = EXG_FRONT.map((key) => all.find((st) => st.key === key)).filter((st): st is Setting => st !== undefined);
  return { front, advanced: all.filter((st) => !EXG_FRONT.includes(st.key)) };
}

/** The first configuration byte of chip `chip`'s (0 or 1) 10 register bytes: 10, then 20. */
const exgBankStart = (chip: number): number => 10 + chip * 10;

/** Chip `chip`'s 10 register bytes in the configuration (bytes 10-19, then 20-29), as hex. */
export function exgBankHex(bytes: Uint8Array, chip: number): string {
  return [...bytes.subarray(exgBankStart(chip), exgBankStart(chip) + 10)].map((b) => b.toString(16).padStart(2, "0")).join(" ");
}

/** 10 bytes from hex (spaces, commas or 0x prefixes between them); throws, saying what it takes,
 * for anything else. */
export function parseExgBank(text: string): number[] {
  const hex = text
    .replace(/0x/gi, "")
    .replace(/[\s,;:]+/g, " ")
    .trim()
    .split(" ")
    .filter(Boolean);
  if (hex.length !== 10 || hex.some((h) => !/^[0-9a-f]{1,2}$/i.test(h))) {
    throw new Error("10 bytes of hex, such as 02 a0 10 40 40 2d 00 00 02 03");
  }
  return hex.map((h) => parseInt(h, 16));
}

/**
 * Chip `chip`'s bank set from hex, in `edit` itself (`Configuration.setExgRegisters`): the card and
 * the sensors then show what the banks hold, and the edit keeps what it knows of the device it was
 * read from, which an edit made again from its own bytes loses. Throws for hex that is not 10
 * bytes, changing nothing.
 */
export function setExgBank(edit: Configuration, chip: number, text: string): void {
  if (chip !== 0 && chip !== 1) throw new Error(`no ExG chip ${chip + 1}`);
  edit.setExgRegisters(chip, parseExgBank(text));
}

// --- The Bluetooth module's label, the name record's platform, a module image and its refusal ---

/** The Bluetooth module as the Device panel shows it (bindings/CAPTURE.md, "What each device
 * shows"): the library's label for the text `readBluetoothModuleVersion` gave
 * (`protocol.bluetoothModuleLabel`, C ABI 48), or "not reported" for a module that gave none. */
export function bluetoothModuleShown(label: string | null): string {
  return label ?? "not reported";
}

/** What the event log says of the module once read: its label, then the module's own text in
 * brackets, left out where the module gave none or the label is that text. */
export function bluetoothModuleLogLine(label: string | null, text: string): string {
  const own = text.trim();
  return label === null || own === "" || own === label ? `Bluetooth module: ${bluetoothModuleShown(label)}` : `Bluetooth module: ${label} (${own})`;
}

/** The platform that wrote a name record, as the Names card shows it (`protocol.namesPlatform`,
 * C ABI 47): "Shimmer3", "Shimmer3R", "Shimmer4 SDK" or "unknown"; null before a record is read. */
export function namePlatformName(platform: number | null): string | null {
  if (platform === null) return null;
  if (platform === NamePlatform.SHIMMER3) return "Shimmer3";
  if (platform === NamePlatform.SHIMMER3R) return "Shimmer3R";
  if (platform === NamePlatform.SHIMMER4_SDK) return "Shimmer4 SDK";
  return "unknown";
}

/** A module image once chosen: its name, its size and its CRC-32 in eight hex digits
 * (`if820Crc32`, C ABI 47), to check against the CRC the image's source gives. */
export function moduleImageLine(name: string, size: number, crc32: number): string {
  return `${name}, ${fmtBytes(size)}, CRC-32 ${(crc32 >>> 0).toString(16).padStart(8, "0")}`;
}

/** Why a module may not be updated, as the card shows it: the library's words
 * (`protocol.if820Unsupported`), ending ": update the firmware first" where a firmware update
 * would allow it (`protocol.if820UnsupportedReason`, C ABI 47: not LogAndStream, or too old). */
export function moduleRefusalLine(why: string, reason: number): string {
  const mended = reason === If820Unsupported.NOT_LOGANDSTREAM || reason === If820Unsupported.FIRMWARE_TOO_OLD;
  return mended ? `${why}: update the firmware first` : why;
}

// --- The unit's identity over USB, its calibration from the configuration image, the read of it ---

/** What Capture shows of a unit connected over USB (the dock protocol), each part read on its own. */
export interface UsbIdentity {
  /** The Shimmer's name, from its configuration ("Shimmer_5A9A"); null if it holds none. */
  readonly name: string | null;
  /** The Bluetooth module's version text; null if it was not read. */
  readonly bluetooth: string | null;
  /** The module as the Device panel shows it (`bluetoothModuleShown`); null if it was not read. */
  readonly bluetoothLabel: string | null;
  /** The battery as the Device panel shows it (`batteryText`); null if it was not read. */
  readonly battery: string | null;
  /** What did not read, each as "what: why". Never a failed connection. */
  readonly problems: string[];
}

/** Reads, over USB, what the Bluetooth connection gives the Device panel: the module's version and
 * the battery, and the name the configuration holds. Each read is its own: one that fails is one
 * of `problems`. Writes nothing to the unit. */
export async function readUsbIdentity(s: DockSession): Promise<UsbIdentity> {
  const problems: string[] = [];
  const attempt = async <T>(what: string, read: () => Promise<T> | T): Promise<T | null> => {
    try {
      return await read();
    } catch (e) {
      problems.push(`${what}: ${e instanceof Error ? e.message : String(e)}`);
      return null;
    }
  };
  const name = await attempt("name", () => {
    const c = s.editConfiguration();
    if (!c) return null;
    try {
      return c.getText("device_name").trim() || null;
    } finally {
      c.close();
    }
  });
  const bluetooth = await attempt("Bluetooth module", async () => (await s.readBluetoothModuleVersion()).trim() || "not reported");
  const bluetoothLabel = bluetooth === null ? null : bluetoothModuleShown(bluetooth === "not reported" ? null : s.protocol.bluetoothModuleLabel(bluetooth));
  const battery = await attempt("battery", async () => batteryText(await s.readBattery()));
  return { name, bluetooth, bluetoothLabel, battery, problems };
}

/** What the Calibration tab says over USB, where the dock protocol has no calibration dump. */
export const INFOMEM_CALIBRATION_NOTE =
  "This link has no calibration-dump commands, so the values below come from the CONFIGURATION IMAGE (InfoMem) instead - one block per sensor, for the range configured right now, with no calibration date; other ranges show the sensor's defaults. They are shown read-only: the configuration image belongs to the Configure tab, which holds its own unsaved edits, and two writers on one image would silently drop whichever change lost. Connect over Bluetooth to change calibration.";

/** What a read of the configuration from the device found, against the copy the page holds. */
export interface ConfigurationReadVerdict {
  readonly tone: "ok" | "warn" | "err";
  /** The offsets of the bytes that differ. */
  readonly differ: number[];
  readonly text: string;
}

/** Compares `read`, the configuration read from the device now, with `held`, the copy the page held
 * before the read (the library has replaced it, and the page takes its edit from the new one), and
 * says which bytes differ. */
export function configurationReadVerdict(held: Uint8Array, read: Uint8Array): ConfigurationReadVerdict {
  const head = "Read from the device:";
  if (read.length !== held.length) {
    return { tone: "err", differ: [], text: `${head} read ${read.length} bytes, this page held ${held.length}; not compared.` };
  }
  const differ: number[] = [];
  for (let i = 0; i < held.length; i++) if (held[i] !== read[i]) differ.push(i);
  if (differ.length === 0) return { tone: "ok", differ, text: `${head} all ${held.length} bytes are what this page held.` };
  const shown = differ.slice(0, 8).join(", ");
  const more = differ.length > 8 ? ` and ${differ.length - 8} more` : "";
  const n = differ.length === 1 ? "1 byte differs" : `${differ.length} bytes differ`;
  return { tone: "warn", differ, text: `${head} ${n} from what this page held (at ${shown}${more}); the page now holds the device's.` };
}
