// The SD card view (bindings/CAPTURE.md) against the recorded sensor, with no window: the files the
// firmware writes beside a data file, left on the card with Consensys backup layout on and counted,
// and downloaded with each data file, verified and deleted with it, with the layout off.

import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:shimmer_capture/kit/check.dart';
import 'package:shimmer_capture/kit/device.dart';
import 'package:shimmer_capture/kit/event_log.dart';
import 'package:shimmer_capture/kit/recorded.dart';
import 'package:shimmer_capture/kit/sd_card.dart';
import 'package:shimmer_logandstream/shimmer_logandstream.dart';

Future<String> loadTrace(String name) => File('assets/traces/$name.trace').readAsString();

/// A device on a recorded sensor of its own, connected: the handshake, then the two probes, both
/// answered yes, so that its sessions' event files and audio go with them.
Future<(Device, TraceSensor)> connectRecorded() async {
  final TraceSensor sensor = await recordedSensor(loadTrace);
  final Target target = Target('recorded', 'Shimmer3R (recorded)', Transport.recorded, () async => sensor);
  final Device d = Device(target, onChange: () {}, onLog: (LogEntry e) {});
  await d.connect();
  return (d, sensor);
}

/// The paths of the SD commands of one opcode the host wrote to the recorded sensor, in order: each
/// write ends with its path, after a byte that gives the path's length.
List<String> sdPaths(TraceSensor sensor, int opcode) {
  final paths = <String>[];
  for (final Uint8List w in sensor.writes.where((Uint8List w) => w.isNotEmpty && w[0] == opcode)) {
    var k = 1;
    while (k < w.length && w[k] != w.length - k - 1) {
      k++;
    }
    paths.add(utf8.decode(w.sublist(k < w.length ? k + 1 : w.length)));
  }
  return paths;
}

