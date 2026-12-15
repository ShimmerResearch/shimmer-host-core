// The files the firmware writes beside a data file (C ABI 22). Each kind has a root of its own on
// the card, with the data file's path under it: events/ for the event file, which has the data
// file's name, and audio/ for the WAV and the fingerprint file, which add .WAV and .AFP to it.

import 'dart:ffi';

import 'package:ffi/ffi.dart';

import 'core.dart';
import 'errors.dart';
import 'native.dart';
import 'verisense.dart' show VerisenseField, VerisenseRecord;

/// A kind of file the firmware writes beside a data file: [all] lists them, and
/// `LogAndStreamProtocol.sdCompanionPath` and `sdDataPathForCompanion` give the paths either way.
final class SdCompanionKind {
  const SdCompanionKind(this.index, this.name, this.extensions);

  /// Its number in the C ABI: `LogAndStreamProtocol.sdCompanionPath`'s `kind`.
  final int index;

  /// Its name, the root of its tree on the card: "events", "audio".
  final String name;

  /// Its files' extensions, each with its dot (".WAV", ".AFP"), one file for each beside a data
  /// file; empty for the event file, which has the data file's own name.
  final List<String> extensions;

  /// Every kind, in the C ABI's order.
  static List<SdCompanionKind> get all {
    checkAbi();
    return List.generate(
      shimmer_host_core_logandstream_sd_companion_kind_count(),
      (kind) => SdCompanionKind(
        kind,
        string(shimmer_host_core_logandstream_sd_companion_kind_name(kind)) ?? '',
        List.generate(
          shimmer_host_core_logandstream_sd_companion_extension_count(kind),
          (i) => string(shimmer_host_core_logandstream_sd_companion_extension(kind, i)) ?? '',
        ),
      ),
    );
  }
}

/// A file the firmware wrote beside a data file (an event file, an audio WAV's header, an audio
/// fingerprint file), read once from its bytes into records of named fields, as a factory test
/// report is ([VerisenseRecord]): a flag is 1 or 0, ticks are the Shimmer clock's, 32768 a second,
/// and a value the file does not give is not there. A file that does not read throws [Refused]
/// with the library's reason.
///
/// ```dart
/// final events = FileRecords.parseEventFile(File(path).readAsBytesSync());
/// final complete = events.header.number('complete') == 1;
/// for (final record in events.records.skip(1)) { ... record.number('ticks'), record.text('describe') ... }
/// ```
final class FileRecords {
  const FileRecords(this.records);

  /// The file's header first (record 0), then a record for each the file holds, in its order.
  final List<VerisenseRecord> records;

  /// The file's header: record 0.
  VerisenseRecord get header => records.first;

  /// Reads an event file, whole. The header: `version`, `header_length`, `record_length`,
  /// `hardware_version`, `file_open_ticks` (the data file's initial timestamp), `rtc_offset_ticks`
  /// (a Shimmer3's offset to real-world time, added to a record's ticks), `config_time`,
  /// `firmware_identifier`, `firmware_major`, `firmware_minor`, `firmware_internal`, `first_seq`,
  /// `opened_for` (1 the session's start, 2 a split) and `inputs`; then `trailing_bytes` (bytes
  /// after the last whole record) and `complete` (1 if it ends with a final record; a file without
  /// one was cut short). Each record after it is one event record: `kind`, `flags`, `seq`, `ticks`,
  /// `channel`, `state` and `dropped`, as an `EventRecord`'s, then `describe`, text, what it says.
  static FileRecords parseEventFile(List<int> data) {
    checkAbi();
    return _read(using((a) => shimmer_host_core_logandstream_event_file_parse(bytesIn(a, data), data.length)));
  }

  /// Reads an audio WAV's header, from the file's first 512 bytes or more of it. [fileLength] is
  /// the whole file's length in bytes, from which a file cut short has its sample count; null where
  /// it is not known, and then the count is from the bytes given where they are more than the
  /// header. One record: `format_version`, `hardware_version`, `mode`, `opened_for` (0 the
  /// session's start, 1 a split), `file_number`, `data_file_ticks`, `config_time`,
  /// `firmware_identifier`, `firmware_major`, `firmware_minor`, `firmware_internal`, `mac` (text),
  /// `decimation`, `gain`, `closed` (0 for a file cut short, whose sizes and summary are not to be
  /// trusted), `fault`, `escape_drains`, `write_errors`, `adf_errors`, `adf_saturation` and
  /// `adf_overflow`; then `data_offset`, `samples_in_header`, `data_bytes_in_header`, `samples`
  /// (the samples the file holds; not there where that is not known), `first_sample_ticks`,
  /// `last_sample_ticks` and `silence_samples`.
  static FileRecords parseAudioWavHeader(List<int> data, {int? fileLength}) {
    checkAbi();
    final length = fileLength ?? 0;
    return _read(using((a) => shimmer_host_core_logandstream_audio_wav_header_parse(bytesIn(a, data), data.length, length)));
  }

  /// Reads an audio fingerprint file, whole. The header: the same fields as a WAV's from
  /// `format_version` to `adf_overflow`, then `layout_version`, `header_length`, `sample_rate_hz`,
  /// `frame_hop_samples`, `chunk_header_length`, `record_length`, `chunk_samples`,
  /// `chunk_hop_samples`, `first_chunk_ticks`, `chunks`, `last_chunk_ticks`, `records` and
  /// `chunks_skipped`; then `last_chunk_truncated` (1 where the last chunk holds fewer records than
  /// it says: ignore that chunk) and `trailing_bytes`. Then, in the file's order, a record per
  /// chunk, its `kind` the text CHUNK, with `index`, `start_ticks`, `declared_records` and
  /// `records` (those the file holds), each followed by a record per landmark of it, its `kind` the
  /// text LANDMARK, with `raw`, `t1`, `dt`, `df`, `f1`, `hash` and `record_ticks` (when it
  /// occurred).
  static FileRecords parseAudioFingerprintFile(List<int> data) {
    checkAbi();
    return _read(using((a) => shimmer_host_core_logandstream_audio_fingerprint_file_parse(bytesIn(a, data), data.length)));
  }

  static FileRecords _read(Pointer<ShimmerFileRecords> r) {
    if (r == nullptr) throw StateError("the shimmer-host-core library could not read a file's records");
    try {
      final refusal = string(shimmer_host_core_file_records_refusal(r));
      if (refusal != null) throw Refused(refusal);
      return FileRecords([
        for (var record = 0; record < shimmer_host_core_file_records_record_count(r); record++)
          VerisenseRecord([
            for (var i = 0; i < shimmer_host_core_file_records_field_count(r, record); i++)
              _field(
                string(shimmer_host_core_file_records_field_key(r, record, i)) ?? '',
                string(shimmer_host_core_file_records_field_text(r, record, i)),
                shimmer_host_core_file_records_field_number(r, record, i),
              ),
          ]),
      ]);
    } finally {
      shimmer_host_core_file_records_free(r);
    }
  }
}

VerisenseField _field(String key, String? text, double number) =>
    text != null ? VerisenseField.text(key, text) : VerisenseField.number(key, number);
