/**
 * What Shimmer Capture computes and writes, apart from how it shows it (bindings/CAPTURE.md): a
 * stream's figures, the recording's file name, columns and rows, the data-rate test's steady rate,
 * the factory test's verdict, the clock-drift fit, the SD download's import stamp and check, the
 * event markers and audio view's state, and what Write does before a configuration goes out. The
 * package's `/capture`, with no platform in it, so that the web's Capture page and React Native's
 * compute and write the same.
 */

import type { Configuration } from "./configuration.ts";
import type { LogAndStream } from "./library.ts";
import type { ConfigurationResult, ShimmerSession } from "./session.ts";
import {
  EventType,
  FactoryTestOutcome,
  FactoryTestVerdict,
  Format,
  type Channel,
  type DataRate,
  type Event,
  type EventRecord,
  type FactoryTestResult,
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

/** The event markers a device sends once they are turned on, as the view lists them: the newest
 * first, at most the last 200, and how many records the link lost, by the gaps in their sequence
 * numbers, which are 16 bits: 0 follows 65535 with nothing lost. */
export class EventMarkers {
  static readonly KEPT = 200;
  /** The markers kept, the newest first. */
  readonly list: Marker[] = [];
  /** Records the link lost, since the markers were last turned on or the list was last cleared. */
  lost = 0;
  /** The sequence number the next record has if none is lost; null before it is known. */
  private next: number | null = null;

  /** The markers were turned on: the link numbers its records from 0 again. */
  opened(): void {
    this.next = 0;
    this.lost = 0;
  }

  /** A record, as it arrives. */
  add(record: EventRecord): void {
    if (this.next !== null) this.lost += (((record.seq - this.next) % SEQUENCE_NUMBERS) + SEQUENCE_NUMBERS) % SEQUENCE_NUMBERS;
    this.next = (record.seq + 1) % SEQUENCE_NUMBERS;
    this.list.unshift({ seq: record.seq, seconds: record.ticks / TICKS_PER_SECOND, text: record.message });
    if (this.list.length > EventMarkers.KEPT) this.list.length = EventMarkers.KEPT;
  }

  /** Empties the list, and the count of records lost. */
  clear(): void {
    this.list.length = 0;
    this.lost = 0;
  }
}

/**
 * The event markers and audio view's state for one device (bindings/CAPTURE.md): what the two probes
 * said, the markers' result and list, and the two statuses, each in the library's words. It hears
 * the session's events; the commands are the session's own (`setEventStream`,
 * `readEventChannelStatus`, `readAudioStatus`), each from READY and only where its probe said yes
 * (`eventsBlocked`, `audioBlocked`).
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

  /** Why the event markers cannot be turned on or off, nor the event status read; null where the
   * firmware said it has them. */
  get eventsBlocked(): string | null {
    return this.eventChannel === true ? null : this.eventChannel === false ? "this firmware has no event markers" : "the firmware has not been asked whether it has event markers";
  }

  /** Why the audio status cannot be read; null where the firmware said it records audio. */
  get audioBlocked(): string | null {
    return this.audio === true ? null : this.audio === false ? "this firmware does not record audio" : "the firmware has not been asked whether it records audio";
  }

  /** One of the session's events; true if it was one of the view's, which then shows something new. */
  onEvent(e: Event, session: Pick<ShimmerSession, "eventChannel">): boolean {
    switch (e.type) {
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
