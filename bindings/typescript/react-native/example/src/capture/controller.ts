/**
 * Shimmer Capture's logic on React Native (bindings/CAPTURE.md), apart from its screen: one device on
 * one link, its session, its figures and its recording, each command a promise. The screen
 * (CaptureScreen.tsx) and the check (check.ts) drive the same controller, so the check exercises
 * what the buttons do. What Capture computes and writes is the TypeScript binding's own
 * (@shimmerresearch/logandstream/capture), the same as the web's Capture page.
 */

import {
  EventType,
  ShimmerSession,
  State,
  nameOf,
  type Battery,
  type DeviceStatus,
  type Event,
  type LogAndStream,
  type Link,
} from '@shimmerresearch/logandstream';
import {
  StreamFigures,
  factoryVerdict,
  recordingColumns,
  recordingHeader,
  recordingName,
  recordingRow,
  steadyKibPerS,
  type Figure,
  type RecordingColumns,
} from '@shimmerresearch/logandstream/capture';

/** What the screen shows. */
export interface CaptureState {
  readonly device: string | null;
  /** The Link figure: `BLE, MTU 247` or `Recorded`. */
  readonly link: string | null;
  readonly state: string;
  readonly identity: string | null;
  readonly battery: Battery | null;
  readonly status: DeviceStatus | null;
  readonly macAddress: string | null;
  readonly btVersion: string | null;
  readonly clock: string | null;
  readonly figures: readonly Figure[];
  readonly streaming: boolean;
  readonly recording: { readonly name: string; readonly rows: number } | null;
  readonly dataRate: string | null;
  readonly factoryTest: string | null;
  /** The command under way, or null. */
  readonly busy: string | null;
  readonly log: readonly string[];
}

/** A recording, ended: its file name and its text. */
export interface Recording {
  readonly name: string;
  readonly text: string;
  readonly rows: number;
}

const LOG_LINES = 200;
const now = (): number => performance.now();

export class CaptureController {
  private readonly lib: LogAndStream;
  private readonly onChange: (state: CaptureState) => void;
  private session: ShimmerSession | null = null;
  private figures: StreamFigures | null = null;
  private recorder: { name: string; columns: RecordingColumns; lines: string[]; rows: number } | null = null;
  private rateFrom: { bytes: number; elapsedMs: number } | null = null;
  private timer: ReturnType<typeof setInterval> | null = null;
  private s: CaptureState = {
    device: null,
    link: null,
    state: 'DISCONNECTED',
    identity: null,
    battery: null,
    status: null,
    macAddress: null,
    btVersion: null,
    clock: null,
    figures: [],
    streaming: false,
    recording: null,
    dataRate: null,
    factoryTest: null,
    busy: null,
    log: [],
  };

  constructor(lib: LogAndStream, onChange: (state: CaptureState) => void = () => {}) {
    this.lib = lib;
    this.onChange = onChange;
  }

  get state(): CaptureState {
    return this.s;
  }

  /** The session's samples received since the stream started, for a check. */
  get samples(): number {
    return this.figures?.samples ?? 0;
  }

  get connected(): boolean {
    return this.session !== null;
  }

  log(line: string): void {
    const at = new Date().toTimeString().slice(0, 8);
    this.set({ log: [`${at} ${line}`, ...this.s.log].slice(0, LOG_LINES) });
  }

  /** Opens `link` and runs the handshake: READY, or it throws why not. */
  async connect(link: Link): Promise<void> {
    if (this.session) await this.disconnect();
    const session = new ShimmerSession(this.lib, link, {
      onEvent: (e) => this.onEvent(e),
      onSample: (values) => this.onSample(values),
      onEnded: (why) => this.onEnded(why),
    });
    this.session = session;
    this.set({ device: link.name, link: link.description, state: 'CONNECTING' });
    await this.step('connect', async () => {
      try {
        await session.start();
      } catch (e) {
        this.session = null;
        throw e;
      }
      this.set({
        link: link.description,
        identity: session.identity,
        battery: session.battery,
        macAddress: session.macAddress,
      });
    });
  }

  async disconnect(): Promise<void> {
    const s = this.session;
    if (!s) return;
    if (this.s.streaming) await s.stopStreaming().catch(() => {});
    this.session = null;
    await s.close();
    this.endStream();
    this.set({ state: 'DISCONNECTED' });
    this.log('disconnected');
  }

  readBattery(): Promise<Battery> {
    return this.step('read battery', async (s) => {
      const b = await s.readBattery();
      this.set({ battery: b });
      return b;
    });
  }

  readStatus(): Promise<DeviceStatus> {
    return this.step('read status', async (s) => {
      const status = await s.readStatus();
      this.set({ status });
      return status;
    });
  }

  startStreaming(): Promise<void> {
    return this.step('start', async (s) => {
      this.figures = new StreamFigures(s.channels, s.samplingRate, now());
      this.set({ streaming: true });
      this.timer = setInterval(() => this.showFigures(), 250);
      await s.startStreaming();
    });
  }

  stopStreaming(): Promise<void> {
    return this.step('stop', async (s) => {
      await s.stopStreaming();
      this.endStream();
    });
  }

