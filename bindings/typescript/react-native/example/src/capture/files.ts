/**
 * Where the app's files go, and the few ways it writes them: the recordings, the factory tests'
 * reports, the clock drifts, the event log and the SD card's files (bindings/CAPTURE.md, Files).
 * On iOS, `Shimmer Capture` in the app's Documents, which the Files app shows; on Android, the app's
 * own folder on external storage, which a computer sees over USB.
 */

import * as fs from '@dr.pogodin/react-native-fs';
import { Platform } from 'react-native';

/** The app's folder. */
export function appFolder(): string {
  const base = Platform.OS === 'android' && fs.ExternalDirectoryPath ? fs.ExternalDirectoryPath : fs.DocumentDirectoryPath;
  return `${base}/Shimmer Capture`;
}

export const join = (...parts: string[]): string => parts.filter((p) => p !== '').join('/');
export const baseName = (path: string): string => path.slice(path.lastIndexOf('/') + 1);

/**
 * The file `relative` (a path on the card, or its backup path) names under `folder`, or null where it
 * would lie anywhere else: `..`, a rooted path or a `\` taking it out (bindings/CAPTURE.md). A file is
 * made only inside the folder chosen.
 */
export function inside(folder: string, relative: string): string | null {
  if (relative === '' || relative.startsWith('/') || relative.includes('\\')) return null;
  const kept: string[] = [];
  for (const part of relative.split('/')) {
    if (part === '' || part === '.') continue;
    if (part === '..') {
      if (kept.length === 0) return null;
      kept.pop();
    } else {
      kept.push(part);
    }
  }
  return kept.length === 0 ? null : join(folder, ...kept);
}
const dirOf = (path: string): string => path.slice(0, path.lastIndexOf('/'));

/** A copy of exactly these bytes, as the file module takes them. */
const bufferOf = (bytes: Uint8Array): ArrayBuffer =>
  bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer;

export async function ensureFolder(path: string): Promise<void> {
  if (!(await fs.exists(path))) await fs.mkdir(path);
}

/** Writes text to a new file (or over one), its folder made first. */
export async function writeText(path: string, text: string): Promise<void> {
  await ensureFolder(dirOf(path));
  await fs.writeFile(path, text, 'utf8');
}

/** Writes bytes to a new file (or over one), its folder made first. */
export async function writeBytes(path: string, bytes: Uint8Array): Promise<void> {
  await ensureFolder(dirOf(path));
  await fs.writeFile(path, bufferOf(bytes));
}

export const appendText = (path: string, text: string): Promise<void> => fs.appendFile(path, text, 'utf8');
export const readText = (path: string): Promise<string> => fs.readFile(path, 'utf8');

/** The file's size, or null if it is not there. */
export async function sizeOf(path: string): Promise<number | null> {
  if (!(await fs.exists(path))) return null;
  return (await fs.stat(path)).size;
}

/** A file written at offsets, as a download arrives: started afresh, or kept to `from` to resume. */
export class ByteFile {
  readonly path: string;
  private writing: Promise<void> = Promise.resolve();
  private failed: string | null = null;

  private constructor(path: string) {
    this.path = path;
  }

  static async open(path: string, keep: boolean): Promise<ByteFile> {
    await ensureFolder(dirOf(path));
    if (!keep) await fs.writeFile(path, new ArrayBuffer(0));
    return new ByteFile(path);
  }

  /** Writes `bytes` at `offset`, after the writes before it. */
  write(offset: number, bytes: Uint8Array): void {
    const data = bufferOf(bytes);
    this.writing = this.writing
      .then(() => fs.write(this.path, data, offset))
      .catch((e: unknown) => {
        this.failed ??= e instanceof Error ? e.message : String(e);
      });
  }

  /** Every write done; why one failed, or null. */
  async done(): Promise<string | null> {
    await this.writing;
    return this.failed;
  }
}

export async function readBytes(path: string): Promise<Uint8Array> {
  return new Uint8Array(await fs.readFile(path, 'ArrayBuffer'));
}

/** `<prefix>-<device>-<yyyy-mm-ddThh-mm-ss>.<extension>`, for the app's other files (a factory
 * test's report, a clock drift): anything in the name but letters, digits, `-` and `_` made `_`; in
 * UTC. */
export function deviceFileName(prefix: string, device: string, startedMs: number, extension: string): string {
  const stamp = new Date(startedMs).toISOString().slice(0, 19).replace(/:/g, '-');
  return `${prefix}-${device.replace(/[^A-Za-z0-9_-]+/g, '_')}-${stamp}.${extension}`;
}
