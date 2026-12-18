// A Shimmer3's and Shimmer3R's calibrations apart from a device (C ABI 46): a calibration dump read
// from bytes and built record by record, an inertial sensor's 21-byte calibration record read and
// written, and each sensor's defaults by IMU, sensor ID and range. For a host that shows, edits and
// saves calibrations with no device connected, from a file or to one.

import CShimmerHostCore
import Foundation
import ShimmerHostCore

/// The IMUs whose sensors have defaults (SHIMMER_LOGANDSTREAM_IMU_*).
public enum Imu: Int32, Sendable, CaseIterable {
    /// KXRB5-2042, MPU9150 and LSM303DLHC.
    case shimmer3 = 1
    /// KXTC9-2050, MPU9250 and LSM303AHTR.
    case shimmer3NewImu = 2
    /// LSM6DSV, LIS2DW12, LIS2MDL, ADXL371 and LIS3MDL.
    case shimmer3R = 3
}

/// The version of the device that wrote a calibration dump.
public struct CalibrationDumpVersion: Equatable, Sendable {
    public var hardwareVersion: Int
    public var firmwareIdentifier: Int
    public var firmwareMajor: Int
    public var firmwareMinor: Int
    public var firmwareInternal: Int

    public init(hardwareVersion: Int, firmwareIdentifier: Int, firmwareMajor: Int, firmwareMinor: Int, firmwareInternal: Int) {
        self.hardwareVersion = hardwareVersion
        self.firmwareIdentifier = firmwareIdentifier
        self.firmwareMajor = firmwareMajor
        self.firmwareMinor = firmwareMinor
        self.firmwareInternal = firmwareInternal
    }
}

/// A record of a calibration dump, as it stands in the bytes.
public struct CalibrationDumpRecord: Equatable, Sendable {
    /// The calibration dump's sensor ID, as `LogAndStreamProtocol.writeCalibration` takes it.
    public var sensorId: Int
    public var range: Int
    /// When it was calibrated: 8 bytes of 32768 Hz ticks, LSB first; all zero if undated (the
    /// firmware's mark for its defaults).
    public var time: Data
    /// Its calibration bytes: 21 for an inertial sensor's record.
    public var data: Data

    public init(sensorId: Int, range: Int, time: Data, data: Data) {
        self.sensorId = sensorId
        self.range = range
        self.time = time
        self.data = data
    }
}

/// A calibration dump held as bytes: its stated length, version, and every record.
public struct CalibrationDump: Equatable, Sendable {
    /// How many bytes follow the first two, as the dump states it.
    public var statedLength: Int
    public var version: CalibrationDumpVersion
    public var records: [CalibrationDumpRecord]
}

/// A sensor's defaults for an IMU: its units, sensitivity scale, and the ranges it has them for.
public struct CalibrationDefaults: Equatable, Sendable {
    /// The calibrated units, the Java driver's: "m/(s^2)", "deg/s" or "local_flux".
    public var unit: String
    /// What its records' sensitivities are divided by: 100 for a gyro, 1 otherwise.
    public var sensitivityScale: Int
    /// The ranges it has defaults for, lowest first.
    public var ranges: [Int]
    /// The range whose defaults apply to a range it has none for.
    public var defaultRange: Int
}

/// A sensor's default calibration at a range.
public struct DefaultCalibration: Equatable, Sendable {
    /// The range the values are for: the range asked, or the sensor's default range.
    public var range: Int
    public var values: CalibrationValues
    public var unit: String
    public var sensitivityScale: Int
}

/// Reading and writing calibrations with no device (C ABI 46).
public enum CalibrationCodecs {
    /// A range no sensor has defaults for, so that the library answers with the sensor's default range.
    private static let noSuchRange: UInt32 = 256

    private static func withCodec<R>(_ body: (OpaquePointer) throws -> R) rethrows -> R {
        guard let c = shimmer_host_core_logandstream_calibration_codec_new() else {
            preconditionFailure("the shimmer-host-core library could not make a calibration codec")
        }
        defer { shimmer_host_core_logandstream_calibration_codec_free(c) }
        return try body(c)
    }

