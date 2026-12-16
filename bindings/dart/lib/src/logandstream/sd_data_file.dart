import 'dart:ffi';

import 'package:ffi/ffi.dart';

import '../core.dart';
import '../errors.dart';
import '../native.dart';
import '../types.dart';
import 'internal.dart';
import 'types.dart';

final _finalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerLogAndStreamSdDataFile>)>>(
    shimmer_host_core_logandstream_sd_data_file_free,
  ).cast(),
);

/// An SD data file this library does not read: one from unsupported hardware or firmware, one
/// whose header is cut short, or one logged with SD sync (Consensys PRO imports those). The
/// message is the core's. The reader takes nothing more after it.
final class SdDataFileException implements Exception {
  const SdDataFileException(this.message, this.eventsBefore);
  final String message;

  /// What the same call produced before the error, in order; usually nothing.
  final List<Event> eventsBefore;

  @override
  String toString() => message;
}

/// Reads one SD data file a LogAndStream device logged to its SD card (`000`, `001`, ... in a
/// session's folder), as Consensys imports it.
///
/// The host passes the file's bytes to [receive] in order, in chunks of any size, then calls
/// [finish] at the end. Each call returns the events it produced: INITIALISED once the header is
/// read, when [channels] is known; a SAMPLE per record, with the same channels as a streamed packet
/// and the SD clocks in place of the Bluetooth-only ones; and DISCARDED for a record the firmware
/// never stamped, or bytes at the end that are not a whole record. A file this library does not
/// read throws [SdDataFileException].
///
/// ```dart
/// final file = SdDataFile();
/// await for (final chunk in File(path).openRead()) {
///   for (final event in file.receive(chunk)) { ... }
/// }
/// file.finish();
/// ```
///
/// One object reads one file, since each file of a session carries its own header and clocks.
final class SdDataFile implements Finalizable {
  SdDataFile() : _f = afterAbiCheck(shimmer_host_core_logandstream_sd_data_file_new) {
    if (_f == nullptr) throw StateError('the shimmer-host-core library could not make an SD data file reader');
    _finalizer.attach(this, _f.cast(), detach: this);
  }

  Pointer<ShimmerLogAndStreamSdDataFile> _f;

  /// The columns of every sample, in the order of [Event.values]: known from the INITIALISED event
  /// on. Empty before.
  List<Channel> get channels => _channels;
  List<Channel> _channels = const [];

  /// Frees the core's reader now. The object cannot be used afterwards.
  void dispose() {
    if (_f == nullptr) return;
    _finalizer.detach(this);
    shimmer_host_core_logandstream_sd_data_file_free(_f);
    _f = nullptr;
  }

  Pointer<ShimmerLogAndStreamSdDataFile> get _handle {
    if (_f == nullptr) throw StateError('this SD data file reader has been disposed of');
    return _f;
  }

  /// The file's next bytes, in order.
  List<Event> receive(List<int> data) {
    check(using((a) => shimmer_host_core_logandstream_sd_data_file_receive(_handle, bytesIn(a, data), data.length)));
    return _drain();
  }

  /// The end of the file: reports what was left over.
  List<Event> finish() {
    check(shimmer_host_core_logandstream_sd_data_file_finish(_handle));
    return _drain();
  }

  /// The sampling rate in Hz, from the header; NaN before.
  double get samplingRate => shimmer_host_core_logandstream_sd_data_file_sampling_rate(_handle);

  /// Records read so far, including those dropped.
  int get records => shimmer_host_core_logandstream_sd_data_file_records(_handle);

  /// Records dropped because the firmware never stamped them.
  int get droppedRecords => shimmer_host_core_logandstream_sd_data_file_dropped_records(_handle);

  /// The header's byte 225 (C ABI 22): configuration byte 232, the event channel's settings, as
  /// the firmware acted on it for the file, raw (0xFF from firmware before the field). Null until
  /// the header is read.
  int? get buttonLogMode => byteOf(shimmer_host_core_logandstream_sd_data_file_button_log_mode(_handle));

  /// A Shimmer3R header's byte 226 (C ABI 22): configuration byte 233, the audio recording's
  /// settings, likewise (`Configuration.audioModeRecordsSpeech` says whether it kept raw audio).
  /// Null until the header is read, and for a Shimmer3.
  int? get audioMode => byteOf(shimmer_host_core_logandstream_sd_data_file_audio_mode(_handle));

  /// What to tell a person about the header's calibrations (C ABI 30), as
  /// `LogAndStreamProtocol.calibrationWarnings` for a connection; empty until the header is read.
  /// Found afresh each time. See [CalibrationWarning].
  List<CalibrationWarning> get calibrationWarnings {
    final f = _handle;
    return List.generate(
      shimmer_host_core_logandstream_sd_data_file_calibration_warning_count(f),
      (i) => CalibrationWarning(
        key: string(shimmer_host_core_logandstream_sd_data_file_calibration_warning_key(f, i)) ?? '',
        message: string(shimmer_host_core_logandstream_sd_data_file_calibration_warning(f, i)) ?? '',
      ),
    );
  }

  /// Where a channel is in [Event.values]; null if there is none.
  int? channelIndex(String name, {Format format = Format.calibrated}) => channelIndexIn(_channels, name, format);

  /// Every event the last call produced; an ERROR is thrown, after the events before it.
  List<Event> _drain() => using((a) {
    final f = _handle;
    final count = a<Uint32>();
    final events = <Event>[];
    String? error;
    String text() => string(shimmer_host_core_logandstream_sd_data_file_event_text(f)) ?? '';
    for (
      var kind = shimmer_host_core_logandstream_sd_data_file_next_event(f);
      kind != SHIMMER_EVENT_NONE;
      kind = shimmer_host_core_logandstream_sd_data_file_next_event(f)
    ) {
      switch (EventType.fromCode(kind)) {
        case EventType.sample:
          final values = doublesOf(shimmer_host_core_logandstream_sd_data_file_event_values(f, count), count.value);
          final record = bytesOf(shimmer_host_core_logandstream_sd_data_file_event_packet(f, count), count.value);
          events.add(Event(EventType.sample, values: values, packet: record));
        case EventType.initialised:
          _channels = readChannels(
            shimmer_host_core_logandstream_sd_data_file_channel_count(f),
            (i) => shimmer_host_core_logandstream_sd_data_file_channel_name(f, i),
            (i) => shimmer_host_core_logandstream_sd_data_file_channel_units(f, i),
            (i) => shimmer_host_core_logandstream_sd_data_file_channel_format(f, i),
          );
          events.add(Event(EventType.initialised, message: text()));
        case EventType.discarded:
          events.add(Event(EventType.discarded, message: text()));
        case EventType.error:
          error = text();
        default:
          throw UnknownEvent(kind);
      }
    }
    if (error != null) throw SdDataFileException(error, events);
    return events;
  });
}
