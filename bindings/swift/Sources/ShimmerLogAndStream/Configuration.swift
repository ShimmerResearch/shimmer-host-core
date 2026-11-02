import CShimmerLogAndStream
import Foundation

/// One value a setting takes, with the Java driver's label for it.
public struct SettingOption: Equatable, Sendable {
    public var value: Int64
    public var label: String
}

/// A setting a configuration has (`Configuration.settings`).
public struct Setting: Equatable, Sendable {
    /// Its name, e.g. "gyro_range": the same in every release and binding.
    public var key: String
    /// What the Java driver calls it, for display.
    public var label: String
    /// Text (a name: `getText(_:)`, `setText(_:to:)`) rather than a number.
    public var isText: Bool
    /// Why it can be read but not set; nil if it can be set.
    public var readOnly: String?
    /// The values it takes where it is a choice; empty for a number or text.
    public var options: [SettingOption]
}

/// A device's configuration bytes under edit, changed as the Java driver changes them: a connected
/// device's (`LogAndStreamProtocol.editConfiguration()`), or bytes read some other way with the
/// device's hardware, firmware and expansion board (`init(_:device:)`).
///
/// Each change is edited into the bytes; only the fields it owns change, and nothing reaches the
/// device until the host writes `bytes` with `LogAndStreamProtocol.writeConfiguration(_:)`.
/// Settings are numbers or text, by name ("gyro_range", "gsr_range", "device_name", ...):
/// `settings` lists those this device has, with the Java driver's labels, their options and why
/// one is read-only, and `get(_:)`, `set(_:to:)`, `getText(_:)` and `setText(_:to:)` read and
/// change them. A range change also writes the device's calibration for the new range, as the
/// driver does. Sensors are turned on and off by name ("gyro", "gsr", ...) with the driver's rules:
/// `setSensorEnabled(_:_:)` turns off the sensors a change conflicts with, applies each sensor's
/// defaults and the expansion power, and returns what else it changed. `problems` says what the
/// bytes as they stand break. A change that is refused (no such setting or sensor, a read-only
/// setting, a value it does not take) throws `LogAndStreamError.refused` with the core's reason,
/// and changes nothing. The settings and their options can change with an edit (a rate's options
/// follow its low-power mode): list them again after one.
///
///     if let c = p.editConfiguration() {
///         try c.set("gsr_range", to: 1)
///         let notes = try c.setSensorEnabled("gsr", true)   // what else the rules changed
///         let out = try p.writeConfiguration(c.bytes)
///     }
///
/// Not thread-safe: one thread (or one actor) at a time.
public final class Configuration {
    private let c: OpaquePointer

    init(handle: OpaquePointer) {
        c = handle
    }

    /// Configuration bytes read some other way (a docked device's, a file's), from a LogAndStream
    /// device with this hardware, firmware and expansion board. Throws
    /// `LogAndStreamError.invalidArgument` for bytes too short to be a configuration, or hardware
    /// or firmware this library does not support.
    public convenience init(_ data: Data, device: DeviceIdentity) throws {
        let handle = withBytes(data) {
            shimmer_logandstream_config_new(
                UInt32(clamping: device.hardwareVersion), UInt32(clamping: device.firmwareMajor),
                UInt32(clamping: device.firmwareMinor), UInt32(clamping: device.firmwareInternal),
                UInt32(clamping: device.expansionBoardId), UInt32(clamping: device.expansionBoardRevision),
                UInt32(clamping: device.expansionBoardSpecial), $0, $1)
        }
        guard let handle else {
            throw LogAndStreamError.invalidArgument(
                "bytes too short to be a configuration, or hardware or firmware this library does not support")
        }
        self.init(handle: handle)
    }

    deinit {
        shimmer_logandstream_config_free(c)
    }

    /// The bytes as edited so far, to write with `LogAndStreamProtocol.writeConfiguration(_:)`.
    public var bytes: Data {
        var count: UInt32 = 0
        let bytes = shimmer_logandstream_config_bytes(c, &count)
        return data(bytes, count)
    }

    /// The sampling rate the bytes hold, in Hz.
    public var samplingRate: Double {
        shimmer_logandstream_config_sampling_rate(c)
    }

