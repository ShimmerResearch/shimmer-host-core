/**
 * One device in Shimmer Capture (bindings/CAPTURE.md): its link, a session over it (ShimmerSession
 * over Bluetooth, DockSession over USB), and the latest of everything it reported, for the device
 * table, the plot and the files. The session does the protocol; this counts, records and logs. The
 * screen and the check drive the same commands.
 */


import {
  EventType,
  State,
  nameOf,
  startAutoReconnect,
  type AutoReconnect,
  type AutoReconnectResult,
  type Event,
  type HostCore,
  type Link,
  type ReconnectPolicy,
} from '@shimmerresearch/host-core';
import {
  configurationImageName,
  configurationReadVerdict,
  factoryVerdict,
  FACTORY_SUITES,
  MarkersView,
  hexRows,
  probeMarkersAndAudio,
  rawTimestampAt,
  readBackVerdict,
  writeChecked,
  type ConfigurationReadVerdict,
  type HexRow,
  type OpenedFile,
} from '@shimmerresearch/host-core/capture';
import type { ModuleUpdateResult } from '@shimmerresearch/host-core/if820';
import {
  DataRate,
  DeviceStatus,
  DockResult,
  DockSession,
  EventStreamResult,
  NamesResult,
  SdResult,
  ShimmerSession,
  planStreamResume,
  type Calibration,
  type CalibrationValues,
  type CalibrationWarning,
  type Channel,
  type Configuration,
  type DeviceIdentity,
} from '@shimmerresearch/host-core/logandstream';

import { ClockDrift, clockDifference, clockReading } from './clock';
import { imageSavedLine, loadImage, READ_CANCELLED, readQuestion } from './configImage';
import { editExgBank } from './exgCard';
import { deviceFileName, join, writeBytes, writeText } from './files';
import { newFigures, ReceptionStats, type DeviceFigures, type ReceptionPoint } from './figures';
import { LogLevel, type LogEntry } from './log';
import { SampleRing } from './plot';
import {
  reconnectBanner,
  reconnectedLine,
  reconnectFailedLine,
  reconnectLabel,
  reconnectRefusal,
  reconnectWaitBanner,
  recordingResumeLine,
  resumeLine,
  type RunningAtDrop,
} from './reconnect';
import { Recording } from './recording';

/** How a device is reached. */
export type Transport = 'BLE' | 'Recorded' | 'USB';

/** A device to connect: found by a scan, or the recorded sensor (on Bluetooth or on USB). */
export interface Target {
  /** Unique among the devices listed: the platform's BLE id, or `recorded`, `recorded-usb`. */
  readonly id: string;
  readonly name: string;
  readonly transport: Transport;
  /** A new link to it, which the session opens. */
  readonly makeLink: () => Link;
}

/** What the dock protocol cannot do, and why: each control greyed out over USB says so. */
export const NOT_OVER_USB = {
  status: 'not over USB: the dock protocol has no status read',
  stream: 'not over USB: the dock protocol cannot stream; connect over BLE',
  samplingRate: 'over USB, set the sampling rate in Configure',
  dataRate: 'not over USB: the data-rate test measures a Bluetooth link',
  logging: 'not over USB: the sensor does not log while docked or on USB',
  sdConfig: "not over USB: the dock protocol has no command for the SD card's configuration file",
  calibration: 'not over USB: the dock protocol reaches no calibration dump',
  sdCard: "not over USB: the SD card is read over Bluetooth; on USB it is the computer's drive",
  led: 'not over USB: the dock protocol has no LED command',
  reboot:
    'not over USB: the reboot on disconnect is a Bluetooth command; the sensor takes new names at its next Bluetooth start',
  markers: 'not over USB: the event markers and audio recording are reached over Bluetooth; the dock protocol has none of it',
  module: 'only over BLE',
} as const;
export type BluetoothOnly = keyof typeof NOT_OVER_USB;

export type Session = ShimmerSession | DockSession;

/** The app's clock, in seconds. */
export const appSeconds = (): number => performance.now() / 1000;

/** The plot's ring holds this many seconds at the device's rate. */
const RING_SECONDS = 32;

/** What a device is given beside its target. */
export interface DeviceOptions {
  readonly onChange: () => void;
  readonly onLog: (entry: LogEntry) => void;
  readonly folder: () => string;
  /** The setting, Reconnect automatically if the link drops, read at each drop; on if not given. */
  readonly autoReconnect?: () => boolean;
  /** The reconnect's waits, for a test; the library's default if not given. */
  readonly reconnectPolicy?: ReconnectPolicy;
}

export class Device {
  readonly target: Target;
  readonly f: DeviceFigures;
  session: Session | null = null;
  ring = new SampleRing(1);
  /** The event markers and audio view: what the probes said, the markers and the two statuses. */
  readonly markers = new MarkersView();
  private readonly lib: HostCore;
  private readonly onChange: () => void;
  private readonly onLog: (entry: LogEntry) => void;
  private readonly folder: () => string;
  private stats = new ReceptionStats();
  private lastWindow: ReceptionPoint | null = null;
  private recording: Recording | null = null;
  private driftTimer: ReturnType<typeof setInterval> | null = null;
  private clockBusy = false;
  private steadyFrom: DataRate | null = null;
  private index = { timestamp: -1, arrival: -1, prr: -1, battery: -1 };
  /** The stream's raw Timestamp, from which the event markers are placed on the plot; -1 for none. */
  private rawAt = -1;
  private cancelUpdate: AbortController | null = null;
  /** The session ended while the module's update ran: said once it has ended. */
  private endDuringUpdate: string | null = null;
  private readonly autoReconnect: () => boolean;
  private readonly reconnectPolicy: ReconnectPolicy;
  /** The automatic reconnect under way, if one. */
  private reconnectRun: AutoReconnect | null = null;
  /** Each of the reconnect's tries, by its number: the session it made. */
  private readonly tries = new Map<number, Session>();
  /** The session that connected and answered its handshake: only its drop is reconnected. */
  private established: Session | null = null;
  /** Streaming to this app, as the session's states last said: kept through a drop. */
  private wasStreaming = false;
  /** The module's update ran on this connection, so the drop that follows is its own. */
  private moduleDropped = false;
  /** The user cancelled a reconnect or disconnected: until the next connect they start. */
  private reconnectCancelled = false;
  /** The copy the app held before the last Read from device, for the image's marks; null once a
   * write, or a new connection, has replaced what it was compared with. */
  private heldBeforeRead: Uint8Array | null = null;

