/**
 * A Shimmer3's and Shimmer3R's calibrations apart from a device (C ABI 46), by the
 * shimmer-host-core library through its C ABI: a calibration dump read from bytes and built record
 * by record, an inertial sensor's 21-byte calibration record read and written, and each sensor's
 * defaults by IMU, sensor ID and range. For a host that shows, edits and saves calibrations with
 * no device connected, from a file or to one.
 */

import { check, type Core, type Handle } from "../core.ts";
import type { HostCore } from "../library.ts";
import { calibrationValuesFrom, type CalibrationValues } from "./types.ts";

/** The IMUs whose sensors have defaults (SHIMMER_LOGANDSTREAM_IMU_*). */
export const Imu = {
  /** KXRB5-2042, MPU9150 and LSM303DLHC. */
  SHIMMER3: 1,
  /** KXTC9-2050, MPU9250 and LSM303AHTR. */
  SHIMMER3_NEW_IMU: 2,
  /** LSM6DSV, LIS2DW12, LIS2MDL, ADXL371 and LIS3MDL. */
  SHIMMER3R: 3,
} as const;

export type Imu = (typeof Imu)[keyof typeof Imu];

/** The version of the device that wrote a calibration dump. */
export interface CalibrationDumpVersion {
  readonly hardwareVersion: number;
  readonly firmwareIdentifier: number;
  readonly firmwareMajor: number;
  readonly firmwareMinor: number;
  readonly firmwareInternal: number;
}

/** A record of a calibration dump, as it stands in the bytes. */
export interface CalibrationDumpRecord {
  /** The calibration dump's sensor ID, as `writeCalibration` takes it. */
  readonly sensorId: number;
  readonly range: number;
  /** When it was calibrated: 8 bytes of 32768 Hz ticks, LSB first; all zero if undated (the
   * firmware's mark for its defaults). */
  readonly time: Uint8Array;
  /** Its calibration bytes: 21 for an inertial sensor's record. */
  readonly bytes: Uint8Array;
}

/** A calibration dump held as bytes: its stated length, version, and every record. */
export interface CalibrationDump {
  /** How many bytes follow the first two, as the dump states it. */
  readonly statedLength: number;
  readonly version: CalibrationDumpVersion;
  readonly records: readonly CalibrationDumpRecord[];
}

/** A sensor's defaults for an IMU: its units, its sensitivity scale, and the ranges it has them for. */
export interface CalibrationDefaults {
  /** The calibrated units, the Java driver's: "m/(s^2)", "deg/s" or "local_flux". */
  readonly unit: string;
  /** What its records' sensitivities are divided by: 100 for a gyro, 1 otherwise. */
  readonly sensitivityScale: number;
  /** The ranges it has defaults for, lowest first. */
  readonly ranges: readonly number[];
  /** The range whose defaults apply to a range it has none for. */
  readonly defaultRange: number;
}

/** A sensor's default calibration at a range. */
export interface DefaultCalibration {
  /** The range the values are for: the range asked, or the sensor's default range. */
  readonly range: number;
  readonly values: CalibrationValues;
  readonly unit: string;
  readonly sensitivityScale: number;
}

function withCodec<T>(core: Core, f: (c: Handle) => T): T {
  const c = core.logandstreamCalibrationCodecNew();
  try {
    return f(c);
  } finally {
    core.logandstreamCalibrationCodecFree(c);
  }
}

/** A calibration dump read from bytes, as `LogAndStreamProtocol.calibrationDump` gives them or a
 * file holds them. Lenient, as the Java driver is: any bytes are read, holding what records they
 * can; an all-zero dump holds none, and a record cut short ends them. */
export function parseCalibrationDump(lib: HostCore, bytes: Uint8Array): CalibrationDump {
  const core = lib.core;
  return withCodec(core, (c) => {
    check(core.logandstreamCalibrationCodecParseDump(c, bytes), "calibration codec");
    const h = core.logandstreamCalibrationCodecDumpHeader(c);
    const records: CalibrationDumpRecord[] = [];
    const count = core.logandstreamCalibrationCodecRecordCount(c);
    for (let i = 0; i < count; i++) {
      records.push({
        sensorId: core.logandstreamCalibrationCodecRecordSensorId(c, i),
        range: core.logandstreamCalibrationCodecRecordRange(c, i),
        time: core.logandstreamCalibrationCodecRecordTime(c, i) ?? new Uint8Array(8),
        bytes: core.logandstreamCalibrationCodecRecordBytes(c, i) ?? new Uint8Array(0),
      });
    }
    return {
      statedLength: h[0]!,
      version: {
        hardwareVersion: h[1]!,
        firmwareIdentifier: h[2]!,
        firmwareMajor: h[3]!,
        firmwareMinor: h[4]!,
        firmwareInternal: h[5]!,
      },
      records,
    };
  });
}

