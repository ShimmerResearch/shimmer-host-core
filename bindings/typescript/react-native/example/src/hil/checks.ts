/**
 * The checks on a stream, ported from the Python HIL's (hil/checks.py) with its limits: loss and
 * rate by the unit's own timestamps, so that a loss is a gap in its sequence rather than the
 * phone's scheduling; silence on the link; the accel of a unit lying still; and, for the long
 * stream, the library's unwrap of the 3-byte counter. Plain arithmetic, tested offline
 * (../../../test/hil.test.ts).
 */

export const TICKS_HZ = 32768;
export const TIMESTAMP_BITS = 24;
export const GRAVITY_MS2 = 9.81;
const WRAP = 2 ** TIMESTAMP_BITS;

/** What a stream delivered: every sample's device timestamp (raw ticks), when each arrived
 * (monotonic seconds), the calibrated accel where the configuration has one, and the library's
 * calibrated timestamp (ms), its own unwrap of the ticks. */
export interface Stream {
  rateHz: number;
  ticks: number[];
  arrived: number[];
  accel: [number, number, number][];
  calibratedMs: number[];
}

export const newStream = (rateHz: number): Stream => ({ rateHz, ticks: [], arrived: [], accel: [], calibratedMs: [] });

/** The rate a unit samples at: on a Shimmer3R an odd divider samples one tick early, every
 * 2 x floor(divider / 2) ticks (DEV-1238). */
export function effectiveRateHz(platform: string, rateHz: number): number {
  const divider = Math.round(TICKS_HZ / rateHz);
  if (platform === 'shimmer3r' && divider % 2 === 1) return TICKS_HZ / (2 * Math.floor(divider / 2));
  return TICKS_HZ / divider;
}

export interface Figures {
  samples: number;
  missing: number;
  repeated: number;
  expectedHz: number;
  measuredHz: number;
  longestSilenceS: number;
  accelMs2: number | null;
}

export function lossPercent(f: Figures): number {
  const total = f.samples + f.missing;
  return total ? (100 * f.missing) / total : 0;
}

export function summary(f: Figures): string {
  const accel = f.accelMs2 !== null ? `, accel ${f.accelMs2.toFixed(2)} m/s^2` : '';
  return (
    `${f.samples} samples, ${f.missing} missing (${lossPercent(f).toFixed(2)} %), ` +
    `${f.measuredHz.toFixed(3)} Hz measured against ${f.expectedHz.toFixed(3)}, ` +
    `longest silence ${(f.longestSilenceS * 1000).toFixed(0)} ms${accel}`
  );
}

const mod = (a: number, n: number): number => ((a % n) + n) % n;

function median(values: number[]): number {
  const s = [...values].sort((a, b) => a - b);
  const m = s.length >> 1;
  return s.length % 2 ? s[m]! : (s[m - 1]! + s[m]!) / 2;
}

/** Python's round(): halves to even. */
function roundHalfEven(x: number): number {
  const r = Math.round(x);
  return Math.abs(x % 1) === 0.5 && r % 2 !== 0 ? r - 1 : r;
}

export function figures(stream: Stream, platform: string): Figures {
  const expected = effectiveRateHz(platform, stream.rateHz);
  const period = TICKS_HZ / expected;
  const steps: number[] = [];
  for (let i = 1; i < stream.ticks.length; i++) steps.push(mod(stream.ticks[i]! - stream.ticks[i - 1]!, WRAP));
  let missing = 0;
  for (const d of steps) if (d > 1.5 * period) missing += roundHalfEven(d / period) - 1;
  const repeated = steps.filter((d) => d === 0).length;
  const measured = steps.length ? TICKS_HZ / median(steps) : 0;
  let longest = 0;
  for (let i = 1; i < stream.arrived.length; i++) longest = Math.max(longest, stream.arrived[i]! - stream.arrived[i - 1]!);
  let accel: number | null = null;
  if (stream.accel.length) {
    accel = stream.accel.reduce((sum, [x, y, z]) => sum + Math.sqrt(x * x + y * y + z * z), 0) / stream.accel.length;
  }
  return { samples: stream.ticks.length, missing, repeated, expectedHz: expected, measuredHz: measured, longestSilenceS: longest, accelMs2: accel };
}

/** How many times the unit's 3-byte counter wrapped: every 2^24 ticks, 512 s. */
export function wraps(ticks: number[]): number {
  let n = 0;
  for (let i = 1; i < ticks.length; i++) if (ticks[i]! < ticks[i - 1]!) n++;
  return n;
}

/** Where the library's calibrated timestamps do not step as the raw ticks do (its unwrap of the
 * counter); empty if they agree throughout. A tick of 0 is a record the firmware never stamped
 * (DEV-1023): the steps into and out of it are not compared. */
export function timelineFaults(stream: Stream, maxErrorMs = 1.0): string[] {
  const out: string[] = [];
  const half = WRAP / 2;
  const n = Math.min(stream.ticks.length, stream.calibratedMs.length);
  for (let i = 1; i < n; i++) {
    const ta = stream.ticks[i - 1]!;
    const tb = stream.ticks[i]!;
    if (ta === 0 || tb === 0) continue;
    const d = mod(tb - ta, WRAP);
    const expected = ((d > half ? d - WRAP : d) * 1000) / TICKS_HZ;
    const step = stream.calibratedMs[i]! - stream.calibratedMs[i - 1]!;
    if (Math.abs(step - expected) > maxErrorMs) {
      out.push(`sample ${i}: the timeline stepped ${step.toFixed(3)} ms where the ticks stepped ${expected.toFixed(3)} ms`);
    }
  }
  return out.length > 3 ? [...out.slice(0, 3), `and ${out.length - 3} more`] : out;
}

export interface Limits {
  maxLossPercent?: number;
  rateTolerance?: number;
  maxSilenceS?: number;
  /** null: the accel is not checked. */
  accelToleranceMs2?: number | null;
}

const g = (x: number): string => String(Number(x.toPrecision(6)));

/** What the figures fail, in words; empty if nothing. */
export function failures(f: Figures, limits: Limits = {}): string[] {
  const { maxLossPercent = 1.0, rateTolerance = 0.01, maxSilenceS = 1.0 } = limits;
  const accelTolerance = limits.accelToleranceMs2 === undefined ? 1.0 : limits.accelToleranceMs2;
  if (f.samples < 2) return [`only ${f.samples} sample(s) arrived`];
  const out: string[] = [];
  const loss = lossPercent(f);
  if (loss > maxLossPercent) out.push(`${f.missing} samples missing (${loss.toFixed(2)} %, over ${g(maxLossPercent)} %)`);
  if (f.repeated) out.push(`a timestamp repeated ${f.repeated} time(s)`);
  if (Math.abs(f.measuredHz - f.expectedHz) > rateTolerance * f.expectedHz) {
    out.push(`the rate is ${f.measuredHz.toFixed(3)} Hz, not ${f.expectedHz.toFixed(3)}`);
  }
  if (f.longestSilenceS > maxSilenceS) out.push(`the stream went silent for ${f.longestSilenceS.toFixed(1)} s`);
  if (accelTolerance !== null && f.accelMs2 !== null && Math.abs(f.accelMs2 - GRAVITY_MS2) > accelTolerance) {
    out.push(`accel at rest is ${f.accelMs2.toFixed(2)} m/s^2, more than ${g(accelTolerance)} from 9.81`);
  }
  return out;
}
