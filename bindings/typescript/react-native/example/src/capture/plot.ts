/**
 * The plot's panels, by the start of the library's channel names (the Java driver's), as
 * bindings/CAPTURE.md lists them; and the ring of samples the plot draws from.
 */

export const PLOT_PANELS = [
  'Low-noise accel',
  'Wide-range accel',
  'Gyro',
  'Mag',
  'Battery',
  'Pressure',
  'Temperature',
  'ADC',
  'ExG',
  'GSR',
  'PPG',
  'Sound level',
  'Other',
] as const;
export type PlotPanel = (typeof PLOT_PANELS)[number];

/** The panel a channel is drawn in; null for the timestamps and the reception figures, which are
 * not signals. */
export function plotPanel(name: string): PlotPanel | null {
  if (name.includes('Timestamp') || name.startsWith('Packet_Reception_Rate')) return null;
  if (name.startsWith('Accel_LN_')) return 'Low-noise accel';
  if (name.startsWith('Accel_WR_')) return 'Wide-range accel';
  if (name.startsWith('Gyro_')) return 'Gyro';
  if (name.startsWith('Mag_')) return 'Mag';
  if (name === 'Battery') return 'Battery';
  if (name.startsWith('Pressure_')) return 'Pressure';
  if (name.startsWith('Temperature_') || name === 'Skin_Temperature') return 'Temperature';
  if (/^(Int|Ext)_Exp_A\d+$/.test(name)) return 'ADC';
  // The ExG status bytes are register readbacks, not signals: they go to Other.
  if (/^(ExG[12]_CH|Test_CHIP[12]_CH|ECG_|EMG_)/.test(name) && !/_Status\d$/.test(name)) return 'ExG';
  if (name.startsWith('GSR_')) return 'GSR';
  if (/^PPG\d?_A\d+$/.test(name)) return 'PPG';
  // A panel of its own: a few dB of change would be lost on an axis shared with the battery's percentage.
  if (name === 'Sound_Level') return 'Sound level';
  return 'Other';
}

/** The trace colours, Shimmer's orange, blue and grey first, as the web's plot has them. */
export const TRACE_COLOURS = ['#F15D22', '#0081C6', '#9a9ba0', '#00994C', '#b33c3c', '#8a4fd1', '#009999', '#b8732e'];

/** The last samples a device streamed, for the plot: a ring of the arrival time and every value. */
export class SampleRing {
  readonly capacity: number;
  private readonly times: number[] = [];
  private readonly rows: Float64Array[] = [];
  private start = 0;

  constructor(capacity: number) {
    this.capacity = Math.max(1, Math.ceil(capacity));
  }

  get length(): number {
    return this.rows.length;
  }

  append(time: number, values: Float64Array): void {
    if (this.rows.length < this.capacity) {
      this.times.push(time);
      this.rows.push(values);
    } else {
      this.times[this.start] = time;
      this.rows[this.start] = values;
      this.start = (this.start + 1) % this.capacity;
    }
  }

  clear(): void {
    this.times.length = 0;
    this.rows.length = 0;
    this.start = 0;
  }

  /** The samples within `seconds` of the last, oldest first, at most `limit` of them evenly spread. */
  recent(seconds: number, limit: number): { time: number; values: Float64Array }[] {
    const count = this.rows.length;
    if (count === 0) return [];
    const at = (i: number): number => (this.start + i) % count;
    const last = this.times[at(count - 1)]!;
    let first = count;
    while (first > 0 && this.times[at(first - 1)]! >= last - seconds) first--;
    const step = Math.min(count, Math.max(1, Math.floor((count - first) / Math.max(1, limit))));
    const out: { time: number; values: Float64Array }[] = [];
    for (let i = first; i < count; i += step) out.push({ time: this.times[at(i)]!, values: this.rows[at(i)]! });
    return out;
  }
}
