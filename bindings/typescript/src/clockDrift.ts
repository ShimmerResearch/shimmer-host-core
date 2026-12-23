/**
 * The clock drift (C ABI 50): how fast a device's clock runs against this host's, measured over a
 * live link, as the library fits it. A host reads the device's clock every so often and gives each
 * reading to a `ClockDriftMonitor`, with its own wall clock at the middle of the read's round trip
 * and its monotonic clock. The fit is the least-squares slope of (device less host) against the
 * host's time, in ppm. Two things would spoil it, and `add` says which a reading showed:
 *
 * - the host's wall clock was set (NTP), seen as the wall clock and the monotonic one disagreeing
 *   about the time since the last reading: the series starts again from that reading;
 * - the device's clock stepped: it is counted, and the reading stays in the series.
 *
 * A host that writes the device's clock calls `rebaseline`. No I/O and no timers, as everywhere in
 * the core.
 *
 *     const drift = new ClockDriftMonitor(lib);
 *     const sent = Date.now();
 *     const deviceS = await readDeviceClock();          // the host's: seconds since the Unix epoch
 *     const back = Date.now();
 *     const event = drift.add((sent + back) / 2000, deviceS, back - sent, performance.now());
 *     if (event.kind === ClockDriftEventKind.HOST_STEP) {
 *       // this host's clock was set by event.stepS
 *     }
 *     drift.ppm;                                        // null until two readings
 *     drift.close();
 */

import {
  CLOCK_DRIFT_DEVICE_STEP,
  CLOCK_DRIFT_HOST_STEP,
  CLOCK_DRIFT_READING,
  check,
  type Core,
  type Handle,
} from "./core.ts";
import type { HostCore } from "./library.ts";

/** What a reading showed when it was added (the C ABI's SHIMMER_CLOCK_DRIFT_*). */
export const ClockDriftEventKind = {
  /** One more reading in the series. */
  READING: CLOCK_DRIFT_READING,
  /** This host's wall clock was set: the series starts again from this reading. */
  HOST_STEP: CLOCK_DRIFT_HOST_STEP,
  /** The device's clock stepped. The reading is in the series. */
  DEVICE_STEP: CLOCK_DRIFT_DEVICE_STEP,
} as const;
export type ClockDriftEventKind = (typeof ClockDriftEventKind)[keyof typeof ClockDriftEventKind];

/** What `ClockDriftMonitor.add` found. */
export interface ClockDriftEvent {
  readonly kind: ClockDriftEventKind;
  /** How far the host's clock was set (HOST_STEP) or the device's stepped (DEVICE_STEP), in
   * seconds; 0 for a READING. */
  readonly stepS: number;
}

/** The device's clock read once. */
export interface ClockDriftReading {
  /** This host's wall clock at the middle of the read's round trip, in seconds since the Unix epoch. */
  readonly hostS: number;
  /** The device's clock as read, in seconds since the Unix epoch. */
  readonly deviceS: number;
  /** The read's round trip, in milliseconds. */
  readonly roundTripMs: number;
  /** This host's monotonic clock at the read, in milliseconds. */
  readonly monotonicMs: number;
  /** The device's clock less this host's, in seconds. */
  readonly offsetS: number;
}

const KINDS: ReadonlySet<number> = new Set(Object.values(ClockDriftEventKind));

/** A name or a value as the library takes it: text, and no NUL, which would end it early. */
const text = (value: string | number): string => String(value).replace(/\0/g, " ");

/**
 * The readings of one measurement, and what they show (C ABI 50, `clock_drift_*`). The host owns
 * the timer, the read and both of its clocks. Close it when done.
 */
export class ClockDriftMonitor {
  private readonly core: Core;
  private m: Handle;

  /** With no thresholds, the library's: an offset that jumps by more than 1 s is the device's clock
   * stepping, and this host's wall and monotonic clocks disagreeing by more than 0.5 s is its clock
   * being set. Give both to set them, in seconds; a RangeError for one alone. */
  constructor(lib: HostCore, thresholds: { deviceStepS?: number; hostStepS?: number } = {}) {
    const core = lib.core;
    this.core = core;
    const { deviceStepS, hostStepS } = thresholds;
    if (deviceStepS === undefined && hostStepS === undefined) {
      this.m = core.clockDriftNew();
    } else if (deviceStepS === undefined || hostStepS === undefined) {
      throw new RangeError("give both thresholds, or neither");
    } else {
      this.m = core.clockDriftNewWithThresholds(deviceStepS, hostStepS);
    }
    if (!this.m) throw new Error("the shimmer-host-core library could not make a clock-drift monitor");
  }

