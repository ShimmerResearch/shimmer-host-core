// The event markers and audio view (bindings/CAPTURE.md) with no window: the list of markers and
// its count of those the link lost; where each is drawn on the plot; the list saved as CSV; an event
// file, a WAV and a fingerprint file opened; the view run against the recorded sensor as it was
// recorded; and the question Write asks before raw audio is recorded.

import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:shimmer_capture/kit/check.dart';
import 'package:shimmer_capture/kit/device.dart';
import 'package:shimmer_capture/kit/event_log.dart';
import 'package:shimmer_capture/kit/markers.dart';
import 'package:shimmer_capture/kit/plot.dart';
import 'package:shimmer_capture/kit/recorded.dart';
import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';

import 'conformance_traces.dart';

Future<String> loadTrace(String name) => File('assets/traces/$name.trace').readAsString();

String hex(Uint8List bytes) => bytes.map((int b) => b.toRadixString(16).padLeft(2, '0')).join();

/// The configuration writes (SET_INFOMEM, 0x8C) the recorded sensor was sent, as hex.
List<String> configurationWrites(TraceSensor sensor) =>
    sensor.writes.where((Uint8List w) => w[0] == 0x8c).map(hex).toList();

/// The bytes of the [n]th file (from 0) a file records trace reads, decoded from its hex as the
/// binding's replay decodes them: real files the firmware writes beside a data file.
List<int> fileRecordsBytes(String trace, int n) {
  final List<String> calls = conformanceTrace(
    trace,
  ).readAsLinesSync().where((String l) => l.startsWith('call\t')).toList();
  // A WAV's call gives the file's length before its bytes.
  final String digits = calls[n].split('\t').last.trim();
  return [for (var i = 0; i + 1 < digits.length; i += 2) int.parse(digits.substring(i, i + 2), radix: 16)];
}

/// A device that is not connected, for what needs none: a file opened from this host.
Device unconnected() => Device(
  Target('recorded', 'Shimmer3R (recorded)', Transport.recorded, () async => throw StateError('not connected')),
  onChange: () {},
  onLog: (LogEntry e) {},
);

/// A device on a recorded sensor of its own, connected: the handshake, then the two probes.
Future<(Device, TraceSensor)> connectRecorded() async {
  final TraceSensor sensor = await recordedSensor(loadTrace);
  final Target target = Target('recorded', 'Shimmer3R (recorded)', Transport.recorded, () async => sensor);
  final Device d = Device(target, onChange: () {}, onLog: (LogEntry e) {});
  await d.connect();
  return (d, sensor);
}

