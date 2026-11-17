/**
 * What Shimmer Capture computes and writes, apart from how it shows it (bindings/CAPTURE.md): a
 * stream's figures, the recording's file name, columns and rows, the data-rate test's steady rate,
 * the factory test's verdict, the clock-drift fit, the SD download's import stamp and check and
 * the files written beside a data file that go with it, the event markers and audio view's state
 * (its list, its markers on the plot, its CSV and the files it opens), and what Write does before a
 * configuration goes out. The package's `/capture`, with no platform in it, so that the web's
 * Capture page and React Native's compute and write the same.
 */

import type { Configuration } from "./configuration.ts";
import type { FileRecord } from "./fileRecords.ts";
import type { LogAndStream } from "./library.ts";
import type { LogAndStreamProtocol } from "./protocol.ts";
import type { ConfigurationResult, ShimmerSession } from "./session.ts";
import {
  EventType,
  FactoryTestOutcome,
  FactoryTestVerdict,
  Format,
  State,
  type Channel,
  type DataRate,
  type Event,
  type EventRecord,
  type FactoryTestResult,
  type SdEntry,
  type SdResult,
} from "./types.ts";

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

  constructor(channels: readonly Channel[], rateHz: number, nowMs: number) {
    const find = (name: string): number => channels.findIndex((c) => c.name === name && c.format === Format.CALIBRATED);
    const unixAt = find("System_Timestamp_Plot");
    this.deviceAt = find("Timestamp");
    this.xAt = unixAt >= 0 ? unixAt : this.deviceAt;
    this.xIsUnix = unixAt >= 0;
    this.receivedAt = find("Packet_Reception_Rate_Trial");
    this.periodMs = 1000 / rateHz;
    this.startedMs = nowMs;
    this.rate = { at: nowMs, samples: 0, hz: NaN };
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
  readonly columns: readonly { readonly i: number; readonly header: string; readonly units: string }[];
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

/** One sample's line, at this host's wall-clock time. */
export function recordingRow(r: RecordingColumns, values: ArrayLike<number>, hostMs: number): string {
  return csvLine([hostMs, r.ticks >= 0 ? values[r.ticks] : "", ...r.columns.map((c) => values[c.i])]);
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
export function keepsRawAudio(lib: LogAndStream, c: Configuration): boolean {
  return c.settings.some((s) => s.key === "audio_mode") && lib.audioModeRecordsSpeech(c.get("audio_mode"));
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
  lib: LogAndStream,
  session: ShimmerSession,
  edit: Configuration,
  confirmSpeech: (question: string) => boolean | Promise<boolean>,
  onChecked?: (corrected: number) => void,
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

/** An event file's record (a `LogAndStream.parseEventFile` record after its header) as the device
 * sends one live. */
export function eventRecordOf(fields: FileRecord): EventRecord {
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
  readonly records: readonly FileRecord[];
}

/** Reads a file whole by the library's parser for what its name says it is: an event file
 * (`parseEventFile`), a WAV (`parseAudioWavHeader`, with its length) or a fingerprint file
 * (`parseAudioFingerprintFile`). */
export function readOpenedFile(lib: LogAndStream, name: string, bytes: Uint8Array): OpenedFile {
  const kind = openedKind(name);
  const read =
    kind === "WAV" ? lib.parseAudioWavHeader(bytes, bytes.length)
    : kind === "fingerprint file" ? lib.parseAudioFingerprintFile(bytes)
    : lib.parseEventFile(bytes);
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
  openFile(lib: LogAndStream, name: string, bytes: Uint8Array): OpenedFile {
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
        this.audio = e.audioSupport.supported;
        return true;
      case EventType.EVENT_STREAM_RESULT:
        this.eventChannel = session.eventChannel;
        this.streamResult = e.message;
        if (e.eventStream.complete) {
          this.streaming = e.eventStream.enabled;
          if (e.eventStream.enabled) this.markers.opened();
        }
        return true;
      case EventType.EVENT_RECORD:
        this.markers.add(e.record);
        this.plot.add(e.record);
        return true;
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
export function sdUnverified(lib: LogAndStream, bytes: Uint8Array, size: number): string | null {
  if (bytes.length !== size) return `${bytes.length} bytes where the card has ${size}`;
  const reader = lib.sdDataFile();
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
 * place in `LogAndStream.sdCompanionKinds`: the event file where it said it has the event channel,
 * the WAV and the fingerprint file where it said it records audio; not asked, none. */
export function sdCompanionKindsOf(lib: LogAndStream, has: { readonly eventChannel: boolean | null; readonly audio: boolean | null }): number[] {
  const said: Readonly<Record<string, boolean | null>> = { events: has.eventChannel, audio: has.audio };
  return lib.sdCompanionKinds.flatMap((k, i) => (said[k.name] === true ? [i] : []));
}

/** The roots a delete may leave a folder empty in, and take it: `data`, and each kind's the device
 * has. The firmware deletes nothing else. */
export const sdDeletableRoots = (lib: LogAndStream, kinds: readonly number[]): string[] => [
  "data",
  ...kinds.map((k) => lib.sdCompanionKinds[k]!.name),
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
  /** The kind's place in `LogAndStream.sdCompanionKinds`. */
  readonly kind: number;
  /** The folder listed: the session's under the kind's root. */
  readonly path: string;
  readonly entries: readonly SdEntry[] | null;
  readonly refusal: string | null;
}

/** A listing's statuses that mean the card has no such folder: FatFs FR_NO_FILE and FR_NO_PATH. */
export const SD_NOT_FOUND: readonly number[] = [4, 5];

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
  lib: LogAndStream,
  protocol: Pick<LogAndStreamProtocol, "sdCompanionPath" | "sdDataPathForCompanion">,
  files: readonly SdFile[],
  listings: readonly SdCompanionListing[],
  consensys: boolean,
): { files: SdFile[]; left: number } {
  const kinds = lib.sdCompanionKinds;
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
export function sdCompanionUnverified(lib: LogAndStream, path: string, bytes: Uint8Array, size: number): string | null {
  if (bytes.length !== size) return `${bytes.length} bytes where the card has ${size}`;
  return readOpenedFile(lib, path, bytes).refusal;
}
