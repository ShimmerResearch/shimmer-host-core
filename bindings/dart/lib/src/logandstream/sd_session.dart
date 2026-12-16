// The files of one logging session read as one recording (C ABI 19).

import 'dart:ffi';

import 'package:ffi/ffi.dart';

import '../core.dart';
import '../errors.dart';
import '../native.dart';
import '../types.dart';
import 'internal.dart';
import 'types.dart';

final _finalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerLogAndStreamSdSession>)>>(
    shimmer_host_core_logandstream_sd_session_free,
  ).cast(),
);

/// Reads the files of one logging session a LogAndStream device wrote to its SD card (`000`, `001`,
/// ...: the firmware opens a new one every hour of sampling) one after another as one recording, as
/// Consensys imports a session.
///
/// [chooseFiles] chooses the files from the names in the session's folder, in the order to read
/// them. Then, for each in turn, [startFile] with its name, its bytes to [receive] in order and in
/// chunks of any size, and [finishFile]; and [finish] at the end. Each call returns the events it
/// produced, as [SdDataFile]'s do: INITIALISED once, for the first file, when [channels] is known; a
/// SAMPLE per record; DISCARDED for a record the firmware never stamped. An ERROR is returned as an
/// event, not thrown, since the session goes on after it: a file whose header is not the first's
/// (the MAC address, the sampling rate, the enabled sensors, the trial ID) is refused, the error
/// naming it and saying why, and the rest of it ignored; and [finish] gives one if no file held a
/// sample. A file holding only its header, or nothing, adds nothing.
///
/// ```dart
/// final session = SdSession();
/// for (final name in SdSession.chooseFiles(Directory(folder).listSync().map((e) => basename(e.path)).toList())) {
///   final events = [
///     ...session.startFile(name),
///     ...session.receive(File('$folder/$name').readAsBytesSync()),
///     ...session.finishFile(),
///   ];
/// }
/// session.finish();
/// ```
///
/// One object reads one session, from one isolate. Its native memory is freed by [dispose], or when
/// it is garbage collected.
final class SdSession implements Finalizable {
  SdSession() : _s = _make() {
    _finalizer.attach(this, _s.cast(), detach: this);
  }

  static Pointer<ShimmerLogAndStreamSdSession> _make() {
    checkAbi();
    final s = shimmer_host_core_logandstream_sd_session_new();
    if (s == nullptr) throw StateError('the shimmer-host-core library could not make an SD session reader');
    return s;
  }

  Pointer<ShimmerLogAndStreamSdSession> _s;

  /// The columns of every sample, in the order of [Event.values], the same in every file: known
  /// from the INITIALISED event on. Empty before.
  List<Channel> get channels => _channels;
  List<Channel> _channels = const [];

  /// Frees the core's reader now. The object cannot be used afterwards.
  void dispose() {
    if (_s == nullptr) return;
    _finalizer.detach(this);
    shimmer_host_core_logandstream_sd_session_free(_s);
    _s = nullptr;
  }

  Pointer<ShimmerLogAndStreamSdSession> get _handle {
    if (_s == nullptr) throw StateError('this SD session reader has been disposed of');
    return _s;
  }

  /// A session's data files from the names in its folder, in the order to read them, which is by
  /// number (`999` before `1000`). A name with a dot is not a data file and is left out; every other
  /// name must be a file's number, given once. Throws [Refused] with the library's reason for a name
  /// that is neither, a number given twice, or no data file at all; [InvalidArgument] for a name
  /// holding a line feed, which no file name does.
  static List<String> chooseFiles(List<String> names) {
    final bad = names.where((n) => n.contains('\n')).firstOrNull;
    if (bad != null) throw InvalidArgument('"$bad" holds a line feed, which no file name does');
    final session = SdSession();
    try {
      final rc = using(
        (a) => shimmer_host_core_logandstream_sd_session_choose_files(session._handle, stringIn(a, names.join('\n'))),
      );
      if (rc == SHIMMER_ERROR_REFUSED) {
        throw Refused(string(shimmer_host_core_logandstream_sd_session_refusal(session._handle)) ?? '');
      }
      check(rc);
      return [for (var i = 0; i < rc; i++) string(shimmer_host_core_logandstream_sd_session_file_name(session._handle, i)) ?? ''];
    } finally {
      session.dispose();
    }
  }