  constructor(lib: HostCore, target: Target, options: DeviceOptions) {
    this.lib = lib;
    this.target = target;
    this.onChange = options.onChange;
    this.onLog = options.onLog;
    this.folder = options.folder;
    this.autoReconnect = options.autoReconnect ?? (() => true);
    this.reconnectPolicy = options.reconnectPolicy ?? {};
    this.f = newFigures(target.name, target.transport);
  }

  get overUsb(): boolean {
    return this.target.transport === 'USB';
  }

  get channels(): readonly Channel[] {
    const s = this.session;
    return s instanceof ShimmerSession && this.f.hardware ? s.channels : [];
  }

  /** Why a Bluetooth-only command cannot run on this device; null if it can. */
  usbBlocks(what: BluetoothOnly): string | null {
    return this.overUsb ? NOT_OVER_USB[what] : null;
  }

  say(level: LogLevel, text: string): void {
    this.onLog({ time: Date.now(), device: this.target.name, level, text });
  }

  // --- Connecting ----------------------------------------------------------------------------------

  /** Opens the link and runs the handshake (over USB, identifies the device); throws if either fails.
   * A connect the user starts ends a cancelled reconnect's hold; a reconnect's try is this too. */
  async connect(): Promise<void> {
    if (this.reconnectRun === null) this.reconnectCancelled = false;
    Object.assign(this.f, { connecting: true, ended: false, lastError: null, state: 'CONNECTING' });
    this.onChange();
    this.say(LogLevel.INFO, `connecting over ${this.target.transport}`);
    const link = this.target.makeLink();
    // A session's reports count only while it is this device's: a reconnect's try that was given up
    // on is closed, and what it still says must not reach the try after it.
    const mine = (): boolean => this.session === s;
    const s: Session = this.overUsb
      ? new DockSession(this.lib, link, { onEvent: (e) => void (mine() && this.onEvent(e)), onEnded: (why) => void (mine() && this.onEnded(why)) })
      : new ShimmerSession(this.lib, link, {
          onEvent: (e) => void (mine() && this.onEvent(e)),
          onSample: (v) => void (mine() && this.onSample(v)),
          onEnded: (why) => void (mine() && this.onEnded(why)),
        });
    this.session = s;
    this.established = null;
    this.f.configurationImage = null;
    this.heldBeforeRead = null;
    this.wasStreaming = false;
    this.moduleDropped = false;
    try {
      await s.start();
      this.f.link = link.description;
      this.f.macAddress = s.macAddress;
      this.f.rateHz = s.samplingRate;
      this.f.hardware = s.identity;
      this.say(LogLevel.INFO, `ready: ${s.identity ?? 'identified'}`);
      // The library's calibration warnings, once per connection.
      for (const w of s.calibrationWarnings) this.say(LogLevel.WARNING, w.message);
      if (s instanceof ShimmerSession) {
        this.f.batteryDetail = s.battery;
        // Asked once, at READY, over Bluetooth: whether the firmware records audio and has the
        // event markers. Neither changes the device, and they decide which settings its
        // configuration has, so a view takes the configuration once this has connected.
        try {
          await probeMarkersAndAudio(s);
        } catch (e) {
          if (s.state !== State.READY) throw e;
          this.say(LogLevel.WARNING, `event markers and audio: ${errorText(e)}`);
        }
      }
      if (!mine()) throw new Error('the try was abandoned');
      this.established = s;
    } catch (e) {
      if (mine()) {
        this.f.ended = true;
        this.f.lastError = errorText(e);
        this.say(LogLevel.ERROR, `did not connect: ${this.f.lastError}`);
      }
      await s.close().catch(() => {});
      throw e;
    } finally {
      if (mine()) {
        this.f.connecting = false;
        this.syncState();
        this.onChange();
      }
    }
  }

  /** Stops a stream, then closes the session and its link. A module update under way is cancelled.
   * While a reconnect runs, this is its Cancel. */
  async disconnect(): Promise<void> {
    if (this.reconnectRun !== null) return this.cancelReconnect();
    const s = this.session;
    if (!s || this.f.ended) return;
    this.reconnectCancelled = true;
    this.cancelUpdate?.abort();
    if (s instanceof ShimmerSession && s.state === State.STREAMING) await s.stopStreaming().catch(() => {});
    await this.closeRecording('disconnected');
    this.endDrift('disconnected');
    await s.close().catch(() => {});
    this.f.ended = true;
    this.f.state = 'DISCONNECTED';
    this.say(LogLevel.INFO, 'disconnected');
    this.onChange();
  }

  // --- The session's reports -------------------------------------------------------------------------

