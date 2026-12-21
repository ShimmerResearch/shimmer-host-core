// A Shimmer3's and Shimmer3R's calibrations apart from a device (C ABI 46): a calibration dump read
// from bytes and built record by record, an inertial sensor's 21-byte calibration record read and
// written, and each sensor's defaults by IMU, sensor ID and range. For a host that shows, edits and
// saves calibrations with no device connected, from a file or to one.

import 'dart:ffi';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import '../core.dart' as core;
import '../core.dart' show bytesIn, bytesOf, doublesOf, string;
import '../errors.dart';
import '../native.dart';
import 'types.dart';

bool _same(List<int> a, List<int> b) {
  if (a.length != b.length) return false;
  for (var i = 0; i < a.length; i++) {
    if (a[i] != b[i]) return false;
  }
  return true;
}

/// The IMUs whose sensors have defaults (SHIMMER_LOGANDSTREAM_IMU_*).
enum Imu {
  /// KXRB5-2042, MPU9150 and LSM303DLHC.
  shimmer3(SHIMMER_LOGANDSTREAM_IMU_SHIMMER3),

  /// KXTC9-2050, MPU9250 and LSM303AHTR.
  shimmer3NewImu(SHIMMER_LOGANDSTREAM_IMU_SHIMMER3_NEW_IMU),

  /// LSM6DSV, LIS2DW12, LIS2MDL, ADXL371 and LIS3MDL.
  shimmer3R(SHIMMER_LOGANDSTREAM_IMU_SHIMMER3R);

  const Imu(this.code);

  /// SHIMMER_LOGANDSTREAM_IMU_*.
  final int code;
}

/// The version of the device that wrote a calibration dump.
final class CalibrationDumpVersion {
  const CalibrationDumpVersion({
    required this.hardwareVersion,
    required this.firmwareIdentifier,
    required this.firmwareMajor,
    required this.firmwareMinor,
    required this.firmwareInternal,
  });

  final int hardwareVersion;
  final int firmwareIdentifier;
  final int firmwareMajor;
  final int firmwareMinor;
  final int firmwareInternal;

  List<int> get _numbers => [hardwareVersion, firmwareIdentifier, firmwareMajor, firmwareMinor, firmwareInternal];

  @override
  bool operator ==(Object other) =>
      other is CalibrationDumpVersion && _same(other._numbers, _numbers);

  @override
  int get hashCode => Object.hashAll(_numbers);
}

/// A record of a calibration dump, as it stands in the bytes.
final class CalibrationDumpRecord {
  const CalibrationDumpRecord({required this.sensorId, required this.range, required this.time, required this.data});

  /// The calibration dump's sensor ID, as `LogAndStreamProtocol.writeCalibration` takes it.
  final int sensorId;
  final int range;

  /// When it was calibrated: 8 bytes of 32768 Hz ticks, LSB first; all zero if undated (the
  /// firmware's mark for its defaults).
  final List<int> time;

  /// Its calibration bytes: 21 for an inertial sensor's record.
  final List<int> data;

  @override
  bool operator ==(Object other) =>
      other is CalibrationDumpRecord &&
      other.sensorId == sensorId &&
      other.range == range &&
      _same(other.time, time) &&
      _same(other.data, data);

  @override
  int get hashCode => Object.hash(sensorId, range, Object.hashAll(data));
}

/// A calibration dump held as bytes: its stated length, version, and every record.
final class CalibrationDump {
  const CalibrationDump({required this.statedLength, required this.version, required this.records});

  /// How many bytes follow the first two, as the dump states it.
  final int statedLength;
  final CalibrationDumpVersion version;
  final List<CalibrationDumpRecord> records;
}

/// A sensor's defaults for an IMU: its units, sensitivity scale, and the ranges it has them for.
final class CalibrationDefaults {
  const CalibrationDefaults({
    required this.unit,
    required this.sensitivityScale,
    required this.ranges,
    required this.defaultRange,
  });

  /// The calibrated units, the Java driver's: "m/(s^2)", "deg/s" or "local_flux".
  final String unit;

  /// What its records' sensitivities are divided by: 100 for a gyro, 1 otherwise.
  final int sensitivityScale;

  /// The ranges it has defaults for, lowest first.
  final List<int> ranges;

  /// The range whose defaults apply to a range it has none for.
  final int defaultRange;
}

