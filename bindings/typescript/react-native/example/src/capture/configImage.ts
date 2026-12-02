/**
 * The configuration image (bindings/CAPTURE.md, "The configuration"; "What is still different", the
 * configuration image), with no UI: what Read from device asks before it replaces unsaved edits, and
 * what the log says. Which bytes a read found different is the binding's own comparison
 * (`configurationReadVerdict` of `@shimmerresearch/host-core/capture`). A device runs it (device.ts).
 */

/** What the image's banner says: what the last read from the device found. */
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