/** A calibration dump's bytes, from a device's version and its records in order, as
 * `LogAndStreamProtocol.writeCalibrationDump` takes them. Throws a RangeError for a version number
 * past its field, a time that is not 8 bytes, or more than 255 calibration bytes in a record. */
export function calibrationDumpBytes(
  lib: HostCore,
  version: CalibrationDumpVersion,
  records: readonly CalibrationDumpRecord[],
): Uint8Array {
  const core = lib.core;
  return withCodec(core, (c) => {
    const v = version;
    const started = core.logandstreamCalibrationCodecStartDump(
      c,
      v.hardwareVersion,
      v.firmwareIdentifier,
      v.firmwareMajor,
      v.firmwareMinor,
      v.firmwareInternal,
    );
    if (started < 0) throw new RangeError("a calibration dump's version number is past its field");
    for (const r of records) {
      const added = core.logandstreamCalibrationCodecAddRecord(c, r.sensorId, r.range, r.time, r.bytes);
      if (added < 0) {
        throw new RangeError(
          `a calibration dump's record (sensor ${r.sensorId}, range ${r.range}) needs an 8-byte time and at most 255 calibration bytes`,
        );
      }
    }
    return core.logandstreamCalibrationCodecDump(c) ?? new Uint8Array(0);
  });
}

/** An inertial sensor's 21-byte calibration record read (the Java driver's
 * parseCalParamByteArray), its sensitivities divided by `sensitivityScale`
 * (`calibrationDefaults(...).sensitivityScale`: 100 for a gyro); null for a record that holds none
 * (shorter than 21 bytes, or all 0xFF or all zero), and for a scale that is not a positive
 * number. */
export function parseCalibrationRecord(
  lib: HostCore,
  bytes: Uint8Array,
  sensitivityScale = 1,
): CalibrationValues | null {
  const core = lib.core;
  return withCodec(core, (c) => {
    const v = core.logandstreamCalibrationCodecParseRecord(c, bytes, sensitivityScale);
    return v.length === 15 ? calibrationValuesFrom(v) : null;
  });
}

/** An inertial sensor's 21-byte calibration record (the Java driver's generateCalParamByteArray),
 * its sensitivities times `sensitivityScale`: offsets truncated toward zero, sensitivities and the
 * alignment (in hundredths) rounded half up, a value past its bytes keeping its low bytes. Throws a
 * RangeError for a scale that is not a positive number. */
export function calibrationRecord(lib: HostCore, values: CalibrationValues, sensitivityScale = 1): Uint8Array {
  const core = lib.core;
  return withCodec(core, (c) => {
    const record = core.logandstreamCalibrationCodecRecord(
      c,
      values.offset,
      values.sensitivity,
      values.alignment,
      sensitivityScale,
    );
    if (!record) throw new RangeError(`a sensitivity scale is a positive number, not ${sensitivityScale}`);
    return record;
  });
}

/** A range no sensor has defaults for, so that the library answers with the sensor's default range. */
const NO_SUCH_RANGE = 256;

/** A sensor's defaults for an IMU: its units, sensitivity scale, and the ranges it has defaults
 * for; null for a sensor the IMU does not have. */
export function calibrationDefaults(lib: HostCore, imu: Imu, sensorId: number): CalibrationDefaults | null {
  const core = lib.core;
  const mask = core.logandstreamDefaultCalibrationRanges(imu, sensorId);
  const unit = core.logandstreamCalibrationUnit(sensorId);
  if (mask === 0 || unit === null) return null;
  const ranges: number[] = [];
  for (let r = 0; r < 32; r++) if ((mask >>> r) & 1) ranges.push(r);
  return {
    unit,
    sensitivityScale: core.logandstreamCalibrationSensitivityScale(sensorId),
    ranges,
    defaultRange: core.logandstreamDefaultCalibrationRange(imu, sensorId, NO_SUCH_RANGE),
  };
}

/** A sensor's default calibration at a range for an IMU: that range's, or where it has none the
 * sensor's default range's (a Shimmer3's LSM303DLHC mag has no range 0, and gives range 1's);
 * null for a sensor the IMU does not have. */
export function defaultCalibration(
  lib: HostCore,
  imu: Imu,
  sensorId: number,
  range: number,
): DefaultCalibration | null {
  const core = lib.core;
  const used = core.logandstreamDefaultCalibrationRange(imu, sensorId, range);
  const unit = core.logandstreamCalibrationUnit(sensorId);
  if (used < 0 || unit === null) return null;
  const values = withCodec(core, (c) => core.logandstreamCalibrationCodecDefault(c, imu, sensorId, range));
  if (values.length !== 15) return null;
  return {
    range: used,
    values: calibrationValuesFrom(values),
    unit,
    sensitivityScale: core.logandstreamCalibrationSensitivityScale(sensorId),
  };
}
