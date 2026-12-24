// The calls of C ABI 49 through the Dart binding: a docked unit's configuration given the card's
// calibration file, a calibration typed for a range not in use, and the dump to write back to the
// card. On the recorded Shimmer3 its dock trace connects, with the file the trace of a docked range
// change gives it. The same checks as the library's own tests of its C ABI.

import 'dart:io';
import 'dart:typed_data';

import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

const traces = '../../conformance/traces/logandstream';

/// The MPU9x50 gyro's dump sensor ID.
const gyro = 30;

/// A dock that has made [trace]'s connection: its connect, receive and tick calls.
DockProtocol docked(String trace) {
  final d = DockProtocol();
  for (final line in File('$traces/$trace.trace').readAsLinesSync()) {
    final call = line.split('\t');
    if (call[0] != 'call') continue;
    final (m, w) = (int.parse(call[2]), int.parse(call[3]));
    switch (call[1]) {
      case 'connect':
        d.connect(monotonicMs: m, wallMs: w);
      case 'receive':
        d.receive(bytes(call[4]), monotonicMs: m, wallMs: w);
      case 'tick':
        d.tick(monotonicMs: m, wallMs: w);
    }
  }
  return d;
}

/// The recorded Shimmer3's card file, as the trace of a docked range change gives it.
Uint8List cardFile() {
  for (final line in File('$traces/dock_range_change_with_the_cards_calibration_file.trace').readAsLinesSync()) {
    final call = line.split('\t');
    if (call[0] == 'call' && call[1] == 'hostcalibrations' && call[4] != '-') return bytes(call[4]);
  }
  throw StateError('no hostcalibrations call gives a file');
}

void main() {
  group('C ABI 49', () {
    test('the header is the ABI this binding was built for', () {
      final header = File('../../include/shimmer_host_core.h').readAsStringSync();
      int defined(String name) => int.parse(RegExp('^#define $name (\\d+)', multiLine: true).firstMatch(header)![1]!);
      expect(defined('SHIMMER_HOST_CORE_ABI_VERSION'), 53);
      expect(bindingAbiVersion, 53);
    });

    test("a host gives a docked configuration the card's calibration file", () {
      final file = cardFile();
      final d = docked('dock_connect_shimmer3');
      final c = d.editConfiguration()!;
      final before = c.bytes;
      expect(c.calibrationDump, isNull, reason: 'no file given');

      const offset = [1.0, -2.0, 3.0];
      const sensitivity = [14.5, 14.5, 14.5];
      const alignment = [0.0, -1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0];
      void set(int range, int time, {List<double> offset = offset, List<double> alignment = alignment}) =>
          c.setCalibrationForRange(
            sensorId: gyro,
            range: range,
            offset: offset,
            sensitivity: sensitivity,
            alignment: alignment,
            calibTimeMs: time,
          );
      expect(() => set(99, 0), throwsA(isA<Refused>().having((e) => e.reason, 'reason', contains('at range 99'))));
      expect(() => set(0, -1), throwsA(isA<Refused>().having((e) => e.reason, 'reason', contains('before 1970'))));
      expect(() => set(-1, 0), throwsA(isA<Refused>()));
      expect(() => set(0, 0, offset: const [1.0, 2.0]), throwsA(isA<InvalidArgument>()));
      expect(() => set(0, 0, alignment: const [1.0]), throwsA(isA<InvalidArgument>()));
      expect(c.bytes, before, reason: 'a refusal changes nothing');
      expect(c.applyCalibrationDump(const []), 0);
      expect(c.calibrationDump, isNull, reason: 'nothing taken');

      final inUse = c.get('gyro_range');
      final other = inUse == 0 ? 1 : 0;
      set(other, 1797000000000);
      expect(c.bytes, before, reason: 'a range not in use: no byte changes');
      final taken = c.applyCalibrationDump(file);
      expect(taken, greaterThanOrEqualTo(8));
      expect(c.bytes, before, reason: 'the file changes no byte');
      final written = c.calibrationDump!;
      expect(written.sublist(2, 4), [3, 0], reason: "a Shimmer3's");
      c.set('gyro_range', other);
      expect(c.bytes.sublist(55, 61), [0, 1, 0xFF, 0xFE, 0, 3], reason: 'the typed offsets, not the file');
      c.dispose();
      d.dispose();
    });

    test("another device's file gives nothing", () {
      final d = docked('dock_connect_shimmer3r');
      final c = d.editConfiguration()!;
      final before = c.bytes;
      expect(c.applyCalibrationDump(cardFile()), 0, reason: "a Shimmer3's file given to a Shimmer3R");
      expect(c.calibrationDump, isNull);
      expect(c.bytes, before);
      c.dispose();
      d.dispose();
    });
  });
}