  private onEvent(e: Event): void {
    const s = this.session;
    // Every sample comes here before onSample, and every SD chunk before its download's onData:
    // neither changes what the screen shows by itself, which the model's tick redraws.
    if (!s || e.type === EventType.SAMPLE || e.type === EventType.SD_DATA) return;
    // A record is listed in the view, not logged: a TTL input can send many.
    if (s instanceof ShimmerSession) this.markers.onEvent(e, s);
    switch (e.type) {
      case EventType.STATE_CHANGED:
        // A reconnect's banner is up from the drop: the state the lost link leaves does not replace it.
        this.f.state = this.f.ended && this.f.reconnect !== null ? 'RECONNECTING' : (nameOf(State, e.state) ?? String(e.state));
        if (e.state === State.STREAMING) {
          this.stats = new ReceptionStats(s.samplingRate, appSeconds());
          this.lastWindow = null;
          this.ring = new SampleRing((Number.isFinite(s.samplingRate) ? s.samplingRate : 51.2) * RING_SECONDS);
          this.rawAt = s instanceof ShimmerSession ? rawTimestampAt(s.channels) : -1;
        }
        if (e.state === State.STREAMING) this.wasStreaming = true;
        else if (e.state === State.READY) this.wasStreaming = false;
        if (e.state === State.READY && this.recording) void this.closeRecording('the stream stopped');
        break;
      case EventType.INITIALISED:
        Object.assign(this.f, { hardware: e.message, rateHz: s.samplingRate, macAddress: s.macAddress });
        if (s instanceof ShimmerSession) {
          const at = (name: string): number => s.protocol.channelIndex(name);
          this.index = { timestamp: at('Timestamp'), arrival: at('System_Timestamp'), prr: at('Packet_Reception_Rate_Trial'), battery: at('Batt_Percentage') };
        }
        break;
      case EventType.BATTERY:
        this.f.batteryDetail = e.battery;
        this.f.battery = e.battery.percent;
        this.say(LogLevel.INFO, `battery: ${e.message}`);
        break;
      case EventType.STATUS:
        this.f.status = DeviceStatus.of(e);
        this.say(LogLevel.INFO, `status: ${e.message}`);
        break;
      case EventType.ERROR:
        this.f.errors++;
        this.f.lastError = e.message;
        this.say(LogLevel.ERROR, e.message);
        break;
      case EventType.DISCARDED:
        this.say(LogLevel.WARNING, `discarded: ${e.message}`);
        break;
      case EventType.LINK_LOST:
        this.f.linkLost++;
        this.say(LogLevel.WARNING, `link lost: ${e.message}`);
        break;
      case EventType.DATA_RATE_PROGRESS:
        this.dataRate(DataRate.of(e));
        break;
      case EventType.DATA_RATE_RESULT:
        this.dataRate(DataRate.of(e));
        this.f.dataRateMessage = e.message;
        this.say(LogLevel.INFO, `data rate: ${e.message}`);
        break;
      case EventType.CONFIGURATION_RESULT: {
        const complete = e.values[0] !== 0;
        Object.assign(this.f, {
          configurationResult: e.message,
          configurationComplete: complete,
          configurationWrites: this.f.configurationWrites + 1,
          rateHz: s.samplingRate,
        });
        this.say(complete ? LogLevel.INFO : LogLevel.WARNING, `configuration: ${e.message}`);
        break;
      }
      case EventType.LOGGING_RESULT:
      case EventType.COMMAND_RESULT:
        this.say(e.values[0] !== 0 ? LogLevel.INFO : LogLevel.WARNING, e.message);
        break;
      case EventType.SD_RESULT: {
        const sd = SdResult.of(e);
        if (sd.status === null && !sd.complete) this.say(LogLevel.WARNING, `SD card: ${e.message}`);
        break;
      }
      case EventType.NAMES_RESULT:
        this.say(NamesResult.of(e).complete ? LogLevel.INFO : LogLevel.WARNING, `names: ${e.message}`);
        break;
      case EventType.DOCK_RESULT:
        if (!DockResult.of(e).complete) this.say(LogLevel.WARNING, `dock: ${e.message}`);
        break;
      case EventType.AUDIO_SUPPORT:
        this.say(LogLevel.INFO, e.message);
        break;
      case EventType.EVENT_STREAM_RESULT:
        this.say(EventStreamResult.of(e).complete ? LogLevel.INFO : LogLevel.WARNING, e.message);
        break;
      case EventType.EVENT_CHANNEL_STATUS:
        this.say(LogLevel.INFO, `event status: ${e.message}`);
        break;
      case EventType.AUDIO_STATUS:
        this.say(LogLevel.INFO, `audio status: ${e.message}`);
        break;
      default:
        break;
    }
    this.onChange();
  }

  private dataRate(r: DataRate): void {
    this.f.dataRate = `${r.kibPerS.toFixed(1)} KiB/s, ${r.packets} packets, ${r.missingPackets} missing, ${r.droppedBytes} bytes dropped`;
    const from = this.steadyFrom;
    if (!from && r.elapsedMs >= 1000) this.steadyFrom = r;
    else if (from && r.elapsedMs > from.elapsedMs)
      this.f.dataRateSteadyKiBs = (r.bytes - from.bytes) / 1024 / ((r.elapsedMs - from.elapsedMs) / 1000);
  }

  private onSample(values: Float64Array): void {
    const now = appSeconds();
    const at = (i: number): number => (i >= 0 ? values[i]! : NaN);
    this.stats.sample(at(this.index.timestamp), at(this.index.arrival), now);
    const prr = at(this.index.prr);
    if (!Number.isNaN(prr)) this.f.prr = prr;
    const battery = at(this.index.battery);
    if (!Number.isNaN(battery)) this.f.battery = battery;
    this.ring.append(now, values);
    // The latest sample on the plot's time axis, from which each event record is placed.
    if (this.rawAt >= 0) this.markers.plot.sample(values[this.rawAt]!, now);
    const r = this.recording;
    if (r) {
      r.append(values, Date.now());
      this.f.recordedRows = r.rows;
    }
  }

  private onEnded(why: string): void {
    // The module's update drops the link itself when it stalls, and reconnects: the end waits.
    if (this.f.updatingModule) {
      this.endDuringUpdate = why;
      this.say(LogLevel.INFO, `the link ended (${why}); the module's update goes on`);
      return;
    }
    if (this.reconnectRun !== null) {
      // One of the reconnect's own tries lost the link part-way through its handshake: the try
      // fails, and the reconnect goes on.
      this.say(LogLevel.WARNING, `the link dropped again while reconnecting (${why})`);
      return;
    }
    // What was running, for the reconnect to put back: read before the end closes the recording.
    const before: RunningAtDrop = {
      streaming: this.wasStreaming,
      sdLogging: this.f.status?.sdLogging === true,
      recording: this.recording !== null,
    };
    const refusal = this.reconnectRefusal;
    this.ended(why);
    if (refusal === null) this.startReconnect(before, why);
  }

  // --- Reconnecting automatically ----------------------------------------------------------------------
  //
  // bindings/CAPTURE.md, "Reconnecting automatically". The library plans it (`startAutoReconnect`,
  // over its `Reconnector`, C ABI 33): when to try, when a try has run too long, when to give up.
  // A try is `connect()`, the connect the buttons run, on the target this device kept; what comes
  // back is the library's plan (`planStreamResume`) from the status read once the handshake is done.

  /** A reconnect is under way: Disconnect is its Cancel, and the connect buttons are held. */
  get reconnecting(): boolean {
    return this.reconnectRun !== null;
  }

  /** Why a drop of this device's link now would not be reconnected; null if it would be. */
  get reconnectRefusal(): string | null {
    return reconnectRefusal({
      setting: this.autoReconnect(),
      transport: this.target.transport,
      established: this.established !== null && this.established === this.session,
      moduleUpdate: this.moduleDropped || this.f.updatingModule,
      cancelled: this.reconnectCancelled,
    });
  }

