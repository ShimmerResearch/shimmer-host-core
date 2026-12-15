/**
 * What the configuration editor and the calibration view show beside the library's own settings:
 * the sensors' names, the same in every app (bindings/CAPTURE.md), the range in use, and where a
 * calibration was read.
 */

import { CalibrationSource } from '@shimmerresearch/host-core/logandstream';

export const SENSOR_NAMES: Readonly<Record<string, string>> = {
  accel_ln: 'Low-noise accelerometer',
  gyro: 'Gyroscope',
  mag: 'Magnetometer',
  accel_wr: 'Wide-range accelerometer',
  alt_accel: 'High-g accelerometer',
  alt_mag: 'Second magnetometer',
  pressure: 'Pressure and temperature',
  battery: 'Battery voltage',
  ext_exp_adc_a7: 'External ADC A7',
  ext_exp_adc_a6: 'External ADC A6',
  ext_exp_adc_a15: 'External ADC A15',
  int_exp_adc_a1: 'Internal ADC A1',
  int_exp_adc_a12: 'Internal ADC A12',
  int_exp_adc_a13: 'Internal ADC A13',
  int_exp_adc_a14: 'Internal ADC A14',
  gsr: 'GSR',
  ppg: 'PPG',
  ecg: 'ECG',
  emg: 'EMG',
  exg_test: 'ExG test signal',
  exg_respiration: 'Respiration',
  exg_three_unipolar: 'ExG three unipolar inputs',
  exg_custom: 'ExG custom',
  bridge_amp: 'Bridge amplifier',
  resistance_amp: 'Resistance amplifier',
  skin_temperature_probe: 'Skin temperature probe',
};

/** A sensor's name; its key where the spec gives none. */
export const sensorName = (key: string): string => SENSOR_NAMES[key] ?? key;

/** The configuration's range setting for each calibrated sensor, to mark the range in use. */
export const RANGE_SETTINGS: Readonly<Record<string, string>> = {
  accel_ln: 'accel_ln_range',
  gyro: 'gyro_range',
  accel_wr: 'wr_accel_range',
  mag: 'mag_range',
  alt_accel: 'alt_accel_range',
  alt_mag: 'alt_mag_range',
};

/** Where a calibration was read, in words. */
export function calibrationSource(source: number): string {
  switch (source) {
    case CalibrationSource.SD_HEADER:
      return "an SD file's header";
    case CalibrationSource.CONFIGURATION:
      return 'the configuration';
    case CalibrationSource.DUMP:
      return 'the calibration dump';
    default:
      return 'the sensor';
  }
}