  /** Starts recording the stream, as shimmer-capture-web records it. */
  startRecording(): void {
    const s = this.session;
    if (!s || !this.s.streaming || this.recorder) return;
    const columns = recordingColumns(s.channels);
    const name = recordingName(s.identity, s.macAddress, Date.now());
    this.recorder = { name, columns, lines: [recordingHeader(columns)], rows: 0 };
    this.set({ recording: { name, rows: 0 } });
    this.log(`recording to ${name}: ${columns.columns.length + 2} columns`);
  }

  /** Ends the recording: its name and its text, to save or share. */
  stopRecording(): Recording | null {
    const r = this.recorder;
    if (!r) return null;
    this.recorder = null;
    this.set({ recording: null });
    this.log(`recorded ${r.rows} rows to ${r.name}`);
    return { name: r.name, text: r.lines.join(''), rows: r.rows };
  }

  setSamplingRate(hz: number): Promise<number> {
    return this.step(`sampling rate ${hz} Hz`, async (s) => {
      const r = await s.setSamplingRate(hz);
      this.log(`sampling rate: ${r.message} (${r.samplingRate} Hz)`);
      return r.samplingRate;
    });
  }

  dataRateTest(ms: number): Promise<void> {
    return this.step('the data-rate test', async (s) => {
      this.rateFrom = null;
      const r = await s.dataRateTest(ms);
      const steady = steadyKibPerS(this.rateFrom, r);
      this.set({
        dataRate:
          `${r.kibPerS.toFixed(1)} KiB/s average${Number.isFinite(steady) ? `, ${steady.toFixed(1)} steady` : ''}, ` +
          `${r.packets} packets, ${r.missingPackets} missing, ${r.droppedBytes} bytes dropped`,
      });
      this.log(`data-rate test: ${r.message}`);
    });
  }

  /** The factory test: 0 everything, 1 the LEDs, 2 the chips, 3 the LED states. */
  factoryTest(suite: number): Promise<string> {
    return this.step('the factory test', async (s) => {
      const r = await s.factoryTest(suite);
      const v = factoryVerdict(r);
      this.set({ factoryTest: v.text });
      this.log(`factory test: ${v.text}`);
      return v.text;
    });
  }

  readClock(): Promise<number> {
    return this.step('read clock', async (s) => {
      const ms = await s.readRealTimeClock();
      const offset = ms - Date.now();
      this.set({ clock: `${new Date(ms).toLocaleString()} (${offset >= 0 ? '+' : ''}${(offset / 1000).toFixed(1)} s)` });
      return ms;
    });
  }

  setClock(): Promise<void> {
    return this.step('set clock', async (s) => {
      await s.setRealTimeClock();
      const ms = await s.readRealTimeClock();
      this.set({ clock: new Date(ms).toLocaleString() });
    });
  }

  toggleLed(): Promise<boolean> {
    return this.step('toggle the red LED', async (s) => {
      await s.toggleLed();
      const status = await s.readStatus();
      this.set({ status });
      return status.redLedOn;
    });
  }

  readBtVersion(): Promise<string> {
    return this.step('read the Bluetooth module', async (s) => {
      const v = await s.readBluetoothModuleVersion();
      this.set({ btVersion: v });
      return v;
    });
  }

  /** Runs a command on the session, one at a time; logs and rethrows what goes wrong. */
  private async step<T>(what: string, run: (s: ShimmerSession) => Promise<T>): Promise<T> {
    const s = this.session;
    if (!s) throw new Error(`${what}: not connected`);
    if (this.s.busy) throw new Error(`${what}: ${this.s.busy} is under way`);
    this.set({ busy: what });
    try {
      return await run(s);
    } catch (e) {
      this.log(`${what} failed: ${e instanceof Error ? e.message : String(e)}`);
      throw e;
    } finally {
      this.set({ busy: null, state: this.session ? nameOf(State, this.session.state) ?? 'UNKNOWN' : 'DISCONNECTED' });
    }
  }

  private onEvent(e: Event): void {
    switch (e.type) {
      case EventType.STATE_CHANGED:
        this.set({ state: nameOf(State, e.state) ?? String(e.state) });
        break;
      case EventType.BATTERY:
        this.set({ battery: this.session?.battery ?? null });
        break;
      case EventType.DISCARDED:
        if (this.figures) this.figures.discarded++;
        this.log(`discarded: ${e.message}`);
        break;
      case EventType.DATA_RATE_PROGRESS:
        if (!this.rateFrom && e.dataRate.elapsedMs >= 1000) this.rateFrom = e.dataRate;
        break;
      case EventType.ERROR:
        this.log(`error: ${e.message}`);
        break;
      default:
        break;
    }
  }

  private onSample(values: Float64Array): void {
    this.figures?.sample(values, now());
    const r = this.recorder;
    if (r) {
      r.lines.push(recordingRow(r.columns, values, Date.now()));
      r.rows++;
    }
  }

  private onEnded(why: string): void {
    this.session = null;
    this.endStream();
    this.set({ state: 'DISCONNECTED' });
    this.log(`the session ended: ${why}`);
  }

  private endStream(): void {
    if (this.timer) clearInterval(this.timer);
    this.timer = null;
    this.showFigures();
    this.set({ streaming: false });
  }

  private showFigures(): void {
    const f = this.figures;
    const r = this.recorder;
    this.set({
      figures: f ? f.figures(now(), this.session?.samplingRate ?? NaN) : [],
      recording: r ? { name: r.name, rows: r.rows } : null,
    });
  }

  private set(change: Partial<CaptureState>): void {
    this.s = { ...this.s, ...change };
    this.onChange(this.s);
  }
}
