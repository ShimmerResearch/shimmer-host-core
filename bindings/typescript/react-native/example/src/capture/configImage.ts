/**
 * The configuration image (bindings/CAPTURE.md, "The configuration"; "What is still different", the
 * configuration image), with no UI: what Read from device asks before it replaces unsaved edits, a
 * file's bytes taken as the working image in the edit's place, and what the log says of each. The
 * comparisons are the binding's own (`@shimmerresearch/host-core/capture`): which bytes a read
 * found different (`configurationReadVerdict`), whether a file can be this sensor's image
 * (`configurationImageProblem`), a saved image's name (`configurationImageName`), what a write's
 * read-back says (`readBackVerdict`) and the image as rows of hex (`hexRows`). A device runs them
 * (device.ts).
 */

import type { HostCore } from '@shimmerresearch/host-core';
import { changedBytes, configurationImageProblem } from '@shimmerresearch/host-core/capture';
import { Configuration, type DeviceIdentity } from '@shimmerresearch/host-core/logandstream';

/** What the image's banner says: the last read from the device, load or write's read-back. */
export interface ImageVerdict {
  readonly tone: 'ok' | 'warn' | 'err';
  readonly text: string;
}

/** What Read from device asks first, where the edit has `unsaved` bytes changed: the read replaces
 * the app's copy, and the edit is taken again from it. Null where there is nothing to lose. */
export function readQuestion(unsaved: number): string | null {
  if (unsaved <= 0) return null;
  return `Read from the device replaces your ${unsaved} unsaved configuration edit(s) with what the sensor holds now. Read it?`;
}

/** The log's line when the answer was no. */
export const READ_CANCELLED = 'reading the configuration from the device was cancelled; the edits are kept';

/** The log's line for an image saved: it is the edit, not what the sensor holds. */
export const imageSavedLine = (name: string, bytes: number): string =>
  `the working configuration image saved as ${name} (${bytes} bytes, as edited, not as the sensor holds it)`;

/** The log's line for an image loaded: nothing reaches the sensor until Write. */
export const imageLoadedLine = (name: string, bytes: number, differ: number): string =>
  `${name}: ${bytes} bytes loaded as the working image; ${differ} differ from the sensor's. Nothing is written until Write`;

/** A file loaded, or why it was not. */
export type LoadedImage =
  | { readonly edit: Configuration; readonly refusal: null; readonly text: string }
  | { readonly edit: null; readonly refusal: string; readonly text: string };

/**
 * A file's bytes as the working image, in the edit's place: a new configuration of them for the
 * device `identity`, offering the event channel's and audio's settings where the firmware has them,
 * to be edited and written like any other. A file of another length than the device's configuration
 * (`deviceBytes`) is refused, and so is one the library does not take; nothing changes then.
 * Nothing reaches the sensor: only Write does that.
 */
export function loadImage(
  lib: HostCore,
  name: string,
  bytes: Uint8Array,
  deviceBytes: Uint8Array,
  identity: Omit<DeviceIdentity, 'firmwareIdentifier'>,
  firmware: { readonly eventChannel?: boolean | null; readonly audio?: boolean | null } = {},
): LoadedImage {
  const refuse = (why: string): LoadedImage => ({ edit: null, refusal: why, text: `${name}: ${why}` });
  const why = configurationImageProblem(bytes.length, deviceBytes.length);
  if (why !== null) return refuse(why);
  let edit: Configuration;
  try {
    edit = Configuration.fromBytes(lib, bytes, identity);
  } catch (e) {
    return refuse(e instanceof Error ? e.message : String(e));
  }
  if (firmware.eventChannel === true) edit.setEventChannel(true);
  if (firmware.audio === true) edit.setAudio(true);
  return { edit, refusal: null, text: imageLoadedLine(name, bytes.length, changedBytes(deviceBytes, edit.bytes)) };
}
