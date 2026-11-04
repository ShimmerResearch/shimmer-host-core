// What the configuration editor and the calibration view show beside the library's own settings:
// the sensors' names, the same in every app (bindings/CAPTURE.md), and the Java driver's labels
// made plain.

import 'package:shimmer_logandstream/shimmer_logandstream.dart';

/// The sensors' names, as bindings/CAPTURE.md gives them.
const sensorNames = {
  'accel_ln': 'Low-noise accelerometer',
  'gyro': 'Gyroscope',
  'mag': 'Magnetometer',
  'accel_wr': 'Wide-range accelerometer',
  'alt_accel': 'High-g accelerometer',
  'alt_mag': 'Second magnetometer',
  'pressure': 'Pressure and temperature',
  'battery': 'Battery voltage',
  'ext_exp_adc_a7': 'External ADC A7',
  'ext_exp_adc_a6': 'External ADC A6',
  'ext_exp_adc_a15': 'External ADC A15',
  'int_exp_adc_a1': 'Internal ADC A1',
  'int_exp_adc_a12': 'Internal ADC A12',
  'int_exp_adc_a13': 'Internal ADC A13',
  'int_exp_adc_a14': 'Internal ADC A14',
  'gsr': 'GSR',
  'ppg': 'PPG',
  'ecg': 'ECG',
  'emg': 'EMG',
  'exg_test': 'ExG test signal',
  'exg_respiration': 'Respiration',
  'exg_three_unipolar': 'ExG three unipolar inputs',
  'exg_custom': 'ExG custom',
  'bridge_amp': 'Bridge amplifier',
  'resistance_amp': 'Resistance amplifier',
  'skin_temperature_probe': 'Skin temperature probe',
};

/// A sensor's name; its key where the spec gives none.
String sensorName(String key) => sensorNames[key] ?? key;

/// A label of the Java driver's, some of which are HTML (`<html>SD Log Recording<br>Only</html>`).
String plainLabel(String label) =>
    label.replaceAll(RegExp(r'<br\s*/?>', caseSensitive: false), ' ').replaceAll(RegExp('<[^>]+>'), '').trim();

/// The configuration's range setting for each calibrated sensor, to mark the range in use.
const rangeSettings = {
  'accel_ln': 'accel_ln_range',
  'gyro': 'gyro_range',
  'accel_wr': 'wr_accel_range',
  'mag': 'mag_range',
  'alt_accel': 'alt_accel_range',
  'alt_mag': 'alt_mag_range',
};

/// Where a calibration was read, in words.
String calibrationSource(CalibrationSource source) => switch (source) {
  CalibrationSource.none => 'nowhere',
  CalibrationSource.sdHeader => "an SD file's header",
  CalibrationSource.configuration => 'the configuration',
  CalibrationSource.dump => 'the calibration dump',
};

/// How many bytes [edited] changes of [device]'s.
int changedBytes(List<int> edited, List<int> device) {
  var n = (edited.length - device.length).abs();
  for (var i = 0; i < edited.length && i < device.length; i++) {
    if (edited[i] != device[i]) n++;
  }
  return n;
}

/// Bytes as the app shows them: 512 B, 2.9 KB, 1.4 MB, 14.84 GB.
String byteCount(int n) {
  if (n < 1024) return '$n B';
  if (n < 1024 * 1024) return '${(n / 1024).toStringAsFixed(1)} KB';
  if (n < 1024 * 1024 * 1024) return '${(n / 1024 / 1024).toStringAsFixed(1)} MB';
  return '${(n / 1024 / 1024 / 1024).toStringAsFixed(2)} GB';
}