  private banner(text: string | null): void {
    this.f.reconnect = text;
    if (text !== null && this.f.ended) this.f.state = 'RECONNECTING';
    this.onChange();
  }

  private startReconnect(before: RunningAtDrop, why: string): void {
    const label = reconnectLabel(this.target.transport);
    this.say(LogLevel.WARNING, `the link dropped (${why}); reconnecting over ${label} automatically, Cancel stops it`);
    this.tries.clear();
    const run = startAutoReconnect(this.lib, {
      policy: this.reconnectPolicy,
      attempt: async ({ attempt }) => {
        this.banner(reconnectBanner(label, attempt));
        const connecting = this.connect();
        // connect() has made its session by now: kept by the try's number, to release it.
        if (this.session) this.tries.set(attempt, this.session);
        await connecting;
      },
      abandon: ({ attempt, reason, late }) => this.abandonTry(attempt, reason, late),
      onAttemptFailed: ({ attempt, error, timedOut, nextDelayMs }) => {
        this.say(LogLevel.INFO, reconnectFailedLine(attempt, error, timedOut, nextDelayMs));
        if (nextDelayMs !== null) this.banner(reconnectWaitBanner(attempt, timedOut, nextDelayMs));
      },
    });
    this.reconnectRun = run;
    this.banner(reconnectBanner(label));
    void run.done.then((result) => this.reconnectDone(result, before));
  }

  /** Releases a try the reconnect gave up on (its session closed, which over BLE disconnects the
   * device and so ends a connect that never settles), or closes the link of one that came back
   * after it was given up on. */
  private abandonTry(attempt: number, reason: string, late: boolean): void {
    const s = this.tries.get(attempt) ?? null;
    this.say(
      LogLevel.INFO,
      late
        ? `reconnect try ${attempt} connected after it was given up on; closing that link`
        : `reconnect try ${attempt} ${reason === 'timeout' ? 'took too long' : 'cancelled'}; releasing it`,
    );
    if (!s) return;
    if (this.session === s) {
      // No longer this device's: nothing it says from here on counts.
      this.established = null;
      Object.assign(this.f, { connecting: false, ended: true, state: this.reconnectRun ? 'RECONNECTING' : 'DISCONNECTED' });
    }
    void s.close().catch(() => {});
    this.onChange();
  }

  /** Ends the reconnect for good: the try under way is released, and a link it makes after this is
   * closed. Nothing is reconnected until the user connects again. */
  cancelReconnect(): void {
    this.reconnectCancelled = true;
    this.reconnectRun?.cancel();
  }

  private async reconnectDone(result: AutoReconnectResult, before: RunningAtDrop): Promise<void> {
    this.reconnectRun = null;
    this.tries.clear();
    this.banner(null);
    if (result.outcome === 'cancelled') {
      this.say(LogLevel.INFO, 'automatic reconnect cancelled');
      const s = this.session;
      if (s && !this.f.ended) await s.close().catch(() => {});
      Object.assign(this.f, { connecting: false, ended: true, state: 'DISCONNECTED' });
      this.onChange();
      return;
    }
    if (result.outcome !== 'connected') {
      const why = result.lastError === undefined || result.lastError === null ? '' : `: ${errorText(result.lastError)}`;
      this.f.state = 'DISCONNECTED';
      this.f.lastError = 'the sensor did not come back; connect again by hand';
      this.say(LogLevel.ERROR, `automatic reconnect gave up${why}. The sensor did not come back: connect again by hand`);
      this.onChange();
      return;
    }
    this.say(LogLevel.INFO, reconnectedLine(result.attempts, result.elapsedMs));
    await this.resumeAfterReconnect(before);
  }

  /** Puts back what was running when the link dropped, as the library plans it from what the sensor
   * says now. */
  private resumeAfterReconnect(before: RunningAtDrop): Promise<unknown> {
    return this.bt('resuming after the reconnect', 'stream', async (s) => {
      let status: Awaited<ReturnType<ShimmerSession['readStatus']>> | null = null;
      try {
        status = await s.readStatus();
      } catch (e) {
        this.say(LogLevel.WARNING, `could not read the sensor's status (${errorText(e)}), so what it still does is not known`);
        if (before.streaming && before.sdLogging) {
          this.say(LogLevel.WARNING, 'could not read whether the SD log is still running, so only the stream is restarted');
        }
      }
      const action = planStreamResume(this.lib, { streaming: before.streaming, sdLogging: before.sdLogging }, status);
      const said = resumeLine(action, before);
      this.say(said.warn ? LogLevel.WARNING : LogLevel.INFO, said.text);
      if (action !== 'none') {
        await (action === 'startStreamingAndLogging' ? s.startStreamingAndLogging() : s.startStreaming());
        // The status read at the reconnect said the sensor was not yet streaming: read again now.
        await s.readStatus().catch(() => {});
      }
      if (before.recording) {
        const again = recordingResumeLine(this.streaming);
        this.say(again.warn ? LogLevel.WARNING : LogLevel.INFO, again.text);
        // The file closed with the link, whole. The app writes its own files, so the new one is
        // begun now.
        if (this.streaming) this.startRecording();
      }
    });
  }

  private ended(why: string): void {
    this.f.ended = true;
    this.f.lastError = why;
    this.f.state = 'DISCONNECTED';
    void this.closeRecording('the session ended');
    this.endDrift('the session ended');
    this.say(LogLevel.WARNING, `ended: ${why}`);
    this.onChange();
  }

  private syncState(): void {
    const s = this.session;
    if (s && !this.f.ended) this.f.state = nameOf(State, s.state) ?? String(s.state);
  }

  // --- Figures ---------------------------------------------------------------------------------------

  /** The figures now, with the reception counted to this moment. */
  figures(): DeviceFigures {
    this.syncState();
    const f = this.f;
    const st = this.stats;
    Object.assign(f, {
      samples: st.samples,
      missing: st.missing,
      reception: st.reception,
      delayMs: st.delayMs,
      worstDelayMs: st.worstDelayMs,
      rxPerSecond: this.lastWindow ? (this.lastWindow.seconds > 0 ? this.lastWindow.samples / this.lastWindow.seconds : 0) : 0,
    });
    const last = st.lastReceived;
    f.sinceLastMs = last === null ? null : (appSeconds() - last) * 1000;
    f.stalled = this.streaming && last !== null && appSeconds() - last > 1;
    return f;
  }

