// The event markers and audio view (bindings/CAPTURE.md, "Event markers and audio recording"):
// what it shows beside the library's own words. Whether the firmware has the event markers and
// records audio, as the two probes answered; the records the device sends once the markers are on,
// the newest first, with the count of those the link lost; the status's two audio flags; and the
// question Write asks before raw audio is recorded.

import 'package:shimmer_logandstream/shimmer_logandstream.dart';

/// The device's clock, which stamps each record.
const int ticksPerSecond = 32768;

/// The list holds at most the last of them.
const int markersKept = 200;

/// A record's sequence number is 16 bits: 0 follows 65535.
const int sequenceNumbers = 65536;

/// What Write asks before a configuration that keeps raw audio.
const String speechQuestion =
    'Audio Recording is set to keep raw audio, which records speech: everyone near the sensor needs to know. '
    'Write it?';

/// What a probe said: yes, no, or not asked yet.
String asked(bool? answer) {
  if (answer == null) return 'not asked yet';
  return answer ? 'yes' : 'no';
}

/// The status's two audio flags, where the firmware records audio and the last status holds them;
/// null otherwise.
String? audioFlags(DeviceStatus? status, bool? audio) {
  final bool? recording = status?.audioRecording;
  final bool? fault = status?.audioFault;
  if (audio != true || recording == null || fault == null) return null;
  return 'Recording audio: ${recording ? 'yes' : 'no'}; Audio fault: ${fault ? 'yes' : 'no'}';
}

/// Whether a configuration's Audio Recording keeps raw audio, as the library says
/// (`Configuration.audioModeRecordsSpeech`); false where the configuration has no such setting.
bool keepsRawAudio(Configuration c) {
  try {
    return Configuration.audioModeRecordsSpeech(c.get('audio_mode'));
  } on LogAndStreamException {
    return false;
  }
}

/// One record as the view lists it.
final class Marker {
  const Marker(this.seq, this.seconds, this.text);

  /// Its sequence number, the link's own.
  final int seq;

  /// Its time on the device's clock: its ticks, at 32768 a second.
  final double seconds;

  /// What it is, in the library's words.
  final String text;
}

/// The records a device sent since the markers were turned on, the newest first, at most the last
/// 200, and how many the link lost: a gap in their sequence numbers, which are 16 bits, so that 0
/// follows 65535 with nothing lost.
final class EventMarkers {
  final List<Marker> records = [];
  int lost = 0;

  /// The sequence number the next record has if none was lost; null before the first.
  int? _next;

  void add(int seq, int ticks, String text) {
    final int? next = _next;
    if (next != null) lost += (seq - next) % sequenceNumbers;
    _next = (seq + 1) % sequenceNumbers;
    records.insert(0, Marker(seq, ticks / ticksPerSecond, text));
    if (records.length > markersKept) records.removeRange(markersKept, records.length);
  }

  /// The markers were turned on: the link's sequence numbers start again, from 0.
  void restart() {
    _next = null;
  }

  /// Empties the list, and its count of records lost with it; a record lost after this is still
  /// counted.
  void clear() {
    records.clear();
    lost = 0;
  }

  /// How many are listed and how many the link lost.
  String get summary =>
      '${records.length} record(s) listed, the newest first (at most the last $markersKept); '
      '$lost lost on the link, by gaps in their sequence numbers';
}
