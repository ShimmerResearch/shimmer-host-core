/** The files the firmware writes beside a data file on its SD card (C ABI 22): their kinds, and
 * each read into records of named fields. */

import type { HostCore } from "../library.ts";
import { readFileRecords, type FileRecords } from "../fileRecords.ts";
import type { SdCompanionKind } from "./types.ts";

/** The kinds of file the firmware writes beside a data file (C ABI 22), each with a root of its
 * own on the card and the data file's path under it: events/ for the event file, which has the
 * data file's name, and audio/ for the WAV and the fingerprint file, which add .WAV and .AFP to
 * it. A kind's place here is the `kind` `LogAndStreamProtocol.sdCompanionPath` takes. */
export function sdCompanionKinds(lib: HostCore): SdCompanionKind[] {
  const core = lib.core;
  return Array.from({ length: core.logandstreamSdCompanionKindCount() }, (_, kind) => ({
    name: core.logandstreamSdCompanionKindName(kind) ?? "",
    extensions: Array.from(
      { length: core.logandstreamSdCompanionExtensionCount(kind) },
      (_, i) => core.logandstreamSdCompanionExtension(kind, i) ?? "",
    ),
  }));
}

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
export function parseEventFile(lib: HostCore, bytes: Uint8Array): FileRecords {
  return readFileRecords(lib.core, lib.core.logandstreamEventFileParse(bytes));
}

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
export function parseAudioWavHeader(lib: HostCore, bytes: Uint8Array, fileLength = 0): FileRecords {
  if (!Number.isSafeInteger(fileLength) || fileLength < 0) {
    throw new RangeError(`a file's length is a whole number of bytes, 0 or more, not ${fileLength}`);
  }
  return readFileRecords(lib.core, lib.core.logandstreamAudioWavHeaderParse(bytes, fileLength));
}

/** An audio fingerprint file, whole (C ABI 22): landmark hashes, no audio. Record 0 is its
 * header: a WAV's fields from format_version to adf_overflow, then layout_version,
 * header_length, sample_rate_hz, frame_hop_samples, chunk_header_length, record_length,
 * chunk_samples, chunk_hop_samples, first_chunk_ticks, chunks, last_chunk_ticks, records and
 * chunks_skipped; then last_chunk_truncated (1 where the last chunk holds fewer records than it
 * says: ignore that chunk) and trailing_bytes. Then, in the file's order, a record per chunk, its
 * kind the text CHUNK, with index, start_ticks, declared_records and records (those the file
 * holds), each followed by a record per landmark of it, its kind the text LANDMARK, with raw, t1,
 * dt, df, f1, hash and record_ticks (when it occurred). */
export function parseAudioFingerprintFile(lib: HostCore, bytes: Uint8Array): FileRecords {
  return readFileRecords(lib.core, lib.core.logandstreamAudioFingerprintFileParse(bytes));
}
