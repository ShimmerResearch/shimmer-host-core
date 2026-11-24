/**
 * Shimmer Capture's state and commands (bindings/CAPTURE.md), with no UI: the devices found and
 * connected, several at once, each on its own link with its own protocol; their figures; the
 * Reception chart's points; and the event log. The screen shows it and sends it commands; the check
 * drives a device the same way.
 */

import { type LogAndStream } from '@shimmerresearch/logandstream';
import { BlePlxLink, scanForShimmers, type BlePlxDevice, type BlePlxManager } from '@shimmerresearch/logandstream-react-native';

import { Device, errorText, type Target } from './device';
import { formatted, type ReceptionPoint } from './figures';
import { appFolder, join, writeText } from './files';
import { LogLevel, logLine, type LogEntry } from './log';
import { NamesCard } from './namesCard';
import { recordedSensor, recordedUsbSensor } from './recorded';
import { SdCard } from './sdCard';

export const SAMPLING_RATES = [51.2, 102.4, 128, 204.8, 256, 512, 1024];
export const DATA_RATE_SECONDS = [5, 10, 30];
export const DRIFT_SECONDS = [1, 10, 30, 60];
/** The Reception chart's length: ten minutes at a point a second. */
export const RECEPTION_POINTS = 600;
const LOG_ENTRIES = 5000;
/** The screen is redrawn at most this often. */
const NOTIFY_MS = 100;
const SCAN_MS = 10000;

export interface CaptureOptions {
  /** The conformance traces bundled, by file name, for the recorded sensor. */
  readonly traces: Readonly<Record<string, string>>;
  /** Where the app's files go. */
  readonly folder?: () => string;
  /** The BLE manager, made when first scanned with; none in a check. */
  readonly bleManager?: () => BlePlxManager;
  /** Asks for Bluetooth where the platform needs it (Android); true if granted. */
  readonly bluetoothGranted?: () => Promise<boolean>;
  /** The platform, for the summary. */
  readonly platform?: string;
}

export class CaptureModel {
  readonly lib: LogAndStream;
  readonly devices: Device[] = [];
  readonly reception = new Map<Device, ReceptionPoint[]>();
  log: LogEntry[] = [];
  scanning = false;
  findStatus = 'Scan for Shimmers over BLE, or connect the recorded sensor.';
  /** The device chosen, by its target's id: the device panel, the commands and the plot are its. */
  chosen: string | null = null;
  /** Bumped on every change, for the screen to render on. */
  version = 0;

  readonly recorded: Target;
  readonly recordedUsb: Target;
  readonly folder: () => string;
  private readonly found = new Map<string, Target>();
  private readonly options: CaptureOptions;
  private manager: BlePlxManager | null = null;
  private stopScanning: (() => void) | null = null;
  private scanTimer: ReturnType<typeof setTimeout> | null = null;
  private readonly sdCards = new Map<string, SdCard>();
  private readonly namesCards = new Map<Device, NamesCard>();
  private readonly listeners = new Set<() => void>();
  private readonly timers: ReturnType<typeof setInterval>[];

