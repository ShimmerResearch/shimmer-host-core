// The event markers and audio view (bindings/CAPTURE.md, "Event markers and audio recording"):
// what it shows beside the library's own words. Whether the firmware has the event markers and
// records audio, as the two probes answered; the records the device sends once the markers are on,
// the newest first, with the count of those the link lost; the status's two audio flags; the
// question Write asks before raw audio is recorded; the list saved as CSV; and an event file, a WAV
// or a fingerprint file opened from this host, read by the library.

import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';

import 'recording.dart';

/// The device's clock, which stamps each record.
const int ticksPerSecond = 32768;

/// The list holds at most the last of them.
const int markersKept = 200;

/// A record's sequence number is 16 bits: 0 follows 65535.
const int sequenceNumbers = 65536;

/// A record's channel when it is of no input.
const int noChannel = 255;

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
  } on ShimmerLibraryException {
    return false;
  }
}

/// One record as the view lists it: an event record's fields, as the library gives them live
/// (`EventRecord`) or from an event file.
final class Marker {
  const Marker(
    this.seq,
    this.ticks,
    this.text, {
    this.kind = 1,
    this.flags = 0,
    this.channel = noChannel,
    this.state = 0,
    this.dropped = 0,
  });

  /// Its sequence number, the link's own.
  final int seq;

  /// Its time on the device's clock, 32768 ticks a second.
  final int ticks;

  /// What it is, in the library's words.
  final String text;

  /// 1 an edge, 2 the inputs' state, 3 a heartbeat, 4 edges lost.
  final int kind;

  /// Bit 0 a time latched by hardware, bit 1 an edge put back by the debounce, bit 2 read late,
  /// bit 7 the last record of a file.
  final int flags;

  /// 0 the button, 1 the TTL input, 255 none.
  final int channel;

  /// Every input's state after it: bit 0 the button held, bit 1 the TTL input high.
  final int state;

  /// The edges dropped.
  final int dropped;

  /// Its time on the device's clock, in seconds.
  double get seconds => ticks / ticksPerSecond;
}

/// The records a device sent since the markers were turned on, or an event file's in their place:
/// the newest first, at most the last 200 shown, every one since the list was last cleared kept for
/// its CSV, and how many the link lost: a gap in their sequence numbers, which are 16 bits, so that
/// 0 follows 65535 with nothing lost.
final class EventMarkers {
  /// The newest first, at most the last 200.
  final List<Marker> records = [];

  /// Every record since the list was last cleared, the oldest first: what Save as CSV writes.
  final List<Marker> all = [];
  int lost = 0;

  /// The event file the list shows, by its name; null while it shows the records sent live.
  String? file;

  /// Added to a record's ticks for its time since the Unix epoch: the event file's
  /// `rtc_offset_ticks`, and 0 for the records sent live.
  int offsetTicks = 0;

  /// The sequence number the next record has if none was lost; null before the first.
  int? _next;

  /// The CSV's source: `file` while the list shows an event file, `live` otherwise.
  String get source => file == null ? 'live' : 'file';

  /// A record arrived live. One arriving while the list shows a file clears it, and starts it
  /// afresh.
  void add(
    int seq,
    int ticks,
    String text, {
    int kind = 1,
    int flags = 0,
    int channel = noChannel,
    int state = 0,
    int dropped = 0,
  }) {
    addMarker(Marker(seq, ticks, text, kind: kind, flags: flags, channel: channel, state: state, dropped: dropped));
  }

  /// A record arrived live, as [add].
  void addMarker(Marker m) {
    if (file != null) clear();
    final int? next = _next;
    if (next != null) lost += (m.seq - next) % sequenceNumbers;
    _next = (m.seq + 1) % sequenceNumbers;
    _show(m);
  }

  /// An event file's records, read by the library, in place of the list: its name, its records
  /// after the header in the file's order, and its `rtc_offset_ticks`. The link's numbering goes
  /// on.
  void showFile(String name, List<Marker> markers, {required int offsetTicks}) {
    clear();
    file = name;
    this.offsetTicks = offsetTicks;
    markers.forEach(_show);
  }

  void _show(Marker m) {
    all.add(m);
    records.insert(0, m);
    if (records.length > markersKept) records.removeRange(markersKept, records.length);
  }

  /// The markers were turned on: the link's sequence numbers start again, from 0.
  void restart() {
    _next = null;
  }

  /// Empties the list, and its count of records lost with it, and shows the records sent live
  /// again; a record lost after this is still counted.
  void clear() {
    records.clear();
    all.clear();
    lost = 0;
    file = null;
    offsetTicks = 0;
  }

  /// How many are listed and how many the link lost; or the event file shown.
  String get summary => file != null
      ? 'The event file $file: ${all.length} record(s), the newest first (at most the last $markersKept shown); '
            'a record arriving live clears it'
      : '${records.length} record(s) listed, the newest first (at most the last $markersKept); '
            '$lost lost on the link, by gaps in their sequence numbers';
}

// Save as CSV

/// The CSV's row of names.
const String eventCsvNames = 'source,seq,type,event,channel,button,ttl,flags,ticks,unix_ms,time_utc,dropped';