/// A sensor's default calibration at a range.
final class DefaultCalibration {
  const DefaultCalibration({
    required this.range,
    required this.values,
    required this.unit,
    required this.sensitivityScale,
  });

  /// The range the values are for: the range asked, or the sensor's default range.
  final int range;
  final CalibrationValues values;
  final String unit;
  final int sensitivityScale;
}

/// Reading and writing calibrations with no device (C ABI 46).
abstract final class CalibrationCodecs {
  /// A range no sensor has defaults for, so that the library answers with the sensor's default range.
  static const int _noSuchRange = 256;

  static const int _maxUint32 = 0xFFFFFFFF;

  static T _withCodec<T>(T Function(Pointer<ShimmerLogAndStreamCalibrationCodec> c, Arena a) body) {
    core.checkAbi();
    final c = shimmer_host_core_logandstream_calibration_codec_new();
    if (c == nullptr) throw const ShimmerLibraryException.internalFailure();
    try {
      return using((a) => body(c, a));
    } finally {
      shimmer_host_core_logandstream_calibration_codec_free(c);
    }
  }

  static CalibrationValues _values(List<double> v) =>
      CalibrationValues(offset: v.sublist(0, 3), sensitivity: v.sublist(3, 6), alignment: v.sublist(6, 15));

  static Pointer<Double> _doublesIn(Arena a, List<double> v) {
    final p = a<Double>(v.length);
    p.asTypedList(v.length).setAll(0, v);
    return p;
  }

  /// A calibration dump read from bytes, as `LogAndStreamProtocol.calibrationDump` gives them or a
  /// file holds them. Lenient, as the Java driver is: any bytes are read, holding what records they
  /// can; an all-zero dump holds none, and a record cut short ends them.
  static CalibrationDump parseDump(List<int> dump) => _withCodec((c, a) {
    core.check(shimmer_host_core_logandstream_calibration_codec_parse_dump(c, bytesIn(a, dump), dump.length));
    final n = a<Uint32>();
    final h = doublesOf(shimmer_host_core_logandstream_calibration_codec_dump_header(c, n), n.value);
    final records = List.generate(shimmer_host_core_logandstream_calibration_codec_record_count(c), (i) {
      final time = bytesOf(shimmer_host_core_logandstream_calibration_codec_record_time(c, i, n), n.value);
      final data = bytesOf(shimmer_host_core_logandstream_calibration_codec_record_bytes(c, i, n), n.value);
      return CalibrationDumpRecord(
        sensorId: shimmer_host_core_logandstream_calibration_codec_record_sensor_id(c, i),
        range: shimmer_host_core_logandstream_calibration_codec_record_range(c, i),
        time: time,
        data: data,
      );
    });
    return CalibrationDump(
      statedLength: h[0].toInt(),
      version: CalibrationDumpVersion(
        hardwareVersion: h[1].toInt(),
        firmwareIdentifier: h[2].toInt(),
        firmwareMajor: h[3].toInt(),
        firmwareMinor: h[4].toInt(),
        firmwareInternal: h[5].toInt(),
      ),
      records: records,
    );
  });

  /// A calibration dump's bytes, from a device's version and its records in order, as
  /// `LogAndStreamProtocol.writeCalibrationDump` takes them. Throws [InvalidArgument] for a version
  /// number past its field, a time that is not 8 bytes, or more than 255 calibration bytes in a
  /// record.
  static Uint8List dumpBytes(CalibrationDumpVersion version, List<CalibrationDumpRecord> records) =>
      _withCodec((c, a) {
        final v = version;
        if (v._numbers.any((n) => n < 0 || n > _maxUint32) ||
            shimmer_host_core_logandstream_calibration_codec_start_dump(
                  c,
                  v.hardwareVersion,
                  v.firmwareIdentifier,
                  v.firmwareMajor,
                  v.firmwareMinor,
                  v.firmwareInternal,
                ) !=
                SHIMMER_OK) {
          throw const InvalidArgument("a calibration dump's version number is past its field");
        }
        for (final r in records) {
          final fits = r.sensorId >= 0 && r.sensorId <= _maxUint32 && r.range >= 0 && r.range <= _maxUint32;
          if (!fits ||
              shimmer_host_core_logandstream_calibration_codec_add_record(
                    c,
                    r.sensorId,
                    r.range,
                    bytesIn(a, r.time),
                    r.time.length,
                    bytesIn(a, r.data),
                    r.data.length,
                  ) !=
                  SHIMMER_OK) {
            throw InvalidArgument(
              "a calibration dump's record (sensor ${r.sensorId}, range ${r.range}) needs an 8-byte time and at "
              'most 255 calibration bytes',
            );
          }
        }
        final n = a<Uint32>();
        return bytesOf(shimmer_host_core_logandstream_calibration_codec_dump(c, n), n.value);
      });

