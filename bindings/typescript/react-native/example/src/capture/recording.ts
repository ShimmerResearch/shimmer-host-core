/**
 * A recording, as shimmer-capture-web writes it (bindings/CAPTURE.md), the binding's own columns and
 * rows (`@shimmerresearch/host-core/capture`): a CSV file per device and recording, written as it
 * records, a few times a second, and closed with what it holds when the recording stops, when the
 * stream stops and when the link drops.
 */

import {
  recordingColumns,
  recordingHeader,
  recordingName,
  recordingRow,
  type RecordingColumns,
} from '@shimmerresearch/host-core/capture';
import type { Channel } from '@shimmerresearch/host-core/logandstream';

import { appendText, baseName, join, writeText } from './files';

const FLUSH_MS = 250;

export class Recording {
  readonly path: string;
  rows = 0;
  private readonly columns: RecordingColumns;
  private lines: string[] = [];
  private writing: Promise<void>;
  private failed: string | null = null;
  private readonly timer: ReturnType<typeof setInterval>;

  constructor(folder: string, identity: string | null, macAddress: string | null, channels: readonly Channel[]) {
    this.path = join(folder, recordingName(identity, macAddress, Date.now()));
    this.columns = recordingColumns(channels);
    this.writing = writeText(this.path, recordingHeader(this.columns)).catch((e: unknown) => this.fail(e));
    this.timer = setInterval(() => void this.flush(), FLUSH_MS);
  }

  get name(): string {
    return baseName(this.path);
  }

  /** How many columns each row has. */
  get width(): number {
    return this.columns.columns.length + 2;
  }

  /** One sample: when this host received it (ms since the Unix epoch), the device's ticks, the values. */
  append(values: ArrayLike<number>, hostMs: number): void {
    this.lines.push(recordingRow(this.columns, values, hostMs));
    this.rows++;
  }

  /** Writes what is held; a write that fails ends the recording's writing, keeping what the file has. */
  flush(): Promise<void> {
    if (this.lines.length === 0 || this.failed) return this.writing;
    const text = this.lines.join('');
    this.lines = [];
    this.writing = this.writing.then(() => appendText(this.path, text)).catch((e: unknown) => this.fail(e));
    return this.writing;
  }

  /** Closes it with what it holds; why a write failed, or null. */
  async close(): Promise<string | null> {
    clearInterval(this.timer);
    await this.flush();
    return this.failed;
  }

  private fail(e: unknown): void {
    this.failed ??= e instanceof Error ? e.message : String(e);
  }
}
