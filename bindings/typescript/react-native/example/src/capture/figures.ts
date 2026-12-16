/**
 * How well one device's samples are arriving, counted as bindings/CAPTURE.md says (and as the
 * Swift, Python, C# and Flutter apps count them), so that the apps compare; and what a device shows.
 */

import type { Battery } from '@shimmerresearch/host-core';
import type { ModuleUpdateResult } from '@shimmerresearch/host-core/if820';
import type { DeviceStatus, FactoryTestResult } from '@shimmerresearch/host-core/logandstream';

import type { ClockDrift, ClockReading } from './clock';
import type { ImageVerdict } from './configImage';

/** A device's reception over the window since the last one ended: a point of the Reception chart. */
export interface ReceptionPoint {
  /** When the window ended, in seconds on the app's clock. */
  readonly at: number;
  readonly samples: number;
  readonly missing: number;
  readonly seconds: number;
  readonly worstDelayMs: number;
}

export const pointRate = (p: ReceptionPoint): number => (p.seconds > 0 ? p.samples / p.seconds : 0);
export const percent = (received: number, missing: number): number =>
  received + missing > 0 ? (100 * received) / (received + missing) : NaN;

/**
 * Missing: a step of more than one sampling period between consecutive device timestamps counts the
 * samples that should have filled it, round(step / period) - 1. Delay: each sample's arrival minus
 * its device time, less the least such difference so far; it grows when the link falls behind.
 */
export class ReceptionStats {
  samples = 0;
  missing = 0;
  worstDelayMs = NaN;
  /** When the last sample arrived, on the app's clock (seconds); null before any. */
  lastReceived: number | null = null;
  private readonly periodMs: number;
  private lastDeviceMs = NaN;
  private minOffset = NaN;
  private lastOffset = NaN;
  private windowSamples = 0;
  private windowMissing = 0;
  private windowWorst = NaN;
  private windowStart: number;

  constructor(samplingRateHz = NaN, now = 0) {
    this.periodMs = samplingRateHz > 0 ? 1000 / samplingRateHz : NaN;
    this.windowStart = now;
  }

  get delayMs(): number {
    return this.lastOffset - this.minOffset;
  }

  get reception(): number {
    return percent(this.samples, this.missing);
  }

  sample(deviceMs: number, arrivalMs: number, now: number): void {
    this.samples++;
    this.windowSamples++;
    this.lastReceived = now;
    if (Number.isNaN(deviceMs)) return;
    if (!Number.isNaN(this.lastDeviceMs) && !Number.isNaN(this.periodMs)) {
      const gap = Math.round((deviceMs - this.lastDeviceMs) / this.periodMs) - 1;
      if (gap > 0) {
        this.missing += gap;
        this.windowMissing += gap;
      }
    }
    this.lastDeviceMs = deviceMs;
    if (Number.isNaN(arrivalMs)) return;
    const offset = arrivalMs - deviceMs;
    if (Number.isNaN(this.minOffset) || offset < this.minOffset) this.minOffset = offset;
    this.lastOffset = offset;
    const delay = offset - this.minOffset;
    if (Number.isNaN(this.worstDelayMs) || delay > this.worstDelayMs) this.worstDelayMs = delay;
    if (Number.isNaN(this.windowWorst) || delay > this.windowWorst) this.windowWorst = delay;
  }

  /** Ends the window: its figures, and a new one from `now`. */
  endWindow(now: number): ReceptionPoint {
    const point = {
      at: now,
      samples: this.windowSamples,
      missing: this.windowMissing,
      seconds: now - this.windowStart,
      worstDelayMs: this.windowWorst,
    };
    this.windowSamples = 0;
    this.windowMissing = 0;
    this.windowWorst = NaN;
    this.windowStart = now;
    return point;
  }
}

