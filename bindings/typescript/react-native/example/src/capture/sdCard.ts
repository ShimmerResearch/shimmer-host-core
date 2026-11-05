/**
 * A Shimmer3R's SD card over Bluetooth (bindings/CAPTURE.md): the card's folders and free space; the
 * files ticked downloaded into the app's folder (`SD card/`), under Consensys' backup layout or as
 * the card lays them out, with progress, abort and resume; each verified, and the verified deleted
 * from the card with the folders they leave empty. The library does the transfer; this does the
 * folders and the files.
 */

import { ShimmerSession, type LogAndStream, type SdEntry } from '@shimmerresearch/logandstream';
import { fmtBytes, importStamp, sdChild, sdParent, sdUnverified } from '@shimmerresearch/logandstream/capture';

import { NOT_OVER_USB, type Device } from './device';
import { ByteFile, join, readBytes, sizeOf } from './files';
import { LogLevel } from './log';

export interface SdFile {
  readonly path: string;
  readonly size: number;
}

/** A download: the device's MAC, where it goes, its files, those done and those verified. Kept
 * after it ends, to resume and to delete from. */
export interface SdRun {
  readonly mac: string | null;
  readonly folder: string;
  /** The import's folder for Consensys: this host's local time, yyyy-MM-dd_HH.mm.ss. */
  readonly stamp: string;
  readonly consensys: boolean;
  readonly files: readonly SdFile[];
  readonly done: Set<string>;
  readonly verified: string[];
}

/** The download under way, for the progress bar. */
export interface SdProgress {
  index: number;
  readonly count: number;
  path: string;
  readonly total: number;
  done: number;
  /** Held already when it started: not counted in the rate. */
  resumedFrom: number;
  readonly startedMs: number;
}

export class SdCard {
  device: Device;
  /** The free and total KiB; null until read. */
  free: readonly number[] | null = null;
  /** Each folder listed, by its path ("/" the root). */
  folders = new Map<string, SdEntry[]>();
  /** The folder shown, and the paths ticked in it. */
  at = '/';
  selected = new Set<string>();
  run: SdRun | null = null;
  progress: SdProgress | null = null;
  /** Consensys' backup layout: `<stamp>/<MAC>/<the card's path>`. */
  consensys = true;
  private readonly lib: LogAndStream;
  private readonly folder: () => string;
  private readonly onChange: () => void;

  constructor(lib: LogAndStream, device: Device, folder: () => string, onChange: () => void) {
    this.lib = lib;
    this.device = device;
    this.folder = folder;
    this.onChange = onChange;
  }

  /** The device's card now: a reconnection reads it afresh and keeps the download, to resume. */
  attach(d: Device): void {
    if (d === this.device) return;
    this.device = d;
    this.free = null;
    this.folders = new Map();
    this.at = '/';
    this.selected = new Set();
  }

  get entries(): readonly SdEntry[] {
    return this.folders.get(this.at) ?? [];
  }

  get resumable(): boolean {
    const r = this.run;
    return r !== null && r.done.size < r.files.length && r.mac === this.device.f.macAddress && this.progress === null;
  }

  /** Runs `body` as one of the device's commands; what failed, or null. */
  private async working(what: string, body: (s: ShimmerSession) => Promise<string | null>): Promise<string | null> {
    const out = await this.device.command(what, async (s) => {
      if (!(s instanceof ShimmerSession)) return { problem: NOT_OVER_USB.sdCard };
      try {
        return { problem: await body(s) };
      } catch (e) {
        return { problem: e instanceof Error ? e.message : String(e) };
      }
    });
    this.onChange();
    // null: the device was not connected, or another command held it (both logged).
    return out ? out.problem : (this.device.f.busy ?? 'not connected');
  }

  /** The free space and the card's root. */
  open(): Promise<string | null> {
    return this.working('reading the SD card', async (s) => {
      const space = await s.sdFreeSpace();
      if (!space.complete) return space.message;
      this.device.say(LogLevel.INFO, space.message);
      this.free = space.figures;
      this.folders = new Map();
      this.at = '/';
      this.selected = new Set();
      return this.list(s, '/');
    });
  }