    /// Sets the sampling rate as the Java driver does: corrected to one the device's clock divides
    /// to, and every sensor's own rate re-derived from it.
    public func setSamplingRate(_ rateHz: Double) throws {
        try check(shimmer_logandstream_config_set_sampling_rate(c, rateHz))
    }

    /// The settings this device has, as they stand: read them again after an edit.
    public var settings: [Setting] {
        (0..<shimmer_logandstream_config_setting_count(c)).map { i in
            let options = (0..<shimmer_logandstream_config_setting_option_count(c, i)).map { j in
                SettingOption(
                    value: shimmer_logandstream_config_setting_option_value(c, i, j),
                    label: string(shimmer_logandstream_config_setting_option_label(c, i, j)) ?? "")
            }
            return Setting(
                key: string(shimmer_logandstream_config_setting_key(c, i)) ?? "",
                label: string(shimmer_logandstream_config_setting_label(c, i)) ?? "",
                isText: shimmer_logandstream_config_setting_is_text(c, i) == 1,
                readOnly: string(shimmer_logandstream_config_setting_read_only(c, i)),
                options: options)
        }
    }

    /// A number setting's value: an option's value, or the number itself. Throws for a setting
    /// this configuration does not have, or a text one.
    public func get(_ key: String) throws -> Int64 {
        var value: Int64 = 0
        try check(shimmer_logandstream_config_get(c, key, &value))
        return value
    }

    /// Sets a number setting as the Java driver sets it. Throws `LogAndStreamError.refused` with why
    /// for a setting this configuration does not have, one that is read-only, or a value it does
    /// not take.
    public func set(_ key: String, to value: Int64) throws {
        try check(shimmer_logandstream_config_set(c, key, value))
    }

    /// A text setting's value. Throws for a setting this configuration does not have, or a number
    /// one.
    public func getText(_ key: String) throws -> String {
        guard let text = string(shimmer_logandstream_config_get_text(c, key)) else {
            throw LogAndStreamError.refused("no text setting \(key)")
        }
        return text
    }

    /// Sets a text setting as the Java driver sets it. Throws with why, as `set(_:to:)`.
    public func setText(_ key: String, to text: String) throws {
        try check(shimmer_logandstream_config_set_text(c, key, text))
    }

    /// The sensors this device can turn on, by name (e.g. "gyro", "gsr").
    public var sensors: [String] {
        (0..<shimmer_logandstream_config_sensor_count(c)).map {
            string(shimmer_logandstream_config_sensor_key(c, $0)) ?? ""
        }
    }

    /// Whether a sensor is on. Throws for a sensor this device does not have.
    public func sensorEnabled(_ key: String) throws -> Bool {
        let on = shimmer_logandstream_config_sensor_enabled(c, key)
        if on < 0 {
            throw LogAndStreamError.refused("this device has no sensor \(key)")
        }
        return on == 1
    }

    /// Turns a sensor on or off with the Java driver's rules; what else that changed (a conflicting
    /// sensor turned off, the expansion power), one note each. Throws `LogAndStreamError.refused`
    /// with why for a sensor this device does not have.
    @discardableResult
    public func setSensorEnabled(_ key: String, _ on: Bool) throws -> [String] {
        try check(shimmer_logandstream_config_set_sensor_enabled(c, key, on ? 1 : 0))
        return (0..<shimmer_logandstream_config_note_count(c)).map {
            string(shimmer_logandstream_config_note(c, $0)) ?? ""
        }
    }

    /// What the bytes as they stand break: sensors on that conflict, a sensor the board lacks, an
    /// IMU slower than the sampling rate. Empty if nothing.
    public var problems: [String] {
        (0..<shimmer_logandstream_config_problem_count(c)).map {
            string(shimmer_logandstream_config_problem(c, $0)) ?? ""
        }
    }

    // MARK: Internals

    /// A change's outcome: a refusal throws with the core's reason, read at once.
    private func check(_ code: Int32) throws {
        if code == SHIMMER_ERROR_REFUSED {
            throw LogAndStreamError.refused(string(shimmer_logandstream_config_message(c)) ?? "")
        }
        try ShimmerLogAndStream.check(code)
    }
}
