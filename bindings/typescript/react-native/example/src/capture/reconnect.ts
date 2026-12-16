/**
 * Reconnecting automatically (bindings/CAPTURE.md, "Reconnecting automatically"), with no UI: which
 * drop is reconnected, what the banner says, what the log says of what is put back, the setting as
 * the app keeps it, and a link that never opens, for a test of the recorded sensor. The timing is
 * the library's (`startAutoReconnect`, over its `Reconnector`, C ABI 33) and so is what to restart
 * (`planStreamResume`); a device runs them (device.ts).
 */

import type { Link } from '@shimmerresearch/host-core';
import type { StreamResume } from '@shimmerresearch/host-core/logandstream';

/** What was running when the link dropped, to put back. */
export interface RunningAtDrop {
  /** Streaming to this app. */
  readonly streaming: boolean;
  /** Logging to its SD card, as its last status said. */
  readonly sdLogging: boolean;
  /** Recording the stream to a file. */
  readonly recording: boolean;
}

/** What a drop is judged by. */
export interface DropFacts {
  /** The setting, Reconnect automatically if the link drops. */
  readonly setting: boolean;
  /** How the device is reached: `BLE`, `Recorded` or `USB`. */
  readonly transport: string;
  /** The session had connected and answered its handshake: a first connect that never completed
   * has nothing to come back to. */
  readonly established: boolean;
  /** The Bluetooth module's update ran on this connection: it drops the link itself. */
  readonly moduleUpdate: boolean;
  /** The user cancelled a reconnect, or disconnected, since the last connect they started. */
  readonly cancelled: boolean;
}

/** Why a dropped link is not reconnected; null if it is. A cable (USB, a dock) does not go out of
 * range, and the link a module update drops is the update's own. */
export function reconnectRefusal(facts: DropFacts): string | null {
  if (!facts.setting) return 'Reconnect automatically is off';
  if (facts.transport === 'USB') return 'a cable does not go out of range';
  if (!facts.established) return 'it had not connected';
  if (facts.moduleUpdate) return "the Bluetooth module's update dropped the link itself";
  if (facts.cancelled) return 'the reconnect was cancelled';
  return null;
}

/** How the banner and the log name the link a device comes back on. */
export const reconnectLabel = (transport: string): string => (transport === 'Recorded' ? 'the recorded sensor' : transport);

/** A wait, in whole seconds as the banner says it. */
const seconds = (ms: number): string => `${Math.round(ms / 1000)} s`;

/** The banner while a reconnect runs: before the first try, during try `attempt`. */
export function reconnectBanner(label: string, attempt: number | null = null): string {
  return attempt === null ? `The link dropped. Reconnecting over ${label}…` : `The link dropped. Reconnecting over ${label} (try ${attempt})…`;
}

/** The banner after a failed try, with the next wait. */
export function reconnectWaitBanner(attempt: number, timedOut: boolean, nextDelayMs: number): string {
  return `The link dropped. Try ${attempt} ${timedOut ? 'took too long' : 'failed'}; trying again in ${seconds(nextDelayMs)}…`;
}

/** The log's line for a failed try. */
export function reconnectFailedLine(attempt: number, error: unknown, timedOut: boolean, nextDelayMs: number | null): string {
  const what = timedOut ? 'took too long' : `failed: ${error instanceof Error ? error.message : String(error ?? 'no reason')}`;
  return `reconnect try ${attempt} ${what}${nextDelayMs === null ? '' : `; next in ${seconds(nextDelayMs)}`}`;
}

/** The log's line once the sensor is back. */
export function reconnectedLine(attempts: number, elapsedMs: number): string {
  return `reconnected after ${attempts} ${attempts === 1 ? 'try' : 'tries'}, ${(elapsedMs / 1000).toFixed(1)} s after the drop`;
}

/** What the log says of the library's plan: the firmware stops the stream on a lost link and leaves
 * an SD log running, so a stream is started again, and the log too only if it ended with the link. */
export function resumeLine(action: StreamResume, before: RunningAtDrop): { readonly text: string; readonly warn: boolean } {
  if (action === 'startStreamingAndLogging') return { text: 'restarting the stream and the SD log, which ended with the link', warn: false };
  if (action === 'startStreaming') {
    return { text: before.sdLogging ? 'restarting the stream; the SD log went on through the drop' : 'restarting the stream', warn: false };
  }
  return before.streaming
    ? { text: 'the sensor reports it is still streaming, so no start was sent', warn: true }
    : { text: 'nothing was streaming when the link dropped, so nothing is restarted', warn: false };
}

/** What the log says of a recording that was open when the link dropped: saved whole then, and gone
 * on in a new file if the stream is back. */
export function recordingResumeLine(streamingAgain: boolean): { readonly text: string; readonly warn: boolean } {
  return streamingAgain
    ? { text: 'the CSV recording was closed when the link dropped, its file saved; recording goes on in a new file', warn: false }
    : { text: 'the CSV recording was closed when the link dropped, its file saved; start a new one once it streams', warn: true };
}

// --- The setting ---------------------------------------------------------------------------------

/** What the app remembers between runs. */
export interface CaptureSettings {
  /** Reconnect automatically if the link drops: on unless turned off. */
  readonly autoReconnect: boolean;
}

export const DEFAULT_SETTINGS: CaptureSettings = { autoReconnect: true };
/** The settings' file, in the app's folder. */
export const SETTINGS_FILE = 'shimmer-capture-settings.json';

/** The settings as their file holds them. */
export const settingsText = (settings: CaptureSettings): string => `${JSON.stringify({ autoReconnect: settings.autoReconnect })}\n`;

/** The settings a file's text holds: the default for whatever it does not say, or says wrongly. */
export function settingsFrom(text: string | null): CaptureSettings {
  if (text === null) return DEFAULT_SETTINGS;
  try {
    const read: unknown = JSON.parse(text);
    if (typeof read !== 'object' || read === null) return DEFAULT_SETTINGS;
    const on = (read as { autoReconnect?: unknown }).autoReconnect;
    return { autoReconnect: typeof on === 'boolean' ? on : DEFAULT_SETTINGS.autoReconnect };
  } catch {
    return DEFAULT_SETTINGS;
  }
}

// --- For a test ----------------------------------------------------------------------------------

/** A link that never opens, as a device out of range: a test has the recorded sensor refuse its
 * next tries with it. */
export function refusingLink(name: string): Link {
  return {
    name,
    description: 'Recorded',
    open: () => Promise.reject(new Error('the recorded sensor is out of range')),
    write: () => Promise.reject(new Error('the link is closed')),
    close: () => Promise.resolve(),
  };
}
