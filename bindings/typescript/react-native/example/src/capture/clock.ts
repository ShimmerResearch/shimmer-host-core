/**
 * The device's clock against this host's (bindings/CAPTURE.md): one reading, and the drift measured
 * over many, fitted by least squares (the binding's driftSlope).
 */

import { driftSlope } from '@shimmerresearch/logandstream/capture';

/** The device's clock read once, with this host's at the middle of the round trip. */
export interface ClockReading {
  /** The device's clock, in ms since the Unix epoch (UTC). */
  readonly deviceMs: number;
  /** This host's, at the middle of the round trip. */
  readonly hostMs: number;
  readonly roundTripMs: number;
  /** The device's clock less this host's. */
  readonly offsetMs: number;
}

export function clockReading(deviceMs: number, sentMs: number, backMs: number): ClockReading {
  const hostMs = (sentMs + backMs) / 2;
  return { deviceMs, hostMs, roundTripMs: backMs - sentMs, offsetMs: deviceMs - hostMs };
}

/** How fast the device's clock runs against this host's. A step in this host's own clock (NTP
 * setting it), seen as its wall clock moving against its monotonic one by more than a second,
 * starts a new fit. */
export class ClockDrift {
  readonly startedAt = Date.now();
  readonly samples: { reading: ClockReading; fit: number }[] = [];
  fit = 0;
  private base: number | null = null;

  /** Adds a reading; `wallMinusMonotonicMs` is this host's wall clock less its monotonic one now.
   * The step, if the wall clock was set. */
  add(reading: ClockReading, wallMinusMonotonicMs: number): number | null {
    let step: number | null = null;
    if (this.base !== null && Math.abs(wallMinusMonotonicMs - this.base) > 1000) {
      step = wallMinusMonotonicMs - this.base;
      this.fit++;
    }
    this.base = wallMinusMonotonicMs;
    this.samples.push({ reading, fit: this.fit });
    return step;
  }

  /** The samples of the fit under way. */
  get current(): ClockReading[] {
    return this.samples.filter((s) => s.fit === this.fit).map((s) => s.reading);
  }

  /** The slope of offset against this host's time, a fraction (1e-6 is 1 ppm); NaN under 3. */
  get slope(): number {
    return driftSlope(this.current);
  }

  /** How long the fit under way spans, in ms. */
  get spanMs(): number {
    const c = this.current;
    return c.length > 1 ? c[c.length - 1]!.hostMs - c[0]!.hostMs : 0;
  }

  /** A row of names, then a row per sample, as every app saves it. */
  csv(): string {
    const lines = ['host_ms,device_ms,round_trip_ms,offset_ms,fit'];
    for (const { reading: r, fit } of this.samples) lines.push([r.hostMs, r.deviceMs, r.roundTripMs, r.offsetMs, fit + 1].join(','));
    return `${lines.join('\n')}\n`;
  }
}

/** A clock difference: "+1.234 s", or past a minute "-31 d 14:16:14.931". */
export function clockDifference(ms: number): string {
  const sign = ms >= 0 ? '+' : '-';
  const a = Math.abs(ms) / 1000;
  if (a < 60) return `${sign}${a.toFixed(3)} s`;
  const d = Math.floor(a / 86400);
  const h = Math.floor((a % 86400) / 3600);
  const m = Math.floor((a % 3600) / 60);
  const s = (a % 60).toFixed(3).padStart(6, '0');
  return `${sign}${d ? `${d} d ` : ''}${h}:${String(m).padStart(2, '0')}:${s}`;
}

/** A time in this host's local time, to the millisecond. */
export function localTime(ms: number): string {
  const d = new Date(ms);
  return `${d.toLocaleString()}.${String(d.getMilliseconds()).padStart(3, '0')}`;
}
