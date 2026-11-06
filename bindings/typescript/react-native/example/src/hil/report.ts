/**
 * The report, in the Python HIL's format (hil/conftest.py, `shimmer-logandstream-hil-report/1`):
 * an item is the worst of its runs, fail, then not_covered, then pass. The app logs it as one line,
 * `SHIMMER-HIL {...}`, which scripts/hil-android.mjs reads from logcat, adds the checkout's commit
 * to, and writes as hil/out/<time>-react-native/report.json.
 */

export type Status = 'pass' | 'not_covered' | 'fail';

const RANK: Record<Status, number> = { pass: 0, not_covered: 1, fail: 2 };

/** The report line's prefix; progress goes out as `SHIMMER-HIL-LOG ...`. */
export const REPORT_PREFIX = 'SHIMMER-HIL ';
export const LOG_PREFIX = 'SHIMMER-HIL-LOG ';
/** Android's log cuts an entry at about 4 KB: the report line is kept under this, in UTF-8. */
export const MAX_LINE_BYTES = 3800;
/** A result's note, as the Python HIL caps it. */
const NOTE_CHARS = 2000;

export interface Result {
  id: string;
  status: Status;
  runs: number;
  note: string;
}

export interface UnitEntry {
  name: string;
  platform: string;
  mac: string;
  radio: string;
  transports: string[];
  identity: string | null;
}

export interface Report {
  schema: 'shimmer-logandstream-hil-report/1';
  kind: 'automated';
  binding: 'react-native';
  subject: string;
  /** Filled in by the host script, from its checkout. */
  commit: string;
  library: { version: string; abi: number; path: string | null };
  /** Where it ran: the phone's OS and version, "Android 15". Never the phone's name. */
  os: string;
  /** Always "unnamed", and the operator always empty: never a name (hil/SPEC.md). */
  bench: string;
  operator: string;
  created: string;
  duration_s: number;
  units: UnitEntry[];
  results: Result[];
}

/** The results so far, each the worst of its runs. */
export class Results {
  private readonly items = new Map<string, { status: Status; runs: number; notes: string[] }>();

  record(id: string, status: Status, note: string): void {
    const r = this.items.get(id) ?? { status: 'pass' as Status, runs: 0, notes: [] };
    r.runs++;
    if (RANK[status] > RANK[r.status]) r.status = status;
    if (note) r.notes.push(note);
    this.items.set(id, r);
  }

  status(id: string): Status | null {
    return this.items.get(id)?.status ?? null;
  }

  list(): Result[] {
    return [...this.items.entries()]
      .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
      .map(([id, r]) => ({ id, status: r.status, runs: r.runs, note: r.notes.join('; ').slice(0, NOTE_CHARS) }));
  }

  get failed(): boolean {
    return [...this.items.values()].some((r) => r.status === 'fail');
  }
}

export function utf8Length(text: string): number {
  let n = 0;
  for (const ch of text) {
    const c = ch.codePointAt(0)!;
    n += c < 0x80 ? 1 : c < 0x800 ? 2 : c < 0x10000 ? 3 : 4;
  }
  return n;
}

/** The report as one log line, under `maxBytes`: if it is longer, the longest notes are cut
 * (ending "...") until it fits. The full notes are in the progress lines before it. */
export function reportLine(report: Report, maxBytes = MAX_LINE_BYTES): string {
  const line = (r: Report): string => REPORT_PREFIX + JSON.stringify(r);
  let out = line(report);
  for (let cap = NOTE_CHARS; utf8Length(out) > maxBytes && cap > 0; cap = Math.floor(cap * 0.75)) {
    out = line({
      ...report,
      results: report.results.map((r) => (r.note.length > cap ? { ...r, note: `${r.note.slice(0, cap)}...` } : r)),
    });
  }
  return out;
}