  /// An inertial sensor's 21-byte calibration record read (the Java driver's
  /// parseCalParamByteArray), its sensitivities divided by [sensitivityScale]
  /// ([CalibrationDefaults.sensitivityScale]: 100 for a gyro); null for a record that holds none
  /// (shorter than 21 bytes, or all 0xFF or all zero), and for a scale that is not a positive number.
  static CalibrationValues? parseRecord(List<int> record, {double sensitivityScale = 1}) => _withCodec((c, a) {
    final n = a<Uint32>();
    final p = shimmer_host_core_logandstream_calibration_codec_parse_record(
      c,
      bytesIn(a, record),
      record.length,
      sensitivityScale,
      n,
    );
    return p == nullptr || n.value != 15 ? null : _values(doublesOf(p, n.value));
  });

  /// An inertial sensor's 21-byte calibration record (the Java driver's
  /// generateCalParamByteArray), its sensitivities times [sensitivityScale]: offsets truncated
  /// toward zero, sensitivities and the alignment (in hundredths) rounded half up, a value past its
  /// bytes keeping its low bytes. Throws [InvalidArgument] for parts of the wrong length, or a scale
  /// that is not a positive number.
  static Uint8List record(CalibrationValues values, {double sensitivityScale = 1}) {
    if (values.offset.length != 3 || values.sensitivity.length != 3 || values.alignment.length != 9) {
      throw const InvalidArgument('a calibration is an offset (3), a sensitivity (3) and an alignment (9)');
    }
    return _withCodec((c, a) {
      final n = a<Uint32>();
      final p = shimmer_host_core_logandstream_calibration_codec_record(
        c,
        _doublesIn(a, values.offset),
        _doublesIn(a, values.sensitivity),
        _doublesIn(a, values.alignment),
        sensitivityScale,
        n,
      );
      if (p == nullptr) throw InvalidArgument('a sensitivity scale is a positive number, not $sensitivityScale');
      return bytesOf(p, n.value);
    });
  }

  /// A sensor's defaults for an IMU: its units, sensitivity scale, and the ranges it has defaults
  /// for; null for a sensor the IMU does not have.
  static CalibrationDefaults? defaults(Imu imu, int sensorId) {
    core.checkAbi();
    if (sensorId < 0 || sensorId > _maxUint32) return null;
    final mask = shimmer_host_core_logandstream_default_calibration_ranges(imu.code, sensorId);
    final unit = string(shimmer_host_core_logandstream_calibration_unit(sensorId));
    if (mask == 0 || unit == null) return null;
    return CalibrationDefaults(
      unit: unit,
      sensitivityScale: shimmer_host_core_logandstream_calibration_sensitivity_scale(sensorId),
      ranges: [for (var r = 0; r < 32; r++) if (mask >> r & 1 != 0) r],
      defaultRange: shimmer_host_core_logandstream_default_calibration_range(imu.code, sensorId, _noSuchRange),
    );
  }

  /// A sensor's default calibration at a range for an IMU: that range's, or where it has none the
  /// sensor's default range's (a Shimmer3's LSM303DLHC mag has no range 0, and gives range 1's);
  /// null for a sensor the IMU does not have.
  static DefaultCalibration? defaultCalibration(Imu imu, int sensorId, int range) {
    core.checkAbi();
    if (sensorId < 0 || sensorId > _maxUint32 || range < 0 || range > _maxUint32) return null;
    final used = shimmer_host_core_logandstream_default_calibration_range(imu.code, sensorId, range);
    final unit = string(shimmer_host_core_logandstream_calibration_unit(sensorId));
    if (used < 0 || unit == null) return null;
    final values = _withCodec((c, a) {
      final n = a<Uint32>();
      final p = shimmer_host_core_logandstream_calibration_codec_default(c, imu.code, sensorId, range, n);
      return doublesOf(p, n.value);
    });
    if (values.length != 15) return null;
    return DefaultCalibration(
      range: used,
      values: _values(values),
      unit: unit,
      sensitivityScale: shimmer_host_core_logandstream_calibration_sensitivity_scale(sensorId),
    );
  }
}