  /** Ends the Reception chart's window: its point. */
  endWindow(): ReceptionPoint {
    return (this.lastWindow = this.stats.endWindow(appSeconds()));
  }

  get connected(): boolean {
    return this.session !== null && !this.f.ended && !this.f.connecting;
  }

  get ready(): boolean {
    return this.connected && this.session!.state === State.READY;
  }

  get streaming(): boolean {
    return this.connected && this.session!.state === State.STREAMING;
  }

  // --- Commands --------------------------------------------------------------------------------------

  /** Runs a command on the session, one at a time; logs what goes wrong and returns null for it. */
  private async run<T>(what: string, body: (s: Session) => Promise<T>, hold = true): Promise<T | null> {
    const s = this.session;
    if (!s || this.f.ended) {
      this.say(LogLevel.WARNING, `${what}: not connected`);
      return null;
    }
    if (hold && this.f.busy) {
      this.say(LogLevel.WARNING, `${what}: ${this.f.busy} is under way`);
      return null;
    }
    if (hold) this.f.busy = what;
    this.onChange();
    try {
      return await body(s);
    } catch (e) {
      this.say(LogLevel.ERROR, `${what}: ${errorText(e)}`);
      return null;
    } finally {
      if (hold) this.f.busy = null;
      this.syncState();
      this.onChange();
    }
  }

  /** A Bluetooth session's command; over USB, refused saying why. */
  private bt<T>(what: string, only: BluetoothOnly, body: (s: ShimmerSession) => Promise<T>, hold = true): Promise<T | null> {
    return this.run(
      what,
      async (s) => {
        if (!(s instanceof ShimmerSession)) throw new Error(NOT_OVER_USB[only]);
        return body(s);
      },
      hold,
    );
  }

  readBattery(): Promise<unknown> {
    return this.run('read battery', async (s) => {
      const b = await s.readBattery();
      // The dock reports none as an event: shown from the result.
      if (s instanceof DockSession) {
        this.f.batteryDetail = b;
        this.f.battery = b.percent;
        this.say(LogLevel.INFO, `battery: ${b.volts.toFixed(2)} V, ${b.percent < 0 ? 'not a battery' : `${b.percent.toFixed(0)} %`}`);
      }
      return b;
    });
  }

  readStatus(): Promise<unknown> {
    return this.bt('read status', 'status', (s) => s.readStatus());
  }

  startStreaming(): Promise<unknown> {
    return this.bt('start', 'stream', (s) => s.startStreaming());
  }

  stopStreaming(): Promise<unknown> {
    return this.bt('stop', 'stream', (s) => s.stopStreaming());
  }

  setSamplingRate(hz: number): Promise<unknown> {
    return this.bt(`sampling rate ${hz} Hz`, 'samplingRate', (s) => {
      this.f.configurationResult = `writing ${hz} Hz`;
      return s.setSamplingRate(hz);
    });
  }

  /** The configuration the device holds, to edit; null before the handshake. */
  editConfiguration(): Configuration | null {
    return this.f.ended ? null : (this.session?.editConfiguration() ?? null);
  }

  /** Read from device: reads the device's whole configuration again and replaces the copy held
   * (the library's `readConfiguration`, C ABI 34; over USB the dock's own read), then says which
   * bytes differ from what was held. A view takes its edit again from the new copy, so where the
   * edit has `unsaved` bytes changed `confirm` is asked first, and nothing is read on a no. The
   * verdict, or null if it was not read. Nothing is written. */
  readConfiguration(unsaved = 0, confirm: (question: string) => boolean | Promise<boolean> = () => false): Promise<ConfigurationReadVerdict | null> {
    return this.run('reading the configuration from the device', async (s) => {
      const question = readQuestion(unsaved);
      if (question !== null && !(await confirm(question))) {
        this.say(LogLevel.INFO, READ_CANCELLED);
        return null;
      }
      const before = Uint8Array.from(s.configuration);
      if (s instanceof DockSession) await s.readConfiguration();
      else {
        const r = await s.readConfiguration();
        if (!r.complete) throw new Error(r.message);
      }
      const verdict = configurationReadVerdict(before, s.configuration);
      this.heldBeforeRead = before;
      Object.assign(this.f, { configurationImage: verdict, configurationReads: this.f.configurationReads + 1, rateHz: s.samplingRate });
      this.say(verdict.tone === 'ok' ? LogLevel.INFO : verdict.tone === 'err' ? LogLevel.ERROR : LogLevel.WARNING, verdict.text);
      return verdict;
    });
  }

  // --- The configuration image ----------------------------------------------------------------------

  /** The working image, `edit`'s bytes, as rows of hex: a byte that differs from the device's own
   * marked changed, and after a Read from device the bytes that read found different marked too. */
  imageRows(edit: Configuration): HexRow[] {
    return hexRows(edit.bytes, this.deviceConfiguration, this.heldBeforeRead);
  }

  /** Save .bin: the working image, `edit`'s bytes as edited (not as the sensor holds them), written
   * to the app's folder under the name every app gives it; its path. */
  async saveConfigurationImage(edit: Configuration): Promise<string> {
    const s = this.session;
    if (!s || this.f.ended) throw new Error('not connected');
    const bytes = Uint8Array.from(edit.bytes);
    const name = configurationImageName(s.identity, s.macAddress, Date.now());
    const path = join(this.folder(), name);
    try {
      await writeBytes(path, bytes);
    } catch (e) {
      this.say(LogLevel.ERROR, `the configuration image was not saved: ${errorText(e)}`);
      throw e;
    }
    this.say(LogLevel.INFO, imageSavedLine(name, bytes.length));
    return path;
  }