  /** Shows a folder, listing it the first time. */
  async openFolder(path: string): Promise<string | null> {
    if (this.folders.has(path)) {
      this.at = path;
      this.selected = new Set();
      this.onChange();
      return null;
    }
    return this.working(`listing ${path}`, async (s) => {
      const problem = await this.list(s, path);
      if (problem === null) {
        this.at = path;
        this.selected = new Set();
      }
      return problem;
    });
  }

  toggle(path: string): void {
    const next = new Set(this.selected);
    if (next.has(path)) next.delete(path);
    else next.add(path);
    this.selected = next;
    this.onChange();
  }

  /** Every entry of a folder, 16 at a time. */
  private async list(s: ShimmerSession, path: string): Promise<string | null> {
    try {
      this.folders.set(path, await s.sdListAll(path));
      return null;
    } catch (e) {
      return e instanceof Error ? e.message : String(e);
    }
  }

  /** The files ticked, folders walked (listing what has not been listed), downloaded. */
  async download(): Promise<string | null> {
    const files: SdFile[] = [];
    const picked = await this.working('collecting the files ticked', async (s) => {
      for (const e of this.entries) {
        const path = sdChild(this.at, e.name);
        if (!this.selected.has(path)) continue;
        if (e.nameTruncated) {
          this.device.say(LogLevel.WARNING, `${path} is skipped: its name is longer than the card gives`);
          continue;
        }
        if (e.directory) {
          const problem = await this.walk(s, path, files);
          if (problem) return problem;
        } else files.push({ path, size: e.size });
      }
      return files.length ? null : 'nothing ticked to download';
    });
    if (picked !== null) return picked;
    this.run = {
      mac: this.device.f.macAddress,
      folder: join(this.folder(), 'SD card'),
      stamp: importStamp(),
      consensys: this.consensys,
      files,
      done: new Set(),
      verified: [],
    };
    this.device.say(LogLevel.INFO, `downloading ${files.length} file(s), ${fmtBytes(files.reduce((n, f) => n + f.size, 0))}`);
    return this.resume();
  }

  private async walk(s: ShimmerSession, dir: string, files: SdFile[]): Promise<string | null> {
    if (!this.folders.has(dir)) {
      const problem = await this.list(s, dir);
      if (problem) return problem;
    }
    for (const e of this.folders.get(dir) ?? []) {
      const path = sdChild(dir, e.name);
      if (e.nameTruncated) this.device.say(LogLevel.WARNING, `${path} is skipped: its name is longer than the card gives`);
      else if (e.directory) {
        const problem = await this.walk(s, path, files);
        if (problem) return problem;
      } else files.push({ path, size: e.size });
    }
    return null;
  }