  /// Starts the session's next file, [name] the name it was chosen by, which is what the events say
  /// about the file. A file still open is finished first, and its last events returned.
  List<Event> startFile(String name) {
    check(using((a) => shimmer_host_core_logandstream_sd_session_start_file(_handle, stringIn(a, name))));
    return _drain();
  }

  /// The open file's next bytes, in order.
  List<Event> receive(List<int> data) {
    check(using((a) => shimmer_host_core_logandstream_sd_session_receive(_handle, bytesIn(a, data), data.length)));
    return _drain();
  }

  /// The end of the open file: reports what was left over.
  List<Event> finishFile() {
    check(shimmer_host_core_logandstream_sd_session_finish_file(_handle));
    return _drain();
  }

  /// The end of the session: finishes the open file, then an ERROR if no file held a sample.
  List<Event> finish() {
    check(shimmer_host_core_logandstream_sd_session_finish(_handle));
    return _drain();
  }

  /// The sampling rate in Hz, from the headers; NaN before.
  double get samplingRate => shimmer_host_core_logandstream_sd_session_sampling_rate(_handle);

  /// Records read in the session's files so far, including those dropped.
  int get records => shimmer_host_core_logandstream_sd_session_records(_handle);

  /// Records dropped because the firmware never stamped them, in all the session's files.
  int get droppedRecords => shimmer_host_core_logandstream_sd_session_dropped_records(_handle);

  /// The header's byte 225 (C ABI 22), of the session's last file whose header was accepted:
  /// configuration byte 232, the event channel's settings, as the firmware acted on it for the
  /// file, raw (0xFF from firmware before the field). Null until a header is read.
  int? get buttonLogMode => byteOf(shimmer_host_core_logandstream_sd_session_button_log_mode(_handle));

  /// A Shimmer3R header's byte 226 (C ABI 22), of the same file: configuration byte 233, the audio
  /// recording's settings, likewise. Null until a header is read, and for a Shimmer3.
  int? get audioMode => byteOf(shimmer_host_core_logandstream_sd_session_audio_mode(_handle));

  /// Where a channel is in [Event.values]; null if there is none.
  int? channelIndex(String name, {Format format = Format.calibrated}) => channelIndexIn(_channels, name, format);

  // Internals

  /// Every event the last call produced, an ERROR among them.
  List<Event> _drain() => using((a) {
    final s = _handle;
    final count = a<Uint32>();
    final events = <Event>[];
    String text() => string(shimmer_host_core_logandstream_sd_session_event_text(s)) ?? '';
    for (
      var kind = shimmer_host_core_logandstream_sd_session_next_event(s);
      kind != SHIMMER_EVENT_NONE;
      kind = shimmer_host_core_logandstream_sd_session_next_event(s)
    ) {
      final type = EventType.fromCode(kind);
      switch (type) {
        case EventType.sample:
          final values = doublesOf(shimmer_host_core_logandstream_sd_session_event_values(s, count), count.value);
          final record = bytesOf(shimmer_host_core_logandstream_sd_session_event_packet(s, count), count.value);
          events.add(Event(EventType.sample, values: values, packet: record));
        case EventType.initialised:
          _channels = readChannels(
            shimmer_host_core_logandstream_sd_session_channel_count(s),
            (i) => shimmer_host_core_logandstream_sd_session_channel_name(s, i),
            (i) => shimmer_host_core_logandstream_sd_session_channel_units(s, i),
            (i) => shimmer_host_core_logandstream_sd_session_channel_format(s, i),
          );
          events.add(Event(EventType.initialised, message: text()));
        case EventType.discarded:
          events.add(Event(EventType.discarded, message: text()));
        case EventType.error:
          events.add(Event(EventType.error, message: text()));
        default:
          throw UnknownEvent(kind);
      }
    }
    return events;
  });
}