/** One row of the device table, and what the chosen device shows besides. */
export interface DeviceFigures {
  name: string;
  link: string;
  state: string;
  rateHz: number;
  rxPerSecond: number;
  samples: number;
  missing: number;
  reception: number;
  prr: number;
  delayMs: number;
  worstDelayMs: number;
  /** Since the last sample, in ms; null before any. */
  sinceLastMs: number | null;
  stalled: boolean;
  battery: number;
  linkLost: number;
  errors: number;
  lastError: string | null;
  /** The last data-rate test: its figures, the result's message, and the steady rate from 1 s in. */
  dataRate: string | null;
  dataRateMessage: string | null;
  dataRateSteadyKiBs: number | null;
  /** The last factory test, and when it ended. */
  factoryTest: FactoryTestResult | null;
  factoryTestAt: number | null;
  macAddress: string | null;
  /** The Bluetooth module's own version text, once read. */
  bluetoothModule: string | null;
  clock: ClockReading | null;
  drift: ClockDrift | null;
  measuringDrift: boolean;
  /** The INITIALISED summary, or the dock's. */
  hardware: string | null;
  batteryDetail: Battery | null;
  status: DeviceStatus | null;
  configurationResult: string | null;
  /** Configuration writes ended, for a view to take the configuration afresh after each. */
  configurationWrites: number;
  configurationComplete: boolean | null;
  /** Reads of the configuration from the device ended, for a view to take the configuration afresh
   * after each. */
  configurationReads: number;
  /** What the configuration image's banner says; null for nothing. */
  configurationImage: ImageVerdict | null;
  /** How many bytes of the edit the firmware's checks changed, at the last Write; null before one. */
  firmwareChecks: number | null;
  /** The recording under way: its file's name; null for none. */
  recording: string | null;
  recordedRows: number;
  connecting: boolean;
  ended: boolean;
  /** The automatic reconnect's banner while one runs (bindings/CAPTURE.md, "Reconnecting
   * automatically"); null when none does. */
  reconnect: string | null;
  updatingModule: boolean;
  moduleSent: number;
  moduleTotal: number;
  moduleStatus: string | null;
  moduleResult: ModuleUpdateResult | null;
  /** A command under way, which the others wait on; null for none. */
  busy: string | null;
}

export function newFigures(name: string, link: string): DeviceFigures {
  return {
    name,
    link,
    state: 'DISCONNECTED',
    rateHz: NaN,
    rxPerSecond: 0,
    samples: 0,
    missing: 0,
    reception: NaN,
    prr: NaN,
    delayMs: NaN,
    worstDelayMs: NaN,
    sinceLastMs: null,
    stalled: false,
    battery: NaN,
    linkLost: 0,
    errors: 0,
    lastError: null,
    dataRate: null,
    dataRateMessage: null,
    dataRateSteadyKiBs: null,
    factoryTest: null,
    factoryTestAt: null,
    macAddress: null,
    bluetoothModule: null,
    clock: null,
    drift: null,
    measuringDrift: false,
    hardware: null,
    batteryDetail: null,
    status: null,
    configurationResult: null,
    configurationWrites: 0,
    configurationComplete: null,
    configurationReads: 0,
    configurationImage: null,
    firmwareChecks: null,
    recording: null,
    recordedRows: 0,
    connecting: false,
    ended: false,
    reconnect: null,
    updatingModule: false,
    moduleSent: 0,
    moduleTotal: 0,
    moduleStatus: null,
    moduleResult: null,
    busy: null,
  };
}

/** A number with `decimals` places; `-` for NaN. */
export const formatted = (value: number, decimals: number): string =>
  Number.isFinite(value) ? value.toFixed(decimals) : '-';

/** The status's nine flags, as the chosen device shows them. */
export const STATUS_FLAGS: readonly [keyof DeviceStatus, string][] = [
  ['docked', 'docked'],
  ['sensing', 'sensing'],
  ['streaming', 'streaming'],
  ['sdLogging', 'logging to SD'],
  ['sdPresent', 'SD card in'],
  ['sdError', 'SD error'],
  ['rtcSet', 'clock set'],
  ['redLedOn', 'red LED'],
  ['usbPluggedIn', 'USB'],
];

/** The status's two audio flags, shown where the firmware records audio: one that does not sends
 * them clear. */
export const AUDIO_FLAGS: readonly [keyof DeviceStatus, string][] = [
  ['audioRecording', 'recording audio'],
  ['audioFault', 'audio fault'],
];

/** The charger's status byte in words: 0xC0 suspended, 0x40 fully charged, 0x80 charging, 0x00 a
 * bad battery. */
export function chargerText(status: number): string {
  switch (status) {
    case 0xc0:
      return 'charging suspended';
    case 0x40:
      return 'fully charged';
    case 0x80:
      return 'charging';
    case 0x00:
      return 'bad battery';
    default:
      return `charger 0x${status.toString(16).padStart(2, '0')}`;
  }
}