  /** Load .bin: a file's bytes as the working image, in the edit's place, for the view to take: a
   * new configuration of them for this device, or null, saying why, for a file of another length
   * than this device's configuration or one the library does not take. Nothing reaches the device:
   * the image is written only by Write. */
  loadConfigurationImage(name: string, bytes: Uint8Array): Configuration | null {
    const id = this.deviceIdentity;
    const s = this.session;
    if (!id || !s) {
      this.say(LogLevel.WARNING, `${name}: not connected`);
      return null;
    }
    const firmware = s instanceof ShimmerSession ? { eventChannel: s.eventChannel, audio: s.audio } : {};
    const loaded = loadImage(this.lib, name, bytes, this.deviceConfiguration, id, firmware);
    this.say(loaded.refusal === null ? LogLevel.INFO : LogLevel.ERROR, loaded.text);
    this.f.configurationImage = loaded.refusal === null ? null : { tone: 'err', text: loaded.text };
    this.onChange();
    return loaded.edit;
  }

  /** After a write that completed: the configuration as the device now holds it, read back, against
   * what was written, apart from the bytes the firmware rewrites (the library's
   * `configRewrittenRanges`). Shown in the image's banner and logged. */
  private readBack(s: Session, written: Uint8Array): void {
    const verdict = readBackVerdict(written, s.configuration, s.configRewrittenRanges);
    this.heldBeforeRead = null;
    this.f.configurationImage = verdict;
    this.say(verdict.tone === 'ok' ? LogLevel.INFO : LogLevel.ERROR, verdict.text);
  }

  /** The configuration bytes the device holds. */
  get deviceConfiguration(): Uint8Array {
    return this.session?.configuration ?? new Uint8Array(0);
  }

  /** The device's hardware, firmware and expansion board, as the handshake read them; null before. */
  get deviceIdentity(): DeviceIdentity | null {
    const s = this.session;
    if (!s || this.f.ended) return null;
    return s instanceof ShimmerSession ? s.deviceIdentity : s.protocol.deviceIdentity;
  }

  /** What to tell a person about the device's calibrations (the library's `calibrationWarnings`: a
   * Shimmer3 still on the pre-2025 low-noise accelerometer default); empty before the handshake. */
  get calibrationWarnings(): CalibrationWarning[] {
    const s = this.session;
    return s && !this.f.ended && this.f.hardware ? s.calibrationWarnings : [];
  }

  /** Chip `chip`'s ExG register bank of `edit` set from hex (bindings/CAPTURE.md, "The ExG card"):
   * a new configuration of the edited bytes for this device, `identity` if given, else the
   * device's own. Throws, changing nothing, for hex that is not 10 bytes; `edit` is left open. */
  editExgBank(edit: Configuration, chip: number, text: string, identity?: Omit<DeviceIdentity, 'firmwareIdentifier'>): Configuration {
    const id = identity ?? this.deviceIdentity;
    if (!id) throw new Error('the device has not been identified');
    const s = this.session;
    const firmware = s instanceof ShimmerSession ? { eventChannel: s.eventChannel, audio: s.audio } : {};
    return editExgBank(this.lib, edit, id, chip, text, firmware);
  }

  /** The device's calibrations, each sensor and range, as the library last read them; none over USB. */
  get calibrations(): Calibration[] {
    const s = this.session;
    return !this.f.ended && s instanceof ShimmerSession && this.f.hardware ? s.calibrations : [];
  }

  /** Writes an edit of the device's configuration. Over Bluetooth the firmware's own checks are made
   * on it first (what the device would correct when it takes it, so that what is written is what
   * reads back; how many bytes they changed is in the figures); where its Audio Recording then
   * keeps raw audio and the device's own configuration does not already, `confirmSpeech` is asked,
   * and nothing is written on a no; then the ExG registers if they changed, which the chips take
   * from their own command, then the configuration, read back. Over USB there are no such checks:
   * the registers go as configuration bytes, the changed 128-byte chunks written and read back.
   * Either way, what a complete write read back is compared with what was written (`readBack`). */
  writeConfiguration(edit: Configuration, confirmSpeech: (question: string) => boolean | Promise<boolean> = () => false): Promise<unknown> {
    return this.run('configuration', async (s) => {
      this.f.configurationResult = 'writing the configuration';
      this.f.configurationImage = null;
      if (s instanceof ShimmerSession) {
        // What goes out is the edit once the firmware's checks have corrected it: kept from then,
        // since a view takes a new edit when the write ends.
        let written: Uint8Array | null = null;
        const w = await writeChecked(this.lib, s, edit, confirmSpeech, (corrected) => {
          written = Uint8Array.from(edit.bytes);
          this.f.firmwareChecks = corrected;
          this.say(LogLevel.INFO, `the firmware's checks changed ${corrected} byte(s) of the edit`);
        });
        if (w.result === null) {
          this.f.configurationResult = 'not written: its Audio Recording keeps raw audio, and the answer was no';
          this.say(LogLevel.INFO, `the configuration was ${this.f.configurationResult}`);
        } else if (w.result.complete && written !== null) this.readBack(s, written);
        return w.result;
      }
      const written = Uint8Array.from(edit.bytes);
      const r = await s.writeConfiguration(written);
      if (s instanceof DockSession) {
        // Over USB the result is the call's: counted here as the event counts it over Bluetooth.
        Object.assign(this.f, {
          configurationResult: r.message,
          configurationComplete: r.complete,
          configurationWrites: this.f.configurationWrites + 1,
          rateHz: s.samplingRate,
        });
        this.say(r.complete ? LogLevel.INFO : LogLevel.WARNING, `configuration: ${r.message}`);
        if (r.complete) this.readBack(s, written);
      }
      return r;
    });
  }

  // --- Event markers and audio recording --------------------------------------------------------------

  /** Turns the event markers on or off on this connection, from READY and where the firmware said
   * it has them. On, the device sends every button and TTL record, whatever it is doing, the
   * inputs' state first, until they are turned off or the link drops. */
  setEventStream(on: boolean): Promise<unknown> {
    return this.bt(on ? 'event markers on' : 'event markers off', 'markers', (s) => {
      const why = this.markers.eventsBlocked;
      if (why !== null) throw new Error(why);
      return s.setEventStream(on);
    });
  }

  /** Reads the event channel's status, shown in the library's words. */
  readEventStatus(): Promise<unknown> {
    return this.bt('read event status', 'markers', (s) => {
      const why = this.markers.eventsBlocked;
      if (why !== null) throw new Error(why);
      return s.readEventChannelStatus();
    });
  }

  /** Reads the audio recorder's status, shown in the library's words. */
  readAudioStatus(): Promise<unknown> {
    return this.bt('read audio status', 'markers', (s) => {
      const why = this.markers.audioBlocked;
      if (why !== null) throw new Error(why);
      return s.readAudioStatus();
    });
  }

