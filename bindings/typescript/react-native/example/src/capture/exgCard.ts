/**
 * The configuration editor's logic beside the library's own (bindings/CAPTURE.md, "The
 * configuration" and "The ExG card"): which ExG modes the card offers, what the chips hold, which
 * ExG settings sit up front and which under Advanced, the two chips' register banks as hex and an
 * edit of them, the sensors and settings the library holds and why, and the rate rows. Every rule is
 * the library's (`exgModes`, `exgMode`, `setExgMode`, `sensorUnavailable`, `settingGate`,
 * `rateRows`); this only lays them out, as the web app's configuration form does.
 */

import type { HostCore, Setting } from '@shimmerresearch/host-core';
import { GATED_SETTINGS, heldSensors } from '@shimmerresearch/host-core/capture';
import { Configuration, type DeviceIdentity } from '@shimmerresearch/host-core/logandstream';

import { sensorName } from './configure';

/**
 * The ExG modes a unit holds but the card does not offer to pick: they show only while held.
 * Custom alone: three unipolar inputs are offered, as Consensys's ECG/EMG tile offers them.
 */
export const EXG_HELD_ONLY: ReadonlySet<string> = new Set(['exg_custom']);
/** The ExG settings the card shows up front; the rest are under Advanced. */
export const EXG_FRONT: readonly string[] = ['exg_gain', 'exg_resolution'];

/** Whether the configuration shows the ExG card: its board has ExG. */
export const hasExgCard = (c: Configuration): boolean => c.exgModes.length > 0;

/** One choice of the card's mode: Off (`at` -1) or a mode of `exgModes` by its index. */
export interface ExgChoice {
  /** The mode's sensor key; '' for Off. */
  readonly key: string;
  readonly label: string;
  readonly at: number;
  readonly chosen: boolean;
}

/** Off and the board's modes, in their order; custom only while held. */
export function exgChoices(c: Configuration): ExgChoice[] {
  const current = c.exgMode;
  const all = [{ key: '', label: 'Off', at: -1 }, ...c.exgModes.map((m, at) => ({ key: m.sensor, label: m.label, at }))];
  return all.filter((m) => !EXG_HELD_ONLY.has(m.key) || m.at === current).map((m) => ({ ...m, chosen: m.at === current }));
}

/** What the chips hold: the mode that is on, or Off. */
export function exgHolds(c: Configuration): { readonly sensor: string; readonly label: string } {
  const current = c.exgMode;
  const mode = current >= 0 ? c.exgModes[current] : undefined;
  return mode ? { sensor: mode.sensor, label: mode.label } : { sensor: '', label: 'Off' };
}

/** The ExG modes the library holds on this board (respiration without its circuit), with why. */
export function exgHeldModes(c: Configuration): { readonly sensor: string; readonly name: string; readonly why: string }[] {
  const modes = c.exgModes;
  const out: { sensor: string; name: string; why: string }[] = [];
  for (const k of c.sensors) {
    if (!(k === 'ecg' || k === 'emg' || k.startsWith('exg_')) || modes.some((m) => m.sensor === k)) continue;
    const why = c.sensorUnavailable(k);
    if (why) out.push({ sensor: k, name: sensorName(k), why });
  }
  return out;
}

/** The library's ExG settings, as it lists them: the gain and resolution up front, the rest for
 * Advanced. */
export function exgSettings(c: Configuration): { readonly front: Setting[]; readonly advanced: Setting[] } {
  const all = c.settings.filter((st) => st.key.startsWith('exg_'));
  const front = EXG_FRONT.map((key) => all.find((st) => st.key === key)).filter((st): st is Setting => st !== undefined);
  return { front, advanced: all.filter((st) => !EXG_FRONT.includes(st.key)) };
}

/** The settings list: every setting the library lists, less the ExG ones where the card shows them. */
export function listedSettings(c: Configuration): Setting[] {
  const card = hasExgCard(c);
  return c.settings.filter((st) => !(card && st.key.startsWith('exg_')));
}