  /** Carries on with the download: a file already whole in the folder is not read again, one part
   * held resumes from its size. Stops at the first that does not finish (aborted, the link lost),
   * which Resume carries on from, also after a reconnection. */
  resume(): Promise<string | null> {
    const r = this.run;
    if (!r) return Promise.resolve('nothing to resume');
    return this.working('downloading from the SD card', async (s) => {
      const p: SdProgress = (this.progress = {
        index: 0,
        count: r.files.length,
        path: '',
        total: r.files.reduce((n, f) => n + f.size, 0),
        done: 0,
        resumedFrom: 0,
        startedMs: performance.now(),
      });
      try {
        for (const [index, f] of r.files.entries()) {
          p.index = index;
          p.path = f.path;
          this.onChange();
          if (r.done.has(f.path)) {
            p.done += f.size;
            continue;
          }
          const target = join(r.folder, r.consensys ? s.protocol.sdBackupPath(f.path, r.stamp) : f.path);
          const held = await sizeOf(target);
          const offset = held !== null && held <= f.size ? held : 0;
          const base = p.done;
          p.done += offset;
          p.resumedFrom += offset;
          if (offset < f.size) {
            const file = await ByteFile.open(target, offset > 0);
            const result = await s.sdDownload(f.path, {
              offset,
              onData: (at, bytes) => {
                file.write(at, bytes);
                p.done = base + at + bytes.length;
                this.onChange();
              },
            });
            const failed = await file.done();
            if (!result.complete) {
              this.device.say(LogLevel.WARNING, result.message);
              return result.message;
            }
            this.device.say(LogLevel.INFO, result.message);
            if (failed) return `${target}: a write to the file failed (${failed})`;
          } else this.device.say(LogLevel.INFO, `${f.path}: already whole in the folder`);
          r.done.add(f.path);
          const why = await this.unverified(target, f.size);
          if (why === null) {
            r.verified.push(f.path);
            this.device.say(LogLevel.INFO, `${f.path}: verified, ${fmtBytes(f.size)}`);
          } else this.device.say(LogLevel.WARNING, `${f.path}: not verified, so not to be deleted (${why})`);
          p.done = base + f.size;
        }
        this.device.say(
          LogLevel.INFO,
          `downloaded ${r.done.size} file(s), ${r.verified.length} verified, into ${r.consensys ? join(r.folder, r.stamp) : r.folder}`,
        );
        return null;
      } finally {
        this.progress = null;
      }
    });
  }

  /** Stops the download under way. */
  abort(): void {
    this.device.say(LogLevel.INFO, 'aborting the download');
    const s = this.device.session;
    if (s instanceof ShimmerSession) s.sdAbort();
  }

  /** A file downloaded whole, and read by the library as a logged file: why not, or null if it is. */
  private async unverified(path: string, size: number): Promise<string | null> {
    let bytes: Uint8Array;
    try {
      bytes = await readBytes(path);
    } catch {
      return 'it cannot be read back';
    }
    return sdUnverified(this.lib, bytes, size);
  }

  /** Deletes the verified files from the card, then the folders they leave empty, deepest first,
   * inside data/ only (the firmware deletes nothing else); a folder not listed here is left alone,
   * and the card refuses one that is not empty. */
  deleteVerified(): Promise<string | null> {
    const r = this.run;
    if (!r || r.verified.length === 0) return Promise.resolve('nothing verified to delete');
    return this.working('deleting from the SD card', async (s) => {
      let problem: string | null = null;
      const emptied: string[] = [];
      for (const path of [...r.verified]) {
        const result = await s.sdDelete(path);
        if (!result.complete) {
          this.device.say(LogLevel.WARNING, result.message);
          problem ??= result.message;
          continue;
        }
        this.device.say(LogLevel.INFO, result.message);
        r.verified.splice(r.verified.indexOf(path), 1);
        const dir = sdParent(path);
        const left = this.folders.get(dir);
        if (left) this.folders.set(dir, left.filter((e) => sdChild(dir, e.name) !== path));
        if (!emptied.includes(dir)) emptied.push(dir);
      }
      const depth = (p: string): number => p.split('/').length;
      while (emptied.length) {
        emptied.sort((a, b) => depth(b) - depth(a));
        const dir = emptied.shift()!;
        if (!dir.startsWith('data/') || this.folders.get(dir)?.length !== 0) continue;
        const result = await s.sdDelete(dir);
        if (!result.complete) {
          this.device.say(LogLevel.WARNING, result.message);
          problem ??= result.message;
          continue;
        }
        this.device.say(LogLevel.INFO, result.message);
        this.folders.delete(dir);
        const up = sdParent(dir);
        const siblings = this.folders.get(up);
        if (siblings) this.folders.set(up, siblings.filter((e) => sdChild(up, e.name) !== dir));
        if (!emptied.includes(up)) emptied.push(up);
      }
      while (this.at !== '/' && !this.folders.has(this.at)) this.at = sdParent(this.at);
      this.selected = new Set();
      return problem;
    });
  }
}
