// The calls of C ABI 46 through the Dart binding: a Shimmer3's and Shimmer3R's calibrations apart
// from a device (a calibration dump read and built, an inertial sensor's 21-byte record read and
// written, and each sensor's defaults by IMU, sensor ID and range). The same checks as the
// library's own tests of its C ABI.

import 'dart:io';

import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:test/test.dart';

const identity = <double>[1, 0, 0, 0, 1, 0, 0, 0, 1];
const kionix = CalibrationValues(
  offset: [2047, 2047, 2047],
  sensitivity: [83, 83, 83],
  alignment: [0, -1, 0, -1, 0, 0, 0, 0, -1],
);

double? sensitivity(Imu imu, int sensorId, int range) =>
    CalibrationCodecs.defaultCalibration(imu, sensorId, range)?.values.sensitivity[0];

void main() {
  group('a Shimmer3\'s and Shimmer3R\'s calibrations apart from a device (C ABI 46)', () {
    test('the header gives the IMU codes the binding uses', () {
      final header = File('../../include/shimmer_host_core.h').readAsStringSync();
      int defined(String name) => int.parse(RegExp('^#define $name (\\d+)', multiLine: true).firstMatch(header)![1]!);
      expect(defined('SHIMMER_HOST_CORE_ABI_VERSION'), 53);
      expect(Imu.values.map((i) => i.code), [
        defined('SHIMMER_LOGANDSTREAM_IMU_SHIMMER3'),
        defined('SHIMMER_LOGANDSTREAM_IMU_SHIMMER3_NEW_IMU'),
        defined('SHIMMER_LOGANDSTREAM_IMU_SHIMMER3R'),
      ]);
    });

    test('a two-record dump goes round unchanged', () {
      final record = CalibrationCodecs.record(kionix);
      expect(record, [7, 0xFF, 7, 0xFF, 7, 0xFF, 0, 83, 0, 83, 0, 83, 0, 0x9C, 0, 0x9C, 0, 0, 0, 0, 0x9C]);
      const version = CalibrationDumpVersion(
        hardwareVersion: 10,
        firmwareIdentifier: 3,
        firmwareMajor: 1,
        firmwareMinor: 0,
        firmwareInternal: 22,
      );
      final records = [
        CalibrationDumpRecord(sensorId: 0x0100, range: 0, time: List.filled(8, 0), data: record),
        CalibrationDumpRecord(sensorId: 0x0200, range: 2, time: [1, 2, 3, 4, 5, 6, 7, 8], data: record),
      ];
      final dump = CalibrationCodecs.dumpBytes(version, records);
      final parsed = CalibrationCodecs.parseDump(dump);
      expect(parsed.statedLength, dump.length - 2);
      expect(parsed.version, version);
      expect(parsed.records, records);
      expect(CalibrationCodecs.dumpBytes(parsed.version, parsed.records), dump);
      expect(CalibrationCodecs.parseRecord(parsed.records[1].data)!.values, kionix.values);
    });

    test('an all-zero dump holds no records, and a record cut short is dropped', () {
      expect(CalibrationCodecs.parseDump(List.filled(64, 0)).records, isEmpty);
      final one = CalibrationCodecs.dumpBytes(
        const CalibrationDumpVersion(
          hardwareVersion: 3,
          firmwareIdentifier: 2,
          firmwareMajor: 0,
          firmwareMinor: 11,
          firmwareInternal: 5,
        ),
        [CalibrationDumpRecord(sensorId: 1, range: 0, time: List.filled(8, 0), data: CalibrationCodecs.record(kionix))],
      );
      final cut = CalibrationCodecs.parseDump(one.sublist(0, one.length - 5));
      expect(cut.records, isEmpty);
      expect(cut.version.hardwareVersion, 3);
    });

    test('what a dump cannot hold is refused', () {
      const version = CalibrationDumpVersion(
        hardwareVersion: 10,
        firmwareIdentifier: 3,
        firmwareMajor: 1,
        firmwareMinor: 0,
        firmwareInternal: 22,
      );
      for (final bad in [
        CalibrationDumpRecord(sensorId: 37, range: 0, time: List.filled(7, 0), data: List.filled(21, 0)),
        CalibrationDumpRecord(sensorId: 37, range: 0, time: List.filled(8, 0), data: List.filled(256, 0)),
      ]) {
        expect(() => CalibrationCodecs.dumpBytes(version, [bad]), throwsA(isA<InvalidArgument>()));
      }
      const tooBig = CalibrationDumpVersion(
        hardwareVersion: 10,
        firmwareIdentifier: 3,
        firmwareMajor: 1,
        firmwareMinor: 256,
        firmwareInternal: 0,
      );
      expect(() => CalibrationCodecs.dumpBytes(tooBig, []), throwsA(isA<InvalidArgument>()));
    });

    test('a record reads big-endian, with the alignment in hundredths', () {
      const record = [
        0x00,
        0x64,
        0x00,
        0xC8,
        0xFF,
        0xCE,
        0x03,
        0xE8,
        0x03,
        0xE8,
        0x03,
        0xE8,
        100,
        0,
        0,
        0,
        100,
        0,
        0,
        0,
        100,
      ];
      expect(CalibrationCodecs.parseRecord(record)!.values, [100, 200, -50, 1000, 1000, 1000, ...identity]);
      const gyro = [0, 0, 0, 0, 0, 0, 0x33, 0x2C, 0x33, 0x2C, 0x33, 0x2C, 100, 0, 0, 0, 100, 0, 0, 0, 100];
      expect(CalibrationCodecs.parseRecord(gyro, sensitivityScale: 100)!.sensitivity, [131, 131, 131]);
      expect(CalibrationCodecs.parseRecord(List.filled(21, 0xFF)), isNull);
      expect(CalibrationCodecs.parseRecord(List.filled(21, 0)), isNull);
      expect(CalibrationCodecs.parseRecord(List.filled(20, 0x11)), isNull);
      expect(CalibrationCodecs.parseRecord(record, sensitivityScale: 0), isNull);
    });

    test('a record written truncates offsets and keeps a gyro\'s hundredths', () {
      const v = CalibrationValues(
        offset: [2047, -5, 100],
        sensitivity: [83, 84, 85],
        alignment: [0, -1, 0, -1, 0, 0, 0, 0, -1],
      );
      expect(CalibrationCodecs.parseRecord(CalibrationCodecs.record(v))!.values, v.values);
      final truncated = CalibrationCodecs.record(
        const CalibrationValues(offset: [2.9, -2.9, 100.4], sensitivity: [1, 1, 1], alignment: identity),
      );
      expect(CalibrationCodecs.parseRecord(truncated)!.offset, [2, -2, 100]);
      final scaled = CalibrationCodecs.record(
        const CalibrationValues(offset: [0, 0, 0], sensitivity: [131, 65.5, 32.8], alignment: identity),
        sensitivityScale: 100,
      );
      expect(CalibrationCodecs.parseRecord(scaled, sensitivityScale: 100)!.sensitivity, [131, 65.5, 32.8]);
      expect(() => CalibrationCodecs.record(kionix, sensitivityScale: 0), throwsA(isA<InvalidArgument>()));
    });

    test('each sensor\'s defaults by IMU, sensor and range', () {
      expect([for (var r = 0; r < 4; r++) sensitivity(Imu.shimmer3, 31, r)], [1631, 815, 408, 135]);
      expect([for (final r in [0, 2, 3, 1]) sensitivity(Imu.shimmer3NewImu, 31, r)], [1671, 836, 418, 209]);
      expect(sensitivity(Imu.shimmer3R, 37, 0), 1672);
      expect(sensitivity(Imu.shimmer3R, 38, 5), 7);
      final gyro = CalibrationCodecs.defaults(Imu.shimmer3R, 38)!;
      expect((gyro.unit, gyro.sensitivityScale, gyro.defaultRange), ('deg/s', 100, 0));
      expect(gyro.ranges, [0, 1, 2, 3, 4, 5]);
      expect([for (var r = 0; r < 4; r++) sensitivity(Imu.shimmer3R, 41, r)], [6842, 3421, 2281, 1711]);
      expect(CalibrationCodecs.defaultCalibration(Imu.shimmer3R, 40, 0)!.values.offset, [10, 10, 10]);
      expect(CalibrationCodecs.defaultCalibration(Imu.shimmer3R, 39, 0)!.unit, 'm/(s^2)');
    });

    test('a Shimmer3\'s LSM303DLHC mag falls back to range 1, and a sensor the IMU lacks has no defaults', () {
      final mag = CalibrationCodecs.defaultCalibration(Imu.shimmer3, 32, 0)!;
      expect(mag.range, 1);
      expect(mag.values.sensitivity, [1100, 1100, 980]);
      expect(mag.unit, 'local_flux');
      expect(CalibrationCodecs.defaults(Imu.shimmer3, 32)!.defaultRange, 1);
      expect(CalibrationCodecs.defaultCalibration(Imu.shimmer3, 40, 0), isNull);
      expect(CalibrationCodecs.defaults(Imu.shimmer3, 41), isNull);
    });
  });
}
