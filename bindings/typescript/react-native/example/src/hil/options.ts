/**
 * The HIL mode's launch link: `logandstream://hil?unit=Shimmer3R-2F31`, with `write=1` and `long=1`
 * the opt-ins, `items=` a comma-separated choice of items, `accel=` the unit's
 * `accel_tolerance_ms2` and `settle=` the seconds between links. Parsed by hand: React Native's
 * URL has no working searchParams.
 */

/** Between two links, a unit's rest, as the Python HIL's SETTLE_S. */
export const SETTLE_S = 8;

export interface HilOptions {
  /** The start of the unit's BLE name, e.g. "Shimmer3R-2F31" or "Shimmer3-3E36". */
  unit: string;
  /** Opt-in: the items that write the unit's configuration (and restore it). */
  write: boolean;
  /** Opt-in: the long items (a 10-minute stream). */
  long: boolean;
  /** Only these items; null for every item the flags allow. */
  items: string[] | null;
  /** How far the accel at rest may be from 9.81 m/s^2 (the rig file's accel_tolerance_ms2). */
  accelToleranceMs2: number;
  settleS: number;
}

export const isHilLink = (url: string | null | undefined): boolean => /^logandstream:\/\/hil(?:[/?]|$)/.test(url ?? '');

const yes = (v: string | undefined): boolean => v !== undefined && /^(1|true|yes|)$/i.test(v);

/** The options a launch link gives; throws, saying why, if it names no unit or a bad number. */
export function parseHilLink(url: string): HilOptions {
  if (!isHilLink(url)) throw new Error(`not a HIL link: ${url}`);
  const query = url.includes('?') ? url.slice(url.indexOf('?') + 1).split('#')[0]! : '';
  const params = new Map<string, string>();
  for (const pair of query.split('&')) {
    if (!pair) continue;
    const at = pair.indexOf('=');
    const key = decodeURIComponent((at < 0 ? pair : pair.slice(0, at)).replace(/\+/g, ' '));
    params.set(key, at < 0 ? '' : decodeURIComponent(pair.slice(at + 1).replace(/\+/g, ' ')));
  }
  const unit = params.get('unit')?.trim();
  if (!unit) throw new Error('the HIL link names no unit: logandstream://hil?unit=Shimmer3R-2F31');
  const number = (key: string, fallback: number): number => {
    const v = params.get(key);
    if (v === undefined || v === '') return fallback;
    const n = Number(v);
    if (!Number.isFinite(n) || n < 0) throw new Error(`${key}=${v} is not a number of 0 or more`);
    return n;
  };
  const items = params.get('items');
  return {
    unit,
    write: yes(params.get('write')),
    long: yes(params.get('long')),
    items: items ? items.split(',').map((s) => s.trim()).filter(Boolean) : null,
    accelToleranceMs2: number('accel', 1.0),
    settleS: number('settle', SETTLE_S),
  };
}