  constructor(lib: LogAndStream, options: CaptureOptions) {
    this.lib = lib;
    this.options = options;
    this.folder = options.folder ?? appFolder;
    this.recorded = { id: 'recorded', name: 'Shimmer3R (recorded)', transport: 'Recorded', makeLink: () => recordedSensor(lib, options.traces) };
    this.recordedUsb = { id: 'recorded-usb', name: 'Shimmer3R (recorded, USB)', transport: 'USB', makeLink: () => recordedUsbSensor(lib, options.traces) };
    this.say(LogLevel.INFO, `${options.platform ?? 'React Native'}, shimmer-logandstream ${lib.version} (C ABI ${lib.abiVersion})`);
    this.timers = [setInterval(() => this.changed(), 250), setInterval(() => this.endWindows(), 1000)];
  }

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  }

  /** Something changed: the screen is told at most every NOTIFY_MS, however often it is called (a
   * device's events, a download's chunks, log lines), so that drawing never holds up the samples. */
  private changed = (): void => {
    this.dirty = true;
    if (this.notifyTimer === null) this.notifyTimer = setTimeout(this.notify, NOTIFY_MS);
  };

  private notify = (): void => {
    this.notifyTimer = null;
    if (!this.dirty) return;
    this.dirty = false;
    this.version++;
    this.notified++;
    for (const l of this.listeners) l();
  };

  private dirty = false;
  private notifyTimer: ReturnType<typeof setTimeout> | null = null;
  /** How many times the screen has been told of a change, for the check. */
  notified = 0;

  /** The devices to list: the recorded sensors, those found, and those connected that a scan no
   * longer finds (a BLE device stops advertising once connected). */
  get targets(): Target[] {
    const out = [this.recorded, this.recordedUsb, ...this.found.values()];
    for (const d of this.devices) if (!out.some((t) => t.id === d.target.id)) out.push(d.target);
    return out;
  }

  deviceFor(id: string | null): Device | null {
    const all = this.devices.filter((d) => d.target.id === id);
    return all[all.length - 1] ?? null;
  }

  get selected(): Device | null {
    return this.deviceFor(this.chosen);
  }

  choose(id: string | null): void {
    this.chosen = id;
    this.changed();
  }

  namesCard(d: Device): NamesCard {
    let card = this.namesCards.get(d);
    if (!card) this.namesCards.set(d, (card = new NamesCard(d, this.changed)));
    return card;
  }

  /** The device's SD card view, kept across its reconnections to resume a download. */
  sdCard(d: Device): SdCard {
    let card = this.sdCards.get(d.target.id);
    if (!card) this.sdCards.set(d.target.id, (card = new SdCard(this.lib, d, this.folder, this.changed)));
    card.attach(d);
    return card;
  }

  // --- Finding devices -------------------------------------------------------------------------------

  /** Scans for Shimmers over BLE for 10 s, or stops the scan under way. */
  async scan(): Promise<void> {
    if (this.scanning) {
      this.endScan(`BLE: ${this.found.size} Shimmer(s) found.`);
      return;
    }
    const make = this.options.bleManager;
    if (!make) {
      this.findStatus = 'BLE is not offered here.';
      this.changed();
      return;
    }
    if (this.options.bluetoothGranted && !(await this.options.bluetoothGranted())) {
      this.findStatus = 'Bluetooth was not granted: the scan needs it.';
      this.say(LogLevel.WARNING, this.findStatus);
      this.changed();
      return;
    }
    this.manager ??= make();
    this.scanning = true;
    this.findStatus = `Scanning BLE for ${SCAN_MS / 1000} s…`;
    this.changed();
    this.stopScanning = scanForShimmers(
      this.manager,
      (d: BlePlxDevice) => {
        if (this.found.has(d.id)) return;
        const name = d.name ?? d.localName ?? d.id;
        this.found.set(d.id, { id: d.id, name, transport: 'BLE', makeLink: () => new BlePlxLink(d) });
        this.say(LogLevel.INFO, `found ${name}`);
        this.changed();
      },
      (e) => {
        this.endScan(`The scan stopped: ${e.message}`);
        this.say(LogLevel.WARNING, this.findStatus);
      },
    );
    this.scanTimer = setTimeout(() => this.endScan(`BLE: ${this.found.size} Shimmer(s) found.`), SCAN_MS);
  }

  private endScan(status: string): void {
    if (this.scanTimer) clearTimeout(this.scanTimer);
    this.scanTimer = null;
    this.stopScanning?.();
    this.stopScanning = null;
    this.scanning = false;
    this.findStatus = status;
    this.changed();
  }

  // --- Devices ---------------------------------------------------------------------------------------

  /** Connects a device found; it gets a row of its own, and is chosen. A device is connected once:
   * one already connected, or connecting, is only chosen, since a second link to it would put two
   * protocols on one device; one whose session ended is connected again in its row's place. */
  connect(target: Target): Device {
    this.chosen = target.id;
    const live = this.devices.find((d) => d.target.id === target.id && !d.f.ended);
    if (live) {
      this.append({ time: Date.now(), device: target.name, level: LogLevel.INFO, text: 'already connected: chosen' });
      this.changed();
      return live;
    }
    if (this.scanning && target.transport === 'BLE') this.endScan(`BLE: ${this.found.size} Shimmer(s) found.`);
    this.drop((d) => d.target.id === target.id);
    const d = new Device(this.lib, target, { onChange: this.changed, onLog: (e) => this.append(e), folder: this.folder });
    this.devices.push(d);
    void d.connect().catch(() => {});
    this.changed();
    return d;
  }

  startAll(): void {
    for (const d of this.devices) if (d.ready && !d.overUsb) void d.startStreaming();
  }

  stopAll(): void {
    for (const d of this.devices) if (d.streaming) void d.stopStreaming();
  }

  disconnectAll(): void {
    for (const d of this.devices) if (!d.f.ended) void d.disconnect();
  }

  /** Drops the rows of devices no longer connected. */
  removeEnded(): void {
    this.drop((d) => d.f.ended);
  }

  private drop(which: (d: Device) => boolean): void {
    for (let i = this.devices.length - 1; i >= 0; i--) {
      const d = this.devices[i]!;
      if (!which(d)) continue;
      this.devices.splice(i, 1);
      this.reception.delete(d);
      this.namesCards.delete(d);
    }
    if (this.chosen !== null && !this.targets.some((t) => t.id === this.chosen)) this.chosen = this.devices[0]?.target.id ?? null;
    this.changed();
  }

  // --- The log ---------------------------------------------------------------------------------------

  say(level: LogLevel, text: string): void {
    this.append({ time: Date.now(), device: '', level, text });
  }

  private append(entry: LogEntry): void {
    this.log.push(entry);
    if (this.log.length > LOG_ENTRIES) this.log.splice(0, this.log.length - LOG_ENTRIES);
    this.changed();
  }

  logText(minimum: LogLevel = LogLevel.INFO): string {
    return `${this.log
      .filter((e) => e.level >= minimum)
      .map(logLine)
      .join('\n')}\n`;
  }

  /** Saves the event log, as filtered, in the app's folder; its path. */
  async saveLog(minimum: LogLevel = LogLevel.INFO): Promise<string> {
    const stamp = new Date().toISOString().slice(0, 19).replace(/:/g, '-');
    const path = join(this.folder(), `shimmer-capture-log-${stamp}.txt`);
    try {
      await writeText(path, this.logText(minimum));
      this.say(LogLevel.INFO, `saved the event log to ${path.slice(path.lastIndexOf('/') + 1)}`);
      return path;
    } catch (e) {
      this.say(LogLevel.ERROR, `the event log was not saved: ${errorText(e)}`);
      throw e;
    }
  }

  /** The devices' figures, the platform and the library's version, for a bug report. */
  summary(): string {
    const lines = [
      `Shimmer Capture (React Native), ${this.options.platform ?? 'React Native'}, shimmer-logandstream ${this.lib.version} (C ABI ${this.lib.abiVersion})`,
    ];
    for (const d of this.devices) {
      const f = d.figures();
      lines.push(
        `${f.name}: ${f.link}, ${f.state}, ${formatted(f.rateHz, 1)} Hz; ${f.samples} samples, ${f.missing} missing, ` +
          `reception ${formatted(f.reception, 2)} %, PRR ${formatted(f.prr, 1)} %, delay ${formatted(f.delayMs, 0)}/${formatted(f.worstDelayMs, 0)} ms, ` +
          `battery ${formatted(f.battery, 0)} %, link lost ${f.linkLost}, errors ${f.errors}` +
          `${f.dataRate ? `, data rate ${f.dataRate}` : ''}${f.hardware ? `; ${f.hardware}` : ''}`,
      );
    }
    return lines.join('\n');
  }

  private endWindows(): void {
    for (const d of this.devices) {
      if (!d.connected) continue;
      let points = this.reception.get(d);
      if (!points) this.reception.set(d, (points = []));
      points.push(d.endWindow());
      if (points.length > RECEPTION_POINTS) points.splice(0, points.length - RECEPTION_POINTS);
    }
  }

  dispose(): void {
    for (const t of this.timers) clearInterval(t);
    if (this.notifyTimer !== null) clearTimeout(this.notifyTimer);
    this.endScan('');
    this.disconnectAll();
    this.listeners.clear();
  }
}