/** The sensors the device lists, less the ExG ones where the card stands for them. */
export function listedSensors(c: Configuration): string[] {
  if (!hasExgCard(c)) return c.sensors;
  const exg = new Set(['ecg', 'emg', ...c.exgModes.map((m) => m.sensor)]);
  return c.sensors.filter((k) => !exg.has(k) && !k.startsWith('exg_'));
}

/** The sensors the board does not carry, held with the library's reason; the ExG card names its own. */
export function heldSensorRows(c: Configuration): { readonly sensor: string; readonly name: string; readonly why: string }[] {
  const card = hasExgCard(c);
  return heldSensors(c.sensors)
    .filter((g) => !(card && g.id === 'exg'))
    .flatMap((g) => g.keys.map((k) => ({ sensor: k, name: sensorName(k), why: c.sensorUnavailable(k) ?? 'not on this board' })));
}

/** The settings the library holds back (the event channel, audio, the TCXO), with why. */
export function heldSettings(c: Configuration): { readonly key: string; readonly name: string; readonly why: string }[] {
  const offered = new Set(c.settings.map((st) => st.key));
  const out: { key: string; name: string; why: string }[] = [];
  for (const g of GATED_SETTINGS) {
    if (offered.has(g.key)) continue;
    const why = c.settingGate(g.key);
    if (why !== null) out.push({ key: g.key, name: g.name, why });
  }
  return out;
}

/** Each enabled sensor's own rate against the sampling rate, as the library gives them. */
export function rateLines(c: Configuration): { readonly sensor: string; readonly covers: boolean; readonly text: string }[] {
  const hz = c.samplingRate;
  return c.rateRows.map((r) => ({
    sensor: r.sensor,
    covers: r.covers,
    text: `${sensorName(r.sensor)}: ${r.hz} Hz, ${r.covers ? 'keeps up with' : 'slower than'} the ${hz} Hz stream`,
  }));
}

/** The first configuration byte of chip `chip`'s (0 or 1) 10 register bytes: 10, then 20. */
const bankStart = (chip: number): number => 10 + chip * 10;

/** Chip `chip`'s 10 register bytes in the configuration (bytes 10-19, then 20-29), as hex. */
export function exgBankHex(bytes: Uint8Array, chip: number): string {
  return [...bytes.subarray(bankStart(chip), bankStart(chip) + 10)].map((b) => b.toString(16).padStart(2, '0')).join(' ');
}

/** 10 bytes from hex (spaces, commas or 0x prefixes between them); throws, saying what it takes,
 * for anything else. */
export function parseExgBank(text: string): number[] {
  const hex = text
    .replace(/0x/gi, '')
    .replace(/[\s,;:]+/g, ' ')
    .trim()
    .split(' ')
    .filter(Boolean);
  if (hex.length !== 10 || hex.some((h) => !/^[0-9a-f]{1,2}$/i.test(h))) {
    throw new Error('10 bytes of hex, such as 02 a0 10 40 40 2d 00 00 02 03');
  }
  return hex.map((h) => parseInt(h, 16));
}

/**
 * Chip `chip`'s bank set from hex: a new configuration from `edit`'s bytes with those 10 replaced,
 * for the device `identity`, offering the event channel's and audio's settings where the firmware
 * has them. Throws for hex that is not 10 bytes, changing nothing; `edit` is left open, for the
 * caller to close once it takes the new one.
 */
export function editExgBank(
  lib: HostCore,
  edit: Configuration,
  identity: Omit<DeviceIdentity, 'firmwareIdentifier'>,
  chip: number,
  text: string,
  firmware: { readonly eventChannel?: boolean | null; readonly audio?: boolean | null } = {},
): Configuration {
  if (chip !== 0 && chip !== 1) throw new Error(`no ExG chip ${chip + 1}`);
  const values = parseExgBank(text);
  const bytes = Uint8Array.from(edit.bytes);
  bytes.set(values, bankStart(chip));
  const next = Configuration.fromBytes(lib, bytes, identity);
  if (firmware.eventChannel === true) next.setEventChannel(true);
  if (firmware.audio === true) next.setAudio(true);
  return next;
}
