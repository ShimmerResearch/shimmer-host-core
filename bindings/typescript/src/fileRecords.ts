/** The files the firmware writes beside a data file (an event file, an audio WAV, an audio
 * fingerprint file), read into records of named fields by the shimmer-host-core library through
 * its C ABI. */

import type { Core, Handle } from "./core.ts";

/** One record's fields by name, in the file's order: each a number or text. A flag is 1 or 0, and
 * ticks are the Shimmer clock's, 32768 a second. */
export type FileRecord = Readonly<Record<string, number | string>>;

/**
 * A file the firmware wrote beside a data file, read once from its bytes (C ABI 22):
 * `parseEventFile()`, `parseAudioWavHeader()` or `parseAudioFingerprintFile()`, from the package's
 * `/logandstream`, each of which says what its records hold. A file that does not read has no records, and `refusal`
 * says why.
 */
export interface FileRecords {
  /** Why the file does not read; null for one that does. */
  readonly refusal: string | null;
  /** The file's header (record 0), then each record of the file, in its order; empty for a file
   * that does not read. */
  readonly records: readonly FileRecord[];
}

/** @internal Use `parseEventFile()`, `parseAudioWavHeader()` or `parseAudioFingerprintFile()`. What the core's handle `r` holds, the handle freed after. */
export function readFileRecords(core: Core, r: Handle): FileRecords {
  if (!r) throw new Error("the shimmer-host-core library read no file");
  try {
    const records = Array.from({ length: core.fileRecordsRecordCount(r) }, (_, record): FileRecord => {
      const fields: Record<string, number | string> = {};
      for (let i = 0, n = core.fileRecordsFieldCount(r, record); i < n; i++) {
        const key = core.fileRecordsFieldKey(r, record, i) ?? "";
        fields[key] = core.fileRecordsFieldText(r, record, i) ?? core.fileRecordsFieldNumber(r, record, i);
      }
      return fields;
    });
    return { refusal: core.fileRecordsRefusal(r), records };
  } finally {
    core.fileRecordsFree(r);
  }
}
