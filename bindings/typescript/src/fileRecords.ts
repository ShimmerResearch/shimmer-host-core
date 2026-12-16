/** The files the firmware writes beside a data file (an event file, an audio WAV, an audio
 * fingerprint file), read into records of named fields by the shimmer-host-core library through
 * its C ABI. */

import type { Core, Handle } from "./core.ts";
import type { HostCore } from "./library.ts";
import type { FieldRecord } from "./types.ts";

/**
 * A file the firmware wrote beside a data file, read once from its bytes (C ABI 22):
 * `FileRecords.parseEventFile()`, `parseAudioWavHeader()` or `parseAudioFingerprintFile()`, each of
 * which says what its records hold. Ticks are the Shimmer clock's, 32768 a second. A file that does
 * not read has no records, and `refusal` says why. `sdCompanionKinds()`, from the package's
 * `/logandstream`, says where each is on the card.
 */
export interface FileRecords {
  /** Why the file does not read; null for one that does. */
  readonly refusal: string | null;
  /** The file's header (record 0), then each record of the file, in its order; empty for a file
   * that does not read. */
  readonly records: readonly FieldRecord[];
}

export const FileRecords = {
  /** An event file, whole (C ABI 22): the button's and the TTL input's edges the firmware recorded
   * beside a data file. Record 0 is its header: version, header_length, record_length,
   * hardware_version, file_open_ticks (the data file's initial timestamp, which pairs a copied
   * file with its data file), rtc_offset_ticks (a Shimmer3's offset to real-world time, added to a
   * record's ticks), config_time, firmware_identifier, firmware_major, firmware_minor,
   * firmware_internal, first_seq, opened_for (1 the session's start, 2 a split) and inputs; then
   * trailing_bytes (bytes after the last whole record) and complete (1 if it ends with a final
   * record; a file without one was cut short). Each record after it is one event record: kind,
   * flags, seq, ticks, channel, state and dropped, as an `EventRecord`'s, then describe, what it
   * says. */
  parseEventFile(lib: HostCore, bytes: Uint8Array): FileRecords {
    return readFileRecords(lib.core, lib.core.logandstreamEventFileParse(bytes));
  },

  /** An audio WAV's header, from the file's first 512 bytes or more of it (C ABI 22). `fileLength`
   * is the whole file's length in bytes, from which a file cut short has its sample count; 0 where
   * it is not known, and then the count is from the bytes given where they are more than the
   * header. One record: format_version, hardware_version, mode, opened_for (0 the session's start,
   * 1 a split), file_number, data_file_ticks (the data file's initial timestamp), config_time,
   * firmware_identifier, firmware_major, firmware_minor, firmware_internal, mac (text),
   * decimation, gain, closed (0 for a file cut short, whose sizes and summary are not to be
   * trusted), fault, escape_drains, write_errors, adf_errors, adf_saturation and adf_overflow; then
   * data_offset, samples_in_header, data_bytes_in_header, samples (the samples the file holds; not
   * there where that is not known), first_sample_ticks, last_sample_ticks and silence_samples.
   * Throws a RangeError for a length that is not a whole number, 0 or more. */
  parseAudioWavHeader(lib: HostCore, bytes: Uint8Array, fileLength = 0): FileRecords {
    if (!Number.isSafeInteger(fileLength) || fileLength < 0) {
      throw new RangeError(`a file's length is a whole number of bytes, 0 or more, not ${fileLength}`);
    }
    return readFileRecords(lib.core, lib.core.logandstreamAudioWavHeaderParse(bytes, fileLength));
  },

  /** An audio fingerprint file, whole (C ABI 22): landmark hashes, no audio. Record 0 is its
   * header: a WAV's fields from format_version to adf_overflow, then layout_version,
   * header_length, sample_rate_hz, frame_hop_samples, chunk_header_length, record_length,
   * chunk_samples, chunk_hop_samples, first_chunk_ticks, chunks, last_chunk_ticks, records and
   * chunks_skipped; then last_chunk_truncated (1 where the last chunk holds fewer records than it
   * says: ignore that chunk) and trailing_bytes. Then, in the file's order, a record per chunk, its
   * kind the text CHUNK, with index, start_ticks, declared_records and records (those the file
   * holds), each followed by a record per landmark of it, its kind the text LANDMARK, with raw, t1,
   * dt, df, f1, hash and record_ticks (when it occurred). */
  parseAudioFingerprintFile(lib: HostCore, bytes: Uint8Array): FileRecords {
    return readFileRecords(lib.core, lib.core.logandstreamAudioFingerprintFileParse(bytes));
  },
};

/** What the core's handle `r` holds, the handle freed after. */
function readFileRecords(core: Core, r: Handle): FileRecords {
  if (!r) throw new Error("the shimmer-host-core library read no file");
  try {
    const records = Array.from({ length: core.fileRecordsRecordCount(r) }, (_, record): FieldRecord => {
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
