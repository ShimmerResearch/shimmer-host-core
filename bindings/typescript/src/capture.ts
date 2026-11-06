/**
 * What Shimmer Capture computes and writes, apart from how it shows it (bindings/CAPTURE.md): a
 * stream's figures, the recording's file name, columns and rows, the data-rate test's steady rate,
 * the factory test's verdict, the clock-drift fit, and the SD download's import stamp and check. The
 * package's `/capture`, with no platform in it, so that the web's Capture page and React Native's
 * compute and write the same.
 */

import type { LogAndStream } from "./library.ts";
import { FactoryTestOutcome, FactoryTestVerdict, Format, type Channel, type DataRate, type FactoryTestResult } from "./types.ts";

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
  private readonly accelAt: readonly number[];
  private readonly periodMs: number;
  private lastDeviceMs = NaN;
  private lastArrivedMs = NaN;
  private readonly deviceSteps: number[] = [];
  private accelTotal = 0;
  private accelSamples = 0;
  longestSilenceMs = 0;
  private rate: { at: number; samples: number; hz: number };

  constructor(channels: readonly Channel[], rateHz: number, nowMs: number) {
    const find = (name: string): number => channels.findIndex((c) => c.name === name && c.format === Format.CALIBRATED);
    const unixAt = find("System_Timestamp_Plot");
    this.deviceAt = find("Timestamp");
    const accel = (prefix: string): number[] => ["X", "Y", "Z"].map((axis) => find(`${prefix}_${axis}`));
    this.accelAt = [accel("Accel_LN"), accel("Accel_WR"), accel("Accel_HighG")].find((v) => v.every((i) => i >= 0)) ?? [];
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
    if (Number.isFinite(this.lastArrivedMs)) this.longestSilenceMs = Math.max(this.longestSilenceMs, nowMs - this.lastArrivedMs);
    this.lastArrivedMs = nowMs;
    if (this.receivedAt >= 0) this.received = values[this.receivedAt]!;
    if (this.deviceAt >= 0) {
      const t = values[this.deviceAt]!;
      const step = t - this.lastDeviceMs;
      if (step > 0) this.deviceSteps.push(step);
      if (step > this.periodMs * 1.5) {
        const missing = Math.round(step / this.periodMs) - 1;
        this.missing += missing;
        // Kept to the first 100: enough to see the pattern, bounded on a bad link.
        if (this.gaps.length < 100) this.gaps.push({ atMs: nowMs, afterSample: this.samples - 1, missing });
      }
      this.lastDeviceMs = t;
    }
    if (this.accelAt.length === 3) {
      const x = values[this.accelAt[0]!]!;
      const y = values[this.accelAt[1]!]!;
      const z = values[this.accelAt[2]!]!;
      this.accelTotal += Math.sqrt(x * x + y * y + z * z);
      this.accelSamples++;
    }
  }

  /** HIL figures measured from the device timeline and host arrivals. */
  get hil(): { measuredHz: number; longestSilenceMs: number; accelMs2: number | null } {
    const steps = [...this.deviceSteps].sort((a, b) => a - b);
    const middle = Math.floor(steps.length / 2);
    const median = steps.length ? (steps.length % 2 ? steps[middle]! : (steps[middle - 1]! + steps[middle]!) / 2) : NaN;
    return {
      measuredHz: 1000 / median,
      longestSilenceMs: this.longestSilenceMs,
      accelMs2: this.accelSamples ? this.accelTotal / this.accelSamples : null,
    };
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
