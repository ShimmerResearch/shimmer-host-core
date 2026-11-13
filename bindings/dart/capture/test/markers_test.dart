// The event markers and audio view (bindings/CAPTURE.md) with no window: the list of markers and
// its count of those the link lost; the view run against the recorded sensor as it was recorded;
// and the question Write asks before raw audio is recorded.

import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:shimmer_capture/kit/check.dart';
import 'package:shimmer_capture/kit/device.dart';
import 'package:shimmer_capture/kit/event_log.dart';
import 'package:shimmer_capture/kit/markers.dart';
import 'package:shimmer_capture/kit/recorded.dart';
import 'package:shimmer_logandstream/shimmer_logandstream.dart';

Future<String> loadTrace(String name) => File('assets/traces/$name.trace').readAsString();

String hex(Uint8List bytes) => bytes.map((int b) => b.toRadixString(16).padLeft(2, '0')).join();

/// The configuration writes (SET_INFOMEM, 0x8C) the recorded sensor was sent, as hex.
List<String> configurationWrites(TraceSensor sensor) =>
    sensor.writes.where((Uint8List w) => w[0] == 0x8c).map(hex).toList();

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
        containsAll(['button_mode', 'log_triggers', 'ttl_input', 'audio_mode', 'sound_level']),
      );
      edit.set('button_mode', 5);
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
