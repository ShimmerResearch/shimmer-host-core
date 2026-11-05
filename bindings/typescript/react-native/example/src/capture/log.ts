/**
 * The event log (bindings/CAPTURE.md): what each device reported and what the app did, with the
 * time and the device's name; filtered to errors, or warnings and errors, and saved.
 */

export const LogLevel = { INFO: 0, WARNING: 1, ERROR: 2 } as const;
export type LogLevel = (typeof LogLevel)[keyof typeof LogLevel];

export interface LogEntry {
  readonly time: number;
  /** The device's name; empty for the app's own. */
  readonly device: string;
  readonly level: LogLevel;
  readonly text: string;
}

const p2 = (n: number): string => String(n).padStart(2, '0');

/** `hh:mm:ss.mmm  device  text`, as saved. */
export function logLine(e: LogEntry): string {
  const t = new Date(e.time);
  const clock = `${p2(t.getHours())}:${p2(t.getMinutes())}:${p2(t.getSeconds())}.${String(t.getMilliseconds()).padStart(3, '0')}`;
  const mark = e.level === LogLevel.ERROR ? 'ERROR ' : e.level === LogLevel.WARNING ? 'WARN  ' : '';
  return `${clock}  ${e.device === '' ? '-' : e.device}  ${mark}${e.text}`;
}