  /** Empties the list of event markers, and the count of those the link lost. */
  clearMarkers(): void {
    this.markers.markers.clear();
    this.onChange();
  }

  /** Empties the plot: its samples, and the event markers on it. */
  clearPlot(): void {
    this.ring.clear();
    this.markers.plot.clear();
    this.onChange();
  }

  /** Saves every event record listed since the list was cleared as CSV in the app's folder, where a
   * recording is saved; its path. */
  async saveMarkersCsv(): Promise<string> {
    const m = this.markers.markers;
    if (m.records.length === 0) throw new Error('no event records to save');
    const { name, text } = m.csv(Date.now());
    const path = join(this.folder(), name);
    await writeText(path, text);
    this.say(LogLevel.INFO, `saved ${m.records.length} event record(s) to ${name}`);
    return path;
  }

  /** Opens a file from this host in the event markers and audio view: an event file, a WAV or a
   * fingerprint file, read whole by the library; an event file's records in place of the list. */
  openMarkersFile(name: string, bytes: Uint8Array): OpenedFile {
    const f = this.markers.openFile(this.lib, name, bytes);
    if (f.refusal !== null) this.say(LogLevel.WARNING, `${name} not read: ${f.refusal}`);
    else this.say(LogLevel.INFO, `opened ${name}: ${f.kind === 'event file' ? `an event file, ${f.records.length - 1} record(s)` : `a ${f.kind}`}`);
    this.onChange();
    return f;
  }

  /** Writes one sensor's calibration at one range, as the Java driver writes one; read back. */
  writeCalibration(sensorId: number, range: number, values: CalibrationValues): Promise<unknown> {
    return this.bt('calibration', 'calibration', (s) => {
      this.f.configurationResult = 'writing the calibration';
      return s.writeCalibration(sensorId, range, values.offset, values.sensitivity, values.alignment);
    });
  }

  dataRateTest(seconds: number): Promise<unknown> {
    return this.bt('data-rate test', 'dataRate', (s) => {
      Object.assign(this.f, { dataRate: 'starting', dataRateMessage: null, dataRateSteadyKiBs: null });
      this.steadyFrom = null;
      return s.dataRateTest(seconds * 1000);
    });
  }

  /** Runs the firmware's factory self-test with one of its suites: the device answers nothing else
   * until its report ends, and it cannot be stopped. */
  factoryTest(suite: number): Promise<unknown> {
    const name = FACTORY_SUITES[suite] ?? `suite ${suite}`;
    return this.run(`the factory test (${name})`, async (s) => {
      this.say(LogLevel.INFO, `factory test: ${name}; the device answers nothing else until it ends`);
      const r = await s.factoryTest(suite);
      this.f.factoryTest = r;
      this.f.factoryTestAt = Date.now();
      const v = factoryVerdict(r);
      this.say(v.tone === 'err' ? LogLevel.ERROR : v.tone === 'warn' ? LogLevel.WARNING : LogLevel.INFO, `factory test: ${v.text}`);
      return r;
    });
  }

  /** Saves the last factory test's report as text in the app's folder; its path. */
  async saveFactoryReport(): Promise<string> {
    const r = this.f.factoryTest;
    const at = this.f.factoryTestAt;
    if (!r || at === null) throw new Error('no factory test has run');
    const path = join(this.folder(), deviceFileName('shimmer-factory-test', this.target.name, at, 'txt'));
    await writeText(path, r.report);
    this.say(LogLevel.INFO, `saved the factory test's report to ${path.slice(path.lastIndexOf('/') + 1)}`);
    return path;
  }

  /** Tells the device to log to its SD card (its clock set from this host's first, unless it logs
   * already), then reads the status, which alone says whether it logs: it does only if it can. */
  startLogging(): Promise<unknown> {
    return this.bt('start logging', 'logging', async (s) => {
      await s.startLogging();
      const status = await s.readStatus();
      this.say(LogLevel.INFO, status.sdLogging ? 'the sensor is logging to its SD card' : 'the sensor is not logging to its SD card');
    });
  }

  stopLogging(): Promise<unknown> {
    return this.bt('stop logging', 'logging', async (s) => {
      await s.stopLogging();
      const status = await s.readStatus();
      this.say(LogLevel.INFO, status.sdLogging ? 'the sensor is logging to its SD card' : 'the sensor is not logging to its SD card');
    });
  }

  updateSdLogConfig(): Promise<unknown> {
    return this.bt("the SD card's configuration file", 'sdConfig', (s) => s.updateSdLogConfig());
  }

  readClock(): Promise<unknown> {
    return this.run('read clock', (s) => this.readClockOf(s, false));
  }

  private async readClockOf(s: Session, forDrift: boolean): Promise<void> {
    this.clockBusy = true;
    try {
      const base = Date.now() - performance.now();
      const sent = Date.now();
      const device = await s.readRealTimeClock();
      const reading = clockReading(device, sent, Date.now());
      this.f.clock = reading;
      if (forDrift) {
        const step = this.f.drift?.add(reading, base) ?? null;
        if (step !== null) this.say(LogLevel.WARNING, `clock drift: this host's clock stepped ${clockDifference(step)}; a new fit`);
      } else {
        this.say(LogLevel.INFO, `clock: ${clockDifference(reading.offsetMs)} from this host's (round trip ${reading.roundTripMs} ms)`);
      }
    } finally {
      this.clockBusy = false;
    }
  }

  /** Sets the device's clock from this host's (the device keeps UTC), then reads it back. */
  setClock(): Promise<unknown> {
    return this.run('set clock', async (s) => {
      await s.setRealTimeClock();
      this.say(LogLevel.INFO, "the clock set from this host's");
      await this.readClockOf(s, false);
    });
  }

  /** Flips the firmware's red-LED override, then reads the status, which says whether it is on. */
  toggleLed(): Promise<unknown> {
    return this.bt('toggle the red LED', 'led', async (s) => {
      await s.toggleLed();
      const status = await s.readStatus();
      this.say(LogLevel.INFO, `the red LED is ${status.redLedOn ? 'on' : 'off'}`);
    });
  }