    /// A calibration dump read from bytes, as `LogAndStreamProtocol.calibrationDump` gives them or a
    /// file holds them. Lenient, as the Java driver is: any bytes are read, holding what records
    /// they can; an all-zero dump holds none, and a record cut short ends them.
    public static func parseDump(_ dump: Data) throws -> CalibrationDump {
        try withCodec { c -> CalibrationDump in
            try check(withBytes(dump) { shimmer_host_core_logandstream_calibration_codec_parse_dump(c, $0, $1) })
            var count: UInt32 = 0
            let h = doubles(shimmer_host_core_logandstream_calibration_codec_dump_header(c, &count), count).map { Int($0) }
            let records = (0..<shimmer_host_core_logandstream_calibration_codec_record_count(c)).map { i -> CalibrationDumpRecord in
                var n: UInt32 = 0
                let time = data(shimmer_host_core_logandstream_calibration_codec_record_time(c, i, &n), n)
                let bytes = data(shimmer_host_core_logandstream_calibration_codec_record_bytes(c, i, &n), n)
                return CalibrationDumpRecord(
                    sensorId: Int(shimmer_host_core_logandstream_calibration_codec_record_sensor_id(c, i)),
                    range: Int(shimmer_host_core_logandstream_calibration_codec_record_range(c, i)), time: time, data: bytes)
            }
            return CalibrationDump(
                statedLength: h[0],
                version: CalibrationDumpVersion(
                    hardwareVersion: h[1], firmwareIdentifier: h[2], firmwareMajor: h[3], firmwareMinor: h[4],
                    firmwareInternal: h[5]),
                records: records)
        }
    }

    /// A calibration dump's bytes, from a device's version and its records in order, as
    /// `LogAndStreamProtocol.writeCalibrationDump` takes them. Throws
    /// `ShimmerLibraryError.invalidArgument` for a version number past its field, a time that is not
    /// 8 bytes, or more than 255 calibration bytes in a record.
    public static func dumpBytes(version v: CalibrationDumpVersion, records: [CalibrationDumpRecord]) throws -> Data {
        try withCodec { c -> Data in
            let numbers = [v.hardwareVersion, v.firmwareIdentifier, v.firmwareMajor, v.firmwareMinor, v.firmwareInternal]
            guard numbers.allSatisfy({ UInt32(exactly: $0) != nil }),
                shimmer_host_core_logandstream_calibration_codec_start_dump(
                    c, UInt32(v.hardwareVersion), UInt32(v.firmwareIdentifier), UInt32(v.firmwareMajor),
                    UInt32(v.firmwareMinor), UInt32(v.firmwareInternal)) == SHIMMER_OK
            else {
                throw ShimmerLibraryError.invalidArgument("a calibration dump's version number is past its field")
            }
            for r in records {
                let added: Int32
                if let sensorId = UInt32(exactly: r.sensorId), let range = UInt32(exactly: r.range) {
                    added = withBytes(r.time) { time, timeLen in
                        withBytes(r.data) { bytes, len in
                            shimmer_host_core_logandstream_calibration_codec_add_record(c, sensorId, range, time, timeLen, bytes, len)
                        }
                    }
                } else {
                    added = SHIMMER_ERROR_ARGUMENT
                }
                guard added == SHIMMER_OK else {
                    throw ShimmerLibraryError.invalidArgument(
                        "a calibration dump's record (sensor \(r.sensorId), range \(r.range)) needs an 8-byte time and at most 255 calibration bytes")
                }
            }
            var n: UInt32 = 0
            return data(shimmer_host_core_logandstream_calibration_codec_dump(c, &n), n)
        }
    }