void main() {
  group('the list of event markers', () {
    test('is the newest first, and counts what the link lost by the gaps in the sequence numbers', () {
      final EventMarkers markers = EventMarkers();
      markers.add(0, 32768, 'Initial state');
      markers.add(1, 49152, 'Button pressed');
      expect(markers.lost, 0);
      // 2 and 3 never came.
      markers.add(4, 65536, 'Button released');
      expect(markers.lost, 2);
      expect(markers.records.map((Marker m) => m.seq), [4, 1, 0]);
      expect(markers.records.map((Marker m) => m.seconds), [2.0, 1.5, 1.0]);
      expect(markers.records.first.text, 'Button released');
      expect(markers.summary, startsWith('3 record(s) listed, the newest first (at most the last 200); 2 lost'));
    });

    test('starts its count again when the markers are turned on, and Clear empties the list and the count', () {
      final EventMarkers markers = EventMarkers();
      markers.add(7, 0, 'Button pressed');
      markers.add(9, 0, 'Button released');
      expect(markers.lost, 1);
      // Turned on again: the link's sequence numbers start from 0, which is no gap.
      markers.restart();
      markers.add(0, 0, 'Initial state');
      expect(markers.lost, 1);
      expect(markers.records.length, 3);
      markers.clear();
      expect(markers.records, isEmpty);
      expect(markers.lost, 0);
      // A record lost after Clear is still counted.
      markers.add(2, 0, 'Button pressed');
      expect(markers.lost, 1);
    });

    test('counts across the sequence numbers\' wrap: 0 follows 65535', () {
      final EventMarkers none = EventMarkers();
      for (final int seq in [65534, 65535, 0, 1]) {
        none.add(seq, 0, 'Button pressed');
      }
      expect(none.lost, 0, reason: 'nothing lost across the wrap');

      final EventMarkers some = EventMarkers();
      some.add(65534, 0, 'Button pressed');
      // 65535, 0 and 1 never came.
      some.add(2, 0, 'Button released');
      expect(some.lost, 3);
      some.add(3, 0, 'Button pressed');
      expect(some.lost, 3);
    });

    test('holds at most the last 200', () {
      final EventMarkers markers = EventMarkers();
      for (var seq = 0; seq < 250; seq++) {
        markers.add(seq, seq, 'Button pressed');
      }
      expect(markers.records.length, 200);
      expect(markers.records.first.seq, 249);
      expect(markers.records.last.seq, 50);
      expect(markers.lost, 0);
    });

    test('what a probe said is yes, no, or not asked yet', () {
      expect([asked(true), asked(false), asked(null)], ['yes', 'no', 'not asked yet']);
      expect(audioFlags(null, true), isNull);
    });
  });

  group('the event markers on the plot', () {
    test('each is drawn at its distance from the latest sample', () {
      // bindings/CAPTURE.md's cases: a record's ticks, the latest sample's raw Timestamp, and where
      // the record is drawn with that sample at 12.5 s.
      final List<(int, int, double)> cases = [
        (1000000, 967232, 13.5),
        (83616, 100000, 12.0),
        (16777472, 16776960, 12.515625), // the timestamp wrapped since
        (16776960, 256, 12.484375), // before the wrap
        (0x0123456789AB, 6782174, 12.600006103515625),
        (8388608, 0, -243.5), // half the 24 bits away
      ];
      for (final (int ticks, int timestamp, double x) in cases) {
        expect(markerX(ticks, timestamp, 12.5), x, reason: '$ticks against $timestamp');
      }
    });

    test("edges and losses of edges are drawn, coloured for their input; the inputs' state and heartbeats are not", () {
      Marker record(int kind, int channel) => Marker(0, 1000000, 'words', kind: kind, channel: channel);
      final PlotMarker press = plotMarker(record(1, 0), 967232, 12.5)!;
      expect((press.x, press.label, press.input), (13.5, 'words', MarkerInput.button));
      expect(plotMarker(record(1, 1), 967232, 12.5)!.input, MarkerInput.ttl);
      expect(plotMarker(record(4, noChannel), 967232, 12.5)!.input, MarkerInput.other);
      expect(plotMarker(record(2, noChannel), 967232, 12.5), isNull);
      expect(plotMarker(record(3, noChannel), 967232, 12.5), isNull);
    });

    test('a label closer than 40 pixels to the last one drawn is left out', () {
      expect(markerLabelled([0, 30, 41, 80, 81.5, 200]), [true, false, true, false, true, true]);
      expect(markerLabelled([0, 40, 79.5, 80]), [true, true, false, true], reason: 'one exactly 40 away is drawn');
    });

    test('at most the last 500 are kept, in time order, the earliest dropped first; Clear empties them', () {
      final PlotMarkers plot = PlotMarkers();
      plot.add(const PlotMarker(2, 'b', MarkerInput.button));
      plot.add(const PlotMarker(1, 'a', MarkerInput.button));
      expect(plot.markers.map((PlotMarker m) => m.label), ['a', 'b']);
      for (var i = 0; i < 600; i++) {
        plot.add(PlotMarker(10.0 + i, '$i', MarkerInput.ttl));
      }
      expect(plot.markers.length, 500);
      expect((plot.markers.first.label, plot.markers.last.label), ('100', '599'));
      plot.clear();
      expect(plot.markers, isEmpty);
    });
  });

  group('the event markers saved as CSV', () {
    test("a record's time in milliseconds since the epoch and in UTC", () {
      // bindings/CAPTURE.md's cases.
      final List<(int, int, String, String)> cases = [
        (58812707639296, 0, '1794821400125.000', '2026-11-16T09:30:00.125Z'),
        (58812707639297, 0, '1794821400125.031', '2026-11-16T09:30:00.125Z'),
        (58812707639296, -117964800, '1794817800125.000', '2026-11-16T08:30:00.125Z'),
      ];
      for (final (int ticks, int offset, String unixMs, String utc) in cases) {
        final double ms = eventUnixMs(ticks, offset);
        expect(ms.toStringAsFixed(3), unixMs);
        expect(isoUtc(ms), utc);
      }
      // The milliseconds are taken whole, not rounded: .998 is still the 59th.
      expect(isoUtc(1793355451059.998), '2026-10-30T10:17:31.059Z');
    });

    test('named for its source and when it was saved, a row of names, then a row per record; CRLF', () {
      final DateTime saved = DateTime.fromMillisecondsSinceEpoch(1794821400125, isUtc: true);
      expect(eventCsvFileName('live', saved), 'events_live_2026-11-16T09-30-00-125Z.csv');
      expect(eventCsvFileName('file', saved), 'events_file_2026-11-16T09-30-00-125Z.csv');
      expect(eventCsvNames, 'source,seq,type,event,channel,button,ttl,flags,ticks,unix_ms,time_utc,dropped');

      // A live record: its offset 0.
      final EventMarkers markers = EventMarkers();
      markers.add(7, 58812707639296, 'TTL high', kind: 1, flags: 0x05, channel: 1, state: 2, dropped: 3);
      const String live = 'live,7,1,TTL high,1,0,1,0x05,58812707639296,1794821400125.000,2026-11-16T09:30:00.125Z,3';
      expect(eventCsvRow(markers.all.single, source: 'live', offsetTicks: 0), live);
      expect(eventCsv(markers), '$eventCsvNames\r\n$live\r\n');
      // A cell with a comma is quoted, as a recording's.
      expect(eventCsvRow(const Marker(1, 0, 'a, b'), source: 'live', offsetTicks: 0), contains(',"a, b",'));

      // An event file's records, read by the library: the first, a press; the last, which is of no
      // input; every one since the list was cleared, the oldest first, not just the 200 shown.
      final FileRecords file = CompanionFile.events.read(fileRecordsBytes('file_records_event_files', 0));
      markers.showFile('000', eventFileMarkers(file), offsetTicks: 0);
      final List<String> lines = eventCsv(markers).split('\r\n');
      expect(lines.length, 1 + 17 + 1);
      expect(lines.last, isEmpty);
      expect(lines[1], 'file,0,1,Button pressed,0,1,0,0x00,58764666458276,1793355299630.005,2026-10-30T10:14:59.630Z,0');
      expect(lines[17], 'file,16,3,End of file,,0,0,0x80,58764671420334,1793355451059.998,2026-10-30T10:17:31.059Z,0');
      expect(eventCsv(markers).replaceAll('\r\n', ''), isNot(contains('\n')));
    });
  });

  group('a file opened from this host', () {
    test("a file's kind is its extension in any case", () {
      expect([CompanionFile.of('000.WAV'), CompanionFile.of('001.wav')], [CompanionFile.wav, CompanionFile.wav]);
      expect(CompanionFile.of('000.aFp'), CompanionFile.fingerprint);
      expect([CompanionFile.of('000'), CompanionFile.of('000.bin')], [CompanionFile.events, CompanionFile.events]);
    });

    test("each kind read and shown; an event file's records replace the list; a refusal leaves it", () {
      final Device d = unconnected();

      // A WAV: its header's fields, numbers as the recording writes them.
      final OpenedFile wav = d.openFile('000.wav', fileRecordsBytes('file_records_audio_wav_headers', 0));
      expect(wav.refused, isFalse);
      expect(wav.lines.first, '000.wav');
      expect(wav.lines, containsAll(['format_version: 1', 'mode: 3', 'mac: CF9B9E3615BC', 'gain: -8', 'samples: 57600000']));

      // A fingerprint file: its header, then the count of its CHUNK and LANDMARK records.
      final OpenedFile fingerprint = d.openFile('000.Afp', fileRecordsBytes('file_records_audio_fingerprint_files', 0));
      expect(fingerprint.lines.first, '000.Afp');
      expect(fingerprint.lines, containsAll(['sample_rate_hz: 16000', 'chunks: 2']));
      expect(fingerprint.lines.sublist(fingerprint.lines.length - 2), ['CHUNK records: 2', 'LANDMARK records: 3']);
      expect(d.markers.all, isEmpty, reason: 'neither a WAV nor a fingerprint file is listed');

      // An event file (no extension): its header, and its 17 records in place of the list.
      final OpenedFile events = d.openFile('000', fileRecordsBytes('file_records_event_files', 0));
      expect(events.lines.first, '000');
      expect(events.lines, containsAll(['file_open_ticks: 58764666478592', 'complete: 1']));
      expect((d.markers.file, d.markers.source), ('000', 'file'));
      expect((d.markers.all.length, d.markers.records.length), (17, 17));
      expect((d.markers.all.first.text, d.markers.records.first.text), ('Button pressed', 'End of file'));
      expect(d.markers.summary, startsWith('The event file 000: 17 record(s)'));

      // A file the library does not read: its refusal, and the list as it was.
      final OpenedFile refused = d.openFile('001', [0, 1, 2, 3, 4, 5, 6, 7]);
      expect(refused.refused, isTrue);
      expect(refused.lines, ['001', r'not an event file: it starts "\0\u{1}\u{2}\u{3}", not "SEVT"']);
      expect((d.markers.file, d.markers.all.length), ('000', 17));
    });

    test('a record arriving live clears an event file from the list', () async {
      final (Device d, TraceSensor _) = await connectRecorded();
      try {
        d.openFile('000', fileRecordsBytes('file_records_event_files', 0));
        expect(d.markers.file, '000');
        await d.setEventStream(true);
        expect(await eventually(5, () => d.markers.records.length >= 3 && d.markers.file == null), isTrue);
        expect(d.markers.source, 'live');
        expect(d.markers.all.map((Marker m) => m.text), ['Initial state', 'Button pressed', 'Button released']);
        await d.setEventStream(false);
        expect(d.figures().errors, 0);
      } finally {
        await d.disconnect();
      }
    }, timeout: const Timeout(Duration(minutes: 1)));
  });

  test('the view against the recorded sensor, as it was recorded', () async {
    final (Device d, TraceSensor sensor) = await connectRecorded();
    try {
      // Asked once, at READY: both yes, and the markers off.
      expect((d.f.eventChannel, d.f.audio), (true, true));
      expect(d.f.probes, 1);
      expect(d.f.eventStreaming, isFalse);
      expect(d.f.busy, isNull);
      expect(d.f.hardware, 'Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.026, 51.2 Hz, packet size 23');

      // The configuration taken after the probes has both bytes' settings; the recorded edit.
      final Configuration edit = d.editConfiguration()!;
      expect(
        edit.settings.map((Setting s) => s.key),
        containsAll(['button_mode', 'ttl_input', 'audio_mode', 'sound_level']),
      );
      // Its button mode is "As before": the log triggers are held, not offered, until the mode leaves it.
      expect(edit.settings.map((Setting s) => s.key), isNot(contains('log_triggers')));
      expect(edit.settingGate('log_triggers'), contains('As before'));
      edit.set('button_mode', 5);
      expect(edit.settings.map((Setting s) => s.key), contains('log_triggers'));
      edit.set('ttl_input', 1);
      edit.set('audio_mode', 1);
      var questions = 0;
      Future<bool> answer(String question) async {
        questions++;
        return false;
      }

      final bool written = await d.writeEdit(edit, confirm: answer);
      edit.dispose();
      expect(written, isTrue);
      expect(questions, 0, reason: 'the fingerprint keeps no raw audio');
      expect(d.f.firmwareChecks, 0);
      expect(d.f.configurationComplete, isTrue, reason: d.f.configurationResult);
      expect(d.f.configurationResult, 'configuration: 1 configuration chunk(s) written and read back');
      // One configuration write, the recorded one byte for byte.
      final String trace = await loadTrace('events_and_audio_view');
      final String line = trace.split('\n').firstWhere((String l) => l.startsWith('write\t8c'));
      expect(configurationWrites(sensor), [line.trim().substring('write\t'.length)]);
      expect(d.deviceConfiguration.sublist(232, 234), [0x25, 0x01]);

      await d.setEventStream(true);
      expect(d.f.eventStream, startsWith('event stream on: acknowledged'));
      expect(d.f.eventStreaming, isTrue);
      // The inputs' state with the acknowledgement; the press and its release as recorded, 1.5 s on.
      expect(await eventually(5, () => d.markers.records.length >= 3), isTrue);
      expect(d.markers.records.map((Marker m) => (m.seq, m.text)), [
        (2, 'Button released'),
        (1, 'Button pressed'),
        (0, 'Initial state'),
      ]);
      expect(d.markers.lost, 0);
      expect(d.markers.records.last.seconds, closeTo(58686177394917 / 32768, 0.001));

      await d.readEventStatus();
      expect(d.f.eventStatus, startsWith('inputs 0x03, streaming, TTL armed, state 0x00, next seq 3, '));
      await d.readAudioStatus();
      expect(d.f.audioStatus, startsWith('mode 1, Off, fault: None, '));

      await d.setEventStream(false);
      expect(d.f.eventStream, 'event stream off: acknowledged; the firmware has the event channel');
      expect(d.f.eventStreaming, isFalse);
      d.clearMarkers();
      expect(d.markers.records, isEmpty);
      expect(d.figures().errors, 0);
      expect(d.figures().ready, isTrue);
    } finally {
      await d.disconnect();
    }
  }, timeout: const Timeout(Duration(minutes: 1)));

  test('Write asks before raw audio is recorded, and writes nothing if the answer is no', () async {
    final (Device d, TraceSensor sensor) = await connectRecorded();
    try {
      final List<String> questions = [];
      Future<bool> no(String question) async {
        questions.add(question);
        return false;
      }

      // Raw audio (3), on a device whose own Audio Recording is off: asked, and not written.
      final Configuration raw = d.editConfiguration()!;
      raw.set('audio_mode', 3);
      expect(keepsRawAudio(raw), isTrue);
      expect(d.asksAboutSpeech(raw), isTrue);
      final int writes = d.f.configurationWrites;
      expect(await d.writeEdit(raw, confirm: no), isFalse);
      raw.dispose();
      expect(questions, [speechQuestion]);
      expect(configurationWrites(sensor), isEmpty);
      expect(d.f.configurationWrites, writes);

      // The fingerprint (1) keeps no raw audio: not asked, and written.
      final Configuration fingerprint = d.editConfiguration()!;
      fingerprint.set('audio_mode', 1);
      expect(keepsRawAudio(fingerprint), isFalse);
      expect(d.asksAboutSpeech(fingerprint), isFalse);
      expect(await d.writeEdit(fingerprint, confirm: no), isTrue);
      fingerprint.dispose();
      expect(questions, hasLength(1), reason: 'not asked again');
      expect(configurationWrites(sensor), hasLength(1));
      expect(d.f.configurationWrites, writes + 1);
    } finally {
      await d.disconnect();
    }
  }, timeout: const Timeout(Duration(minutes: 1)));
}
