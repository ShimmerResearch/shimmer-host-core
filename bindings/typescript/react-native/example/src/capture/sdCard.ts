/**
 * A Shimmer3R's SD card over Bluetooth (bindings/CAPTURE.md): the card's folders and free space; the
 * files ticked downloaded into the app's folder (`SD card/`), under Consensys' backup layout or as
 * the card lays them out, with the event files, WAVs and fingerprint files written beside each data
 * file where the device has them (left on the card with the layout on), with progress, abort and
 * resume; each verified, and the verified deleted from the card with the folders they leave empty.
 * The library does the transfer, and the binding's `/capture` which files go and in what order;
 * this does the folders and the files.
 */

import { type HostCore } from '@shimmerresearch/host-core';
import {
  fmtBytes,
  importStamp,
  sdChild,
  sdCompanionKindsOf,
  sdCompanionUnverified,
  sdDeletableRoots,
  sdDeleteVerified,
  sdDownloadPlan,
  sdListCompanions,
  sdParent,
  sdUnverified,
  type SdFile,
} from '@shimmerresearch/host-core/capture';
import { ShimmerSession, type SdEntry } from '@shimmerresearch/host-core/logandstream';

import { NOT_OVER_USB, type Device } from './device';
import { ByteFile, inside, join, readBytes, sizeOf } from './files';
import { LogLevel } from './log';

export type { SdFile };

/** A download: the device's MAC, where it goes, its files (with the layout off, the files written
 * beside each data file after it), those done and those verified; how many files written beside
 * them it left on the card, where the device has any; and the roots a delete may take an emptied
 * folder from. Kept after it ends, to resume and to delete from. */
export interface SdRun {
  readonly mac: string | null;
  readonly folder: string;
  /** The import's folder for Consensys: this host's local time, yyyy-MM-dd_HH.mm.ss. */
  readonly stamp: string;
  readonly consensys: boolean;
  readonly files: readonly SdFile[];
  readonly done: Set<string>;
  readonly verified: string[];
  /** The files written beside the data files taken that stay on the card (the layout on); null
   * where the device has none of them. */
  readonly left: number | null;
  readonly roots: readonly string[];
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
  private readonly lib: HostCore;
  private readonly folder: () => string;
  private readonly onChange: () => void;

  constructor(lib: HostCore, device: Device, folder: () => string, onChange: () => void) {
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

  /** The files ticked, folders walked (listing what has not been listed), downloaded. The folders of
   * the files written beside them are listed first, with the layout on or off, each kept as a
   * folder listed is. */
  async download(): Promise<string | null> {
    const files: SdFile[] = [];
    let plan: { files: SdFile[]; left: number } = { files, left: 0 };
    let kinds: number[] = [];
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
      if (!files.length) return 'nothing ticked to download';
      kinds = sdCompanionKindsOf(this.lib, s);
      const listings = await sdListCompanions(s, files, kinds, this.folders);
      for (const l of listings) {
        if (l.refusal !== null) this.device.say(LogLevel.WARNING, `${l.path}: ${l.refusal}; none of its files go with this download`);
        if (l.entries) this.folders.set(l.path, [...l.entries]);
      }
      plan = sdDownloadPlan(this.lib, s.protocol, files, listings, this.consensys);
      return plan.files.length ? null : 'with Consensys backup layout, the files written beside a data file stay on the card';
    });
    if (picked !== null) return picked;
    this.run = {
      mac: this.device.f.macAddress,
      folder: join(this.folder(), 'SD card'),
      stamp: importStamp(),
      consensys: this.consensys,
      files: plan.files,
      done: new Set(),
      verified: [],
      left: kinds.length ? plan.left : null,
      roots: sdDeletableRoots(this.lib, kinds),
    };
    this.device.say(LogLevel.INFO, `downloading ${plan.files.length} file(s), ${fmtBytes(plan.files.reduce((n, f) => n + f.size, 0))}`);
    if (this.consensys && kinds.length) {
      this.device.say(LogLevel.INFO, `${plan.left} file(s) written beside them left on the card: Consensys imports the data alone`);
    }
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
          // The library's backup path is empty for a card path that would leave the folder: it is
          // asked in both layouts, as the library's word on the path. Then the file itself must lie
          // inside the folder. Both before anything is made.
          const accepted = s.protocol.sdBackupPath(f.path, r.stamp);
          const target = accepted ? inside(r.folder, r.consensys ? accepted : f.path) : null;
          if (target === null) return `SD card: ${f.path}: not downloaded: it would be written outside ${r.folder}`;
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
          const why = await this.unverified(f, target);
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

  /** A file downloaded whole, and read by the library: a data file as a logged file, a file written
   * beside one by its kind's parser. Why not, or null if it is. */
  private async unverified(f: SdFile, path: string): Promise<string | null> {
    let bytes: Uint8Array;
    try {
      bytes = await readBytes(path);
    } catch {
      return 'it cannot be read back';
    }
    return f.companion ? sdCompanionUnverified(this.lib, f.path, bytes, f.size) : sdUnverified(this.lib, bytes, f.size);
  }

  /** Deletes the verified files from the card, in the order they were downloaded, then the folders
   * they leave empty, deepest first, inside data/ and the roots of the files written beside them
   * (the firmware deletes nothing else); a folder not listed here is left alone, and the card
   * refuses one that is not empty. */
  deleteVerified(): Promise<string | null> {
    const r = this.run;
    if (!r || r.verified.length === 0) return Promise.resolve('nothing verified to delete');
    return this.working('deleting from the SD card', async (s) => {
      let problem: string | null = null;
      const deleted = await sdDeleteVerified(s, [...r.verified], this.folders, r.roots, (result) => {
        this.device.say(result.complete ? LogLevel.INFO : LogLevel.WARNING, result.message);
        if (!result.complete) problem ??= result.message;
      });
      for (const path of deleted) if (r.verified.includes(path)) r.verified.splice(r.verified.indexOf(path), 1);
      while (this.at !== '/' && !this.folders.has(this.at)) this.at = sdParent(this.at);
      this.selected = new Set();
      return problem;
    });
  }
}