/// A record's time in milliseconds since the Unix epoch: `(ticks + offset) / 32.768`, the offset an
/// event file's `rtc_offset_ticks` and 0 for a live record.
double eventUnixMs(int ticks, int offsetTicks) => (ticks + offsetTicks) / 32.768;

/// A time in milliseconds since the Unix epoch in UTC, as ISO 8601 with milliseconds
/// (`2026-11-16T09:30:00.125Z`): the milliseconds taken whole toward zero, as a JavaScript Date
/// takes them.
String isoUtc(double unixMs) => DateTime.fromMillisecondsSinceEpoch(unixMs.truncate(), isUtc: true).toIso8601String();

/// A record's row: the source; the sequence number; the type; the library's words for it; the
/// channel (0 the button, 1 the TTL input, empty for none); the button held and the TTL input high,
/// 1 or 0; the flags as `0x` and two lower-case hex digits; the ticks; the time in milliseconds
/// since the Unix epoch with three decimals, and in UTC; the edges dropped. Cells as a recording's.
String eventCsvRow(Marker m, {required String source, required int offsetTicks}) {
  final double unixMs = eventUnixMs(m.ticks, offsetTicks);
  return [
    source,
    '${m.seq}',
    '${m.kind}',
    m.text,
    m.channel == noChannel ? '' : '${m.channel}',
    m.state & 1 != 0 ? '1' : '0',
    m.state & 2 != 0 ? '1' : '0',
    '0x${m.flags.toRadixString(16).padLeft(2, '0')}',
    '${m.ticks}',
    unixMs.toStringAsFixed(3),
    isoUtc(unixMs),
    '${m.dropped}',
  ].map(csvCell).join(',');
}

/// The list as CSV: the row of names, then a row per record since it was last cleared, the oldest
/// first; lines ending CRLF.
String eventCsv(EventMarkers markers) => [
  eventCsvNames,
  for (final Marker m in markers.all) eventCsvRow(m, source: markers.source, offsetTicks: markers.offsetTicks),
].map((String line) => '$line\r\n').join();

/// `events_<source>_<time>.csv`: the source `live` or `file`, and when it was saved in UTC, ISO 8601
/// with `:` and `.` as `-` (`events_live_2026-11-16T09-30-00-125Z.csv`).
String eventCsvFileName(String source, DateTime saved) =>
    'events_${source}_${isoUtc(saved.millisecondsSinceEpoch.toDouble()).replaceAll(RegExp('[:.]'), '-')}.csv';

// Opening a file

/// A file the firmware writes beside a data file, by its name's extension in any case: `.WAV` a WAV,
/// `.AFP` a fingerprint file, anything else an event file.
enum CompanionFile {
  events,
  wav,
  fingerprint;

  static CompanionFile of(String name) {
    final int dot = name.lastIndexOf('.');
    final String extension = dot < 0 || name.lastIndexOf('/') > dot ? '' : name.substring(dot + 1).toUpperCase();
    return switch (extension) {
      'WAV' => CompanionFile.wav,
      'AFP' => CompanionFile.fingerprint,
      _ => CompanionFile.events,
    };
  }

  /// Reads the file's bytes, whole, by the library's parser for its kind: a WAV by its header, with
  /// its length. Throws the library's refusal ([Refused]).
  FileRecords read(List<int> data) => switch (this) {
    CompanionFile.events => FileRecords.parseEventFile(data),
    CompanionFile.wav => FileRecords.parseAudioWavHeader(data, fileLength: data.length),
    CompanionFile.fingerprint => FileRecords.parseAudioFingerprintFile(data),
  };
}

/// What the view shows of a file the library read: its name, then each field of its header as the
/// library names it, `key: value`, a number as the recording writes one and text as it is; for a
/// fingerprint file, then the count of its CHUNK records and of its LANDMARK records.
List<String> fileSummary(String name, CompanionFile kind, FileRecords file) {
  final List<String?> kinds = [for (final FieldRecord r in file.records.skip(1)) r.text('kind')];
  return [
    name,
    for (final Field f in file.header.fields) '${f.key}: ${f.text ?? csvNumber(f.number!)}',
    if (kind == CompanionFile.fingerprint) ...[
      'CHUNK records: ${kinds.where((String? k) => k == 'CHUNK').length}',
      'LANDMARK records: ${kinds.where((String? k) => k == 'LANDMARK').length}',
    ],
  ];
}

/// An event file's records after its header, as the event channel sends them.
List<Marker> eventFileMarkers(FileRecords file) => [
  for (final FieldRecord r in file.records.skip(1))
    Marker(
      (r.number('seq') ?? 0).toInt(),
      (r.number('ticks') ?? 0).toInt(),
      r.text('describe') ?? '',
      kind: (r.number('kind') ?? 0).toInt(),
      flags: (r.number('flags') ?? 0).toInt(),
      channel: (r.number('channel') ?? noChannel).toInt(),
      state: (r.number('state') ?? 0).toInt(),
      dropped: (r.number('dropped') ?? 0).toInt(),
    ),
];

/// A file opened from this host, as the view shows it: what the library read of it, or its name and
/// the library's refusal.
final class OpenedFile {
  const OpenedFile(this.lines, {required this.refused});
  final List<String> lines;
  final bool refused;
}
