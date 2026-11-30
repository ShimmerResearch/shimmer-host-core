// A device's calibrations, as the library reads them (C ABI 13), and what to tell a person about
// them (C ABI 30).

/// Where a calibration was read.
public enum CalibrationSource: Int, Sendable {
    /// Not read: the defaults.
    case none = 0
    /// An SD data file's header.
    case sdHeader = 1
    /// The configuration's calibration blocks.
    case configuration = 3
    /// The calibration dump.
    case dump = 4
}

/// An inertial sensor's calibration at one range, as `LogAndStreamProtocol.writeCalibration`
/// takes it.
public struct CalibrationValues: Equatable, Sendable {
    public var offset: [Double]
    public var sensitivity: [Double]
    /// Row by row.
    public var alignment: [Double]

    /// Its 15 values, `writeCalibration`'s order.
    public var values: [Double] { offset + sensitivity + alignment }

    public init(offset: [Double], sensitivity: [Double], alignment: [Double]) {
        self.offset = offset
        self.sensitivity = sensitivity
        self.alignment = alignment
    }

    init(_ v: ArraySlice<Double>) {
        let a = Array(v)
        offset = Array(a[0..<3])
        sensitivity = Array(a[3..<6])
        alignment = Array(a[6..<15])
    }
}

/// One of a device's calibrations (`LogAndStreamProtocol.calibrations`).
public struct Calibration: Equatable, Sendable {
    /// The calibration dump's sensor ID, and the range, as `writeCalibration` takes them.
    public var sensorId: Int
    public var range: Int
    /// The sensor, as `Configuration.sensors` names it: "accel_ln", "gyro", ...
    public var sensor: String
    /// The range, as the configuration's range setting labels it: "+/- 250dps".
    public var rangeLabel: String
    /// The calibration in force: the device's own, each part where it gave it, else the default.
    public var inForce: CalibrationValues
    public var defaults: CalibrationValues
    /// All of the device's own is in force.
    public var own: Bool
    public var source: CalibrationSource
    /// When it was calibrated, in milliseconds since the Unix epoch; 0 if undated.
    public var calibratedAtMs: Double

    /// From the C ABI's 33 values.
    init(sensorId: Int, range: Int, sensor: String, rangeLabel: String, values v: [Double]) {
        let v = v.count >= 33 ? v : v + Array(repeating: 0, count: 33 - v.count)
        self.sensorId = sensorId
        self.range = range
        self.sensor = sensor
        self.rangeLabel = rangeLabel
        inForce = CalibrationValues(v[0..<15])
        defaults = CalibrationValues(v[15..<30])
        own = v[30] == 1
        source = CalibrationSource(rawValue: Int(v[31])) ?? .none
        calibratedAtMs = v[32]
    }
}

/// What to tell a person about a device's calibrations (C ABI 30;
/// `LogAndStreamProtocol.calibrationWarnings`, `SdDataFile.calibrationWarnings`). Today there is
/// one, "stale_ln_accel_default": a Shimmer3 whose own low-noise accel calibration is the pre-2025
/// default record (offset 2253 and sensitivity 92 on every axis, with the Kionix alignment), which
/// reads about 17 % high, as the Java driver warns of it. The record stays in force, so decoded
/// values are unchanged: show the warning once a connection, and have the user recalibrate.
public struct CalibrationWarning: Equatable, Sendable {
    /// Stable, for a host to tell the warnings apart: "stale_ln_accel_default".
    public var key: String
    /// What to tell a person.
    public var message: String

    public init(key: String, message: String) {
        self.key = key
        self.message = message
    }
}