void main() {
  test('a companion ticked itself is taken once, as a companion, and stays with Consensys backup layout', () {
    const data = SdFile('data/T/S-000/000', 10);
    const event = SdFile('events/T/S-000/000', 4);
    bool companion(String path) => !path.startsWith('data/');
    final off = sdTicked([event, data, event], consensys: false, companion: companion);
    expect(off.map((f) => (f.path, f.companion)), [(event.path, true), (data.path, false)]);
    expect(sdTicked([event, data], consensys: true, companion: companion).map((f) => f.path), [data.path]);
    expect(sdTicked([event], consensys: true, companion: companion), isEmpty);
  });

  test('a card path that would leave the chosen folder makes nothing', () async {
    // bindings/CAPTURE.md: a file is made only inside the folder chosen. A path from a device that
    // is not what it says, which would leave it, is refused and nothing is made: by the library's
    // word on the path, and by the app's own check of where the file would lie.
    final Directory root = Directory.systemTemp.createTempSync('shimmer-capture-sd');
    final Directory chosen = Directory('${root.path}/chosen')..createSync();
    final (Device d, TraceSensor _) = await connectRecorded();
    try {
      for (final bool consensys in [false, true]) {
        for (final String hostile in ['../escaped', 'data/../../escaped', r'..\escaped', 'data//000']) {
          final SdCard card = SdCard(d, onChange: () {})
            ..run = SdRun(mac: null, folder: chosen, stamp: 'stamp', consensys: consensys, files: [SdFile(hostile, 4)]);
          final String? problem = await card.resume();
          expect(problem, contains('outside'), reason: hostile);
        }
      }
      expect(root.listSync().map((FileSystemEntity e) => e.uri.pathSegments.where((s) => s.isNotEmpty).last), ['chosen']);
      expect(chosen.listSync(), isEmpty);

      // The app's own check, whatever the library says.
      for (final String hostile in ['../escaped', 'a/../../escaped', '', r'..\x', '/']) {
        expect(sdFileInside(chosen, hostile), isNull, reason: hostile);
      }
      expect(sdFileInside(chosen, 'data/000')!.uri.pathSegments.last, '000');
      expect(sdFileInside(chosen, 'data/../000')!.parent.uri.pathSegments.where((s) => s.isNotEmpty).last, 'chosen');
    } finally {
      await d.disconnect();
      root.deleteSync(recursive: true);
    }
  });

  test('with Consensys backup layout on, the session\'s companion files are listed and left on the card', () async {
    final (Device d, TraceSensor sensor) = await connectRecorded();
    final Directory into = Directory.systemTemp.createTempSync('shimmer-capture-sd');
    try {
      expect((d.f.eventChannel, d.f.audio), (true, true));
      final SdCard card = SdCard(d, onChange: () {});
      expect(await card.open(), isNull);
      const String session = 'data/DefaultTrial_1790927000/Shimmer_2F31-000';
      for (final String path in ['data', 'data/DefaultTrial_1790927000', session]) {
        expect(await card.openFolder(path), isNull, reason: path);
      }
      card.selected = {'$session/000', '$session/001'};
      expect(await card.download(into), isNull);

      // Before the two files, the session's folder listed under events/ (its two event files) and
      // under audio/ (not found: none); the two event files left on the card.
      final List<String> listed = sdPaths(sensor, 0xCC);
      expect(listed.sublist(listed.length - 2), [
        'events/DefaultTrial_1790927000/Shimmer_2F31-000',
        'audio/DefaultTrial_1790927000/Shimmer_2F31-000',
      ]);
      expect(card.folders['events/DefaultTrial_1790927000/Shimmer_2F31-000']?.map((SdEntry e) => e.size), [336, 336]);
      expect(card.folders.containsKey('audio/DefaultTrial_1790927000/Shimmer_2F31-000'), isFalse);
      final SdRun run = card.run!;
      expect(run.consensys, isTrue);
      expect(run.files.map((SdFile f) => f.path), ['$session/000', '$session/001']);
      expect((run.verified.length, run.companionsLeft), (2, 2));
      expect(run.unlisted, isEmpty);
      expect(sdPaths(sensor, 0xC4), ['$session/000', '$session/001']);

      // The deletes as before: the two files, the session's folder and the trial's, under data/ only.
      expect(await card.deleteVerified(), isNull);
      expect(sdPaths(sensor, 0xCA), ['$session/000', '$session/001', session, 'data/DefaultTrial_1790927000']);
      expect((card.at, card.entries.length), ('data', 18));
      expect(d.figures().errors, 0);
    } finally {
      await d.disconnect();
      into.deleteSync(recursive: true);
    }
  }, timeout: const Timeout(Duration(minutes: 1)));

  test('with the layout off, each data file comes with its companions, verified, and they are deleted with it', () async {
    final (Device d, TraceSensor sensor) = await connectRecorded();
    final Directory into = Directory.systemTemp.createTempSync('shimmer-capture-sd');
    try {
      final SdCard card = SdCard(d, onChange: () {})..consensys = false;
      expect(await card.open(), isNull);
      const String trial = 'data/Trial_00/Shimmer_2F31-000';
      for (final String path in ['data', 'data/Trial_00', trial]) {
        expect(await card.openFolder(path), isNull, reason: path);
      }
      expect(card.entries.map((SdEntry e) => e.name), ['000', '001']);
      card.selected = {'$trial/000', '$trial/001'};
      expect(await card.download(into), isNull);

      // The session's folders under events/ and audio/ listed first, the audio in the card's order,
      // which is not the download's; then each data file followed by its event file, its WAV and its
      // fingerprint file, each at its path on the card and verified by its kind's parser.
      final List<String> listed = sdPaths(sensor, 0xCC);
      expect(listed.sublist(listed.length - 2), ['events/Trial_00/Shimmer_2F31-000', 'audio/Trial_00/Shimmer_2F31-000']);
      expect(card.folders['audio/Trial_00/Shimmer_2F31-000']?.map((SdEntry e) => e.name), [
        '000.AFP',
        '000.WAV',
        '001.AFP',
        '001.WAV',
      ]);
      final SdRun run = card.run!;
      expect((run.consensys, run.companionsLeft), (false, 0));
      expect(run.files.map((SdFile f) => f.path), companionDownload);
      expect(run.files.map((SdFile f) => f.companion), [false, true, true, true, false, true, true, true]);
      expect(sdPaths(sensor, 0xC4), companionDownload);
      expect(run.verified, companionDownload);
      expect([for (final String path in companionDownload) described(into, path)], companionFiguresExpected);

      // The eight deleted in that order, then the session's folders under data/, events/ and audio/,
      // and the trial's under data/: no trial's folder under events/ or audio/ was listed.
      expect(await card.deleteVerified(), isNull);
      expect(sdPaths(sensor, 0xCA), [
        ...companionDownload,
        trial,
        'events/Trial_00/Shimmer_2F31-000',
        'audio/Trial_00/Shimmer_2F31-000',
        'data/Trial_00',
      ]);
      expect((card.at, card.entries.length), ('data', 18));
      expect(card.entries.map((SdEntry e) => e.name), isNot(contains('Trial_00')));
      expect(d.figures().errors, 0);
    } finally {
      await d.disconnect();
      into.deleteSync(recursive: true);
    }
  }, timeout: const Timeout(Duration(minutes: 1)));
}