  /** Adds a reading: this host's wall clock at the middle of the read's round trip and the device's
   * clock, both in seconds since the Unix epoch; the round trip in ms; and this host's monotonic
   * clock in ms. Returns what the reading showed. */
  add(hostS: number, deviceS: number, roundTripMs: number, monotonicMs: number): ClockDriftEvent {
    const m = this.handle();
    const kind = this.core.clockDriftAdd(m, hostS, deviceS, roundTripMs, monotonicMs);
    check(kind, "ClockDriftMonitor");
    if (!KINDS.has(kind)) throw new Error(`unknown clock-drift event ${kind} from the shimmer-host-core library`);
    return { kind: kind as ClockDriftEventKind, stepS: this.core.clockDriftLastStepS(m) };
  }

  /** Drops the readings and keeps the step counts. For when the device's clock is written: the
   * write moves the offset, so the fit must not run across it. */
  rebaseline(): void {
    check(this.core.clockDriftRebaseline(this.handle()), "ClockDriftMonitor");
  }

  /** Drops the readings and both step counts: a new measurement. */
  reset(): void {
    check(this.core.clockDriftReset(this.handle()), "ClockDriftMonitor");
  }

  /** The drift in ppm, positive for a device that runs fast; null until the series has two readings
   * at different times. */
  get ppm(): number | null {
    const ppm = this.core.clockDriftPpm(this.handle());
    return Number.isNaN(ppm) ? null : ppm;
  }

  /** How long the series under way spans, in minutes; 0 with fewer than two readings. */
  get elapsedMinutes(): number {
    return this.core.clockDriftElapsedMinutes(this.handle());
  }

  /** How many times the device's clock stepped, over the whole measurement. */
  get deviceSteps(): number {
    return this.core.clockDriftDeviceSteps(this.handle());
  }

  /** How many times this host's clock was set, over the whole measurement. */
  get hostSteps(): number {
    return this.core.clockDriftHostSteps(this.handle());
  }

  /** The readings of the series under way, oldest first. */
  get readings(): ClockDriftReading[] {
    const core = this.core;
    const m = this.handle();
    const out: ClockDriftReading[] = [];
    const count = core.clockDriftReadingCount(m);
    for (let i = 0; i < count; i++) {
      const [hostS, deviceS, roundTripMs, monotonicMs, offsetS] = core.clockDriftReading(m, i);
      if (
        hostS === undefined ||
        deviceS === undefined ||
        roundTripMs === undefined ||
        monotonicMs === undefined ||
        offsetS === undefined
      ) {
        throw new Error("the shimmer-host-core library gave fewer than 5 values for a clock-drift reading");
      }
      out.push({ hostS, deviceS, roundTripMs, monotonicMs, offsetS });
    }
    return out;
  }

  /** The series under way as the rows of a CSV file, without line endings. `metadata` comes first,
   * a `# name: value` row each in its order, so that a saved file says what it came from; a value's
   * line breaks become one space. Then the names
   * (`host_iso,host_unix_s,device_unix_s,offset_s,rtt_ms,perf_monotonic_s`), then a row per
   * reading. */
  csvRows(metadata: Record<string, string | number> = {}): string[] {
    const core = this.core;
    const m = this.handle();
    const rows: string[] = [];
    for (const [name, value] of Object.entries(metadata)) {
      const row = core.clockDriftCsvMetadataRow(m, text(name), text(value));
      if (row === null) throw new Error("the shimmer-host-core library gave no row for a clock-drift CSV's metadata");
      rows.push(row);
    }
    for (let index = 0; ; index++) {
      const row = core.clockDriftCsvRow(m, index);
      if (row === null) return rows;
      rows.push(row);
    }
  }

  /** Frees the core's monitor. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.m) {
      this.core.clockDriftFree(this.m);
      this.m = 0;
    }
  }

  private handle(): Handle {
    if (!this.m) throw new Error("this ClockDriftMonitor is closed");
    return this.m;
  }
}