  readBluetoothModule(): Promise<unknown> {
    return this.run('read the Bluetooth module', async (s) => {
      this.f.bluetoothModule = (await s.readBluetoothModuleVersion()).trim() || 'not reported';
      this.say(LogLevel.INFO, `Bluetooth module: ${this.f.bluetoothModule}`);
    });
  }

  /** Reads the device's clock every `seconds` while it is READY (a read is skipped while it is not,
   * or while another command runs), and fits its drift: a new measurement each time. */
  startDrift(seconds: number): void {
    this.endDrift('started again');
    this.f.drift = new ClockDrift();
    this.f.measuringDrift = true;
    this.say(LogLevel.INFO, `clock drift: measuring every ${seconds} s`);
    const read = (): void => {
      const s = this.session;
      if (!s || this.f.ended || s.state !== State.READY || this.clockBusy || this.f.busy) return;
      void this.readClockOf(s, true)
        .catch((e: unknown) => this.say(LogLevel.WARNING, `clock drift: ${errorText(e)}`))
        .finally(() => this.onChange());
    };
    this.driftTimer = setInterval(read, seconds * 1000);
    read();
    this.onChange();
  }

  stopDrift(): void {
    this.endDrift('stopped');
  }

  private endDrift(why: string): void {
    if (!this.driftTimer) return;
    clearInterval(this.driftTimer);
    this.driftTimer = null;
    this.f.measuringDrift = false;
    this.say(LogLevel.INFO, `clock drift ${why}: ${this.f.drift?.samples.length ?? 0} samples`);
    this.onChange();
  }

  /** Saves the clock drift's samples as CSV in the app's folder; its path. */
  async saveDrift(): Promise<string> {
    const d = this.f.drift;
    if (!d || d.samples.length === 0) throw new Error('no clock drift measured');
    const path = join(this.folder(), deviceFileName('shimmer-clock-drift', this.target.name, d.startedAt, 'csv'));
    await writeText(path, d.csv());
    this.say(LogLevel.INFO, `saved ${d.samples.length} clock-drift samples to ${path.slice(path.lastIndexOf('/') + 1)}`);
    return path;
  }

  // --- The recording ---------------------------------------------------------------------------------

  /** Records the stream to a new CSV file in the app's folder, written as it records, until it is
   * stopped or the stream ends. */
  startRecording(): void {
    const s = this.session;
    if (!(s instanceof ShimmerSession) || !this.streaming) throw new Error(this.overUsb ? NOT_OVER_USB.stream : 'not streaming');
    if (this.recording) return;
    const r = new Recording(this.folder(), s.identity, s.macAddress, s.channels);
    this.recording = r;
    this.f.recording = r.name;
    this.f.recordedRows = 0;
    this.say(LogLevel.INFO, `recording to ${r.name}: ${r.width} columns, written as it records`);
    this.onChange();
  }

  stopRecording(): Promise<string | null> {
    return this.closeRecording('stopped');
  }

  /** The recording's path, once closed; null if none was under way. */
  private async closeRecording(why: string): Promise<string | null> {
    const r = this.recording;
    if (!r) return null;
    this.recording = null;
    this.f.recording = null;
    const failed = await r.close();
    this.f.recordedRows = r.rows;
    if (failed) this.say(LogLevel.ERROR, `${r.name} is incomplete: a write failed (${failed})`);
    else this.say(LogLevel.INFO, `recording ${why}: ${r.rows} rows in ${r.name}`);
    this.lastRecording = r.path;
    this.onChange();
    return r.path;
  }

  /** The last recording closed, to share. */
  lastRecording: string | null = null;

  // --- The Bluetooth module's update -----------------------------------------------------------------

  /** Why this device's module cannot be updated now; null if it can. */
  get moduleUpdateBlocked(): string | null {
    const s = this.session;
    if (this.overUsb) return NOT_OVER_USB.module;
    if (!(s instanceof ShimmerSession) || this.f.ended || !this.f.hardware) return 'not connected';
    if (this.f.updatingModule) return "the Bluetooth module's update is running";
    if (!s.link.moduleUpdate) return 'only over BLE';
    if (s.state !== State.READY) return 'the device is not READY';
    return s.protocol.if820Unsupported();
  }

  /** Updates the Bluetooth module with `image`; the result, or null if refused before anything was
   * sent. Once the module has taken the image it restarts, which ends the session. */
  updateModule(image: Uint8Array): Promise<ModuleUpdateResult | null> {
    return this.bt("the Bluetooth module's update", 'module', async (s) => {
      this.say(LogLevel.INFO, `updating the Bluetooth module with ${image.length} bytes`);
      this.cancelUpdate = new AbortController();
      Object.assign(this.f, { updatingModule: true, moduleSent: 0, moduleTotal: image.length, moduleStatus: null, moduleResult: null });
      this.onChange();
      try {
        const r = await s.updateModule(image, {
          signal: this.cancelUpdate.signal,
          onProgress: (sent, total) => {
            this.f.moduleSent = sent;
            this.f.moduleTotal = total;
            this.onChange();
          },
          onStatus: (text) => {
            this.f.moduleStatus = text;
            this.say(LogLevel.INFO, text);
          },
        });
        this.f.moduleResult = r;
        // The module restarts once it has taken the image, which drops the link: the update's own
        // drop, not one to reconnect.
        if (r.complete) this.moduleDropped = true;
        const how = `${r.bytes} bytes, CRC-32 ${r.crc32.toString(16).padStart(8, '0')}, ${r.chunk}-byte writes, ${(r.durationMs / 1000).toFixed(1)} s`;
        this.say(r.complete ? LogLevel.INFO : LogLevel.WARNING, `the module's update: ${r.message} (${how})`);
        return r;
      } finally {
        this.f.updatingModule = false;
        this.cancelUpdate = null;
        const why = this.endDuringUpdate;
        this.endDuringUpdate = null;
        if (why !== null) this.ended(why);
      }
    });
  }

  cancelModuleUpdate(): void {
    this.say(LogLevel.INFO, "cancelling the module's update");
    this.cancelUpdate?.abort();
  }

  /** Runs `body` as one of this device's commands (the SD card's and the names' views use it). */
  command<T>(what: string, body: (s: Session) => Promise<T>): Promise<T | null> {
    return this.run(what, body);
  }
}

export const errorText = (e: unknown): string => (e instanceof Error ? e.message : String(e));