    /// An inertial sensor's 21-byte calibration record read (the Java driver's
    /// parseCalParamByteArray), its sensitivities divided by `sensitivityScale`
    /// (`CalibrationDefaults.sensitivityScale`: 100 for a gyro); nil for a record that holds none
    /// (shorter than 21 bytes, or all 0xFF or all zero), and for a scale that is not a positive
    /// number.
    public static func parseRecord(_ record: Data, sensitivityScale: Double = 1) -> CalibrationValues? {
        withCodec { c -> CalibrationValues? in
            var n: UInt32 = 0
            let p = withBytes(record) {
                shimmer_host_core_logandstream_calibration_codec_parse_record(c, $0, $1, sensitivityScale, &n)
            }
            guard p != nil, n == 15 else { return nil }
            return CalibrationValues(doubles(p, n)[...])
        }
    }

    /// An inertial sensor's 21-byte calibration record (the Java driver's
    /// generateCalParamByteArray), its sensitivities times `sensitivityScale`: offsets truncated
    /// toward zero, sensitivities and the alignment (in hundredths) rounded half up, a value past
    /// its bytes keeping its low bytes. Throws `ShimmerLibraryError.invalidArgument` for parts of
    /// the wrong length, or a scale that is not a positive number.
    public static func record(_ values: CalibrationValues, sensitivityScale: Double = 1) throws -> Data {
        guard values.offset.count == 3, values.sensitivity.count == 3, values.alignment.count == 9 else {
            throw ShimmerLibraryError.invalidArgument("a calibration is an offset (3), a sensitivity (3) and an alignment (9)")
        }
        return try withCodec { c -> Data in
            var n: UInt32 = 0
            let p = values.offset.withUnsafeBufferPointer { o in
                values.sensitivity.withUnsafeBufferPointer { s in
                    values.alignment.withUnsafeBufferPointer { a in
                        shimmer_host_core_logandstream_calibration_codec_record(
                            c, o.baseAddress, s.baseAddress, a.baseAddress, sensitivityScale, &n)
                    }
                }
            }
            guard p != nil else {
                throw ShimmerLibraryError.invalidArgument("a sensitivity scale is a positive number, not \(sensitivityScale)")
            }
            return data(p, n)
        }
    }

    /// A sensor's defaults for an IMU: its units, sensitivity scale, and the ranges it has defaults
    /// for; nil for a sensor the IMU does not have.
    public static func defaults(imu: Imu, sensorId: Int) -> CalibrationDefaults? {
        guard let id = UInt32(exactly: sensorId) else { return nil }
        let mask = shimmer_host_core_logandstream_default_calibration_ranges(imu.rawValue, id)
        guard mask != 0, let unit = string(shimmer_host_core_logandstream_calibration_unit(id)) else { return nil }
        return CalibrationDefaults(
            unit: unit, sensitivityScale: Int(shimmer_host_core_logandstream_calibration_sensitivity_scale(id)),
            ranges: (0..<32).filter { mask >> UInt32($0) & 1 != 0 },
            defaultRange: Int(shimmer_host_core_logandstream_default_calibration_range(imu.rawValue, id, noSuchRange)))
    }

    /// A sensor's default calibration at a range for an IMU: that range's, or where it has none the
    /// sensor's default range's (a Shimmer3's LSM303DLHC mag has no range 0, and gives range 1's);
    /// nil for a sensor the IMU does not have.
    public static func defaultCalibration(imu: Imu, sensorId: Int, range: Int) -> DefaultCalibration? {
        guard let id = UInt32(exactly: sensorId), let r = UInt32(exactly: range) else { return nil }
        let used = shimmer_host_core_logandstream_default_calibration_range(imu.rawValue, id, r)
        guard used >= 0, let unit = string(shimmer_host_core_logandstream_calibration_unit(id)) else { return nil }
        let values = withCodec { c -> [Double] in
            var n: UInt32 = 0
            return doubles(shimmer_host_core_logandstream_calibration_codec_default(c, imu.rawValue, id, r, &n), n)
        }
        guard values.count == 15 else { return nil }
        return DefaultCalibration(
            range: Int(used), values: CalibrationValues(values[...]), unit: unit,
            sensitivityScale: Int(shimmer_host_core_logandstream_calibration_sensitivity_scale(id)))
    }
}
