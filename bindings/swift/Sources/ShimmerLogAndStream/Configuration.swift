import CShimmerHostCore
import Foundation
import ShimmerHostCore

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
/// setting, a value it does not take) throws `ShimmerLibraryError.refused` with the core's reason,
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
    /// `ShimmerLibraryError.invalidArgument` for bytes too short to be a configuration, or hardware
    /// or firmware this library does not support.
    public convenience init(_ data: Data, device: DeviceIdentity) throws {
        let handle = withBytes(data) {
            shimmer_host_core_logandstream_config_new(
                UInt32(clamping: device.hardwareVersion), UInt32(clamping: device.firmwareMajor),
                UInt32(clamping: device.firmwareMinor), UInt32(clamping: device.firmwareInternal),
                UInt32(clamping: device.expansionBoardId), UInt32(clamping: device.expansionBoardRevision),
                UInt32(clamping: device.expansionBoardSpecial), $0, $1)
        }
        guard let handle else {
            throw ShimmerLibraryError.invalidArgument(
                "bytes too short to be a configuration, or hardware or firmware this library does not support")
        }
        self.init(handle: handle)
    }

    deinit {
        shimmer_host_core_logandstream_config_free(c)
    }

    /// The bytes as edited so far, to write with `LogAndStreamProtocol.writeConfiguration(_:)`.
    public var bytes: Data {
        var count: UInt32 = 0
        let bytes = shimmer_host_core_logandstream_config_bytes(c, &count)
        return data(bytes, count)
    }

    /// The sampling rate the bytes hold, in Hz.
    public var samplingRate: Double {
        shimmer_host_core_logandstream_config_sampling_rate(c)
    }

    /// Sets the sampling rate as the Java driver does: corrected to one the device's clock divides
    /// to, and every sensor's own rate re-derived from it.
    public func setSamplingRate(_ rateHz: Double) throws {
        try check(shimmer_host_core_logandstream_config_set_sampling_rate(c, rateHz))
    }

    /// The settings this device has, as they stand: read them again after an edit.
    public var settings: [Setting] {
        (0..<shimmer_host_core_logandstream_config_setting_count(c)).map { i in
            let options = (0..<shimmer_host_core_logandstream_config_setting_option_count(c, i)).map { j in
                SettingOption(
                    value: shimmer_host_core_logandstream_config_setting_option_value(c, i, j),
                    label: string(shimmer_host_core_logandstream_config_setting_option_label(c, i, j)) ?? "")
            }
            return Setting(
                key: string(shimmer_host_core_logandstream_config_setting_key(c, i)) ?? "",
                label: string(shimmer_host_core_logandstream_config_setting_label(c, i)) ?? "",
                isText: shimmer_host_core_logandstream_config_setting_is_text(c, i) == 1,
                readOnly: string(shimmer_host_core_logandstream_config_setting_read_only(c, i)),
                options: options)
        }
    }

    /// A number setting's value: an option's value, or the number itself. Throws for a setting
    /// this configuration does not have, or a text one.
    public func get(_ key: String) throws -> Int64 {
        var value: Int64 = 0
        try check(shimmer_host_core_logandstream_config_get(c, key, &value))
        return value
    }

    /// Sets a number setting as the Java driver sets it. Throws `ShimmerLibraryError.refused` with why
    /// for a setting this configuration does not have, one that is read-only, or a value it does
    /// not take.
    public func set(_ key: String, to value: Int64) throws {
        try check(shimmer_host_core_logandstream_config_set(c, key, value))
    }

    /// A text setting's value. Throws for a setting this configuration does not have, or a number
    /// one.
    public func getText(_ key: String) throws -> String {
        guard let text = string(shimmer_host_core_logandstream_config_get_text(c, key)) else {
            throw ShimmerLibraryError.refused("no text setting \(key)")
        }
        return text
    }

    /// What a text setting becomes when it is set empty (C ABI 45), for a host to show as the
    /// field's placeholder: "device_name" "Shimmer_" and the last four hex digits of the MAC address
    /// the bytes hold, "trial_name" "DefaultTrial", as the Java driver names them. Throws as
    /// `getText(_:)` does.
    public func defaultText(_ key: String) throws -> String {
        guard let text = string(shimmer_host_core_logandstream_config_default_text(c, key)) else {
            throw ShimmerLibraryError.refused("no text setting \(key)")
        }
        return text
    }

    /// Whether the bytes were never written (C ABI 45): the first six are 0xFF, as an erased
    /// configuration memory reads, until a host writes the device a configuration.
    public var isBlank: Bool {
        shimmer_host_core_logandstream_config_blank(c) == 1
    }

    /// Sets a text setting as the Java driver sets it. Throws with why, as `set(_:to:)`.
    public func setText(_ key: String, to text: String) throws {
        try check(shimmer_host_core_logandstream_config_set_text(c, key, text))
    }

    /// The sensors this device can turn on, by name (e.g. "gyro", "gsr").
    public var sensors: [String] {
        (0..<shimmer_host_core_logandstream_config_sensor_count(c)).map {
            string(shimmer_host_core_logandstream_config_sensor_key(c, $0)) ?? ""
        }
    }

    /// Whether a sensor is on. Throws for a sensor this device does not have.
    public func sensorEnabled(_ key: String) throws -> Bool {
        let on = shimmer_host_core_logandstream_config_sensor_enabled(c, key)
        if on < 0 {
            throw ShimmerLibraryError.refused("this device has no sensor \(key)")
        }
        return on == 1
    }

    /// Turns a sensor on or off with the Java driver's rules; what else that changed (a conflicting
    /// sensor turned off, the expansion power), one note each. Throws `ShimmerLibraryError.refused`
    /// with why for a sensor this device does not have.
    @discardableResult
    public func setSensorEnabled(_ key: String, _ on: Bool) throws -> [String] {
        try check(shimmer_host_core_logandstream_config_set_sensor_enabled(c, key, on ? 1 : 0))
        return (0..<shimmer_host_core_logandstream_config_note_count(c)).map {
            string(shimmer_host_core_logandstream_config_note(c, $0)) ?? ""
        }
    }

    /// Why a sensor cannot be turned on, or nil when it can (C ABI 34): the board does not carry it
    /// (the boards that do, and this one, are named), the hardware has no such part, or this release
    /// has no command that writes it. A sensor that conflicts with one that is on can be turned on.
    public func sensorUnavailable(_ key: String) -> String? {
        string(shimmer_host_core_logandstream_config_sensor_unavailable(c, key))
    }

    /// The ExG modes this device has, in a picker's order (C ABI 34); none without ExG.
    public var exgModes: [ExgMode] {
        (0..<shimmer_host_core_logandstream_config_exg_mode_count(c)).map {
            ExgMode(
                label: string(shimmer_host_core_logandstream_config_exg_mode_label(c, $0)) ?? "",
                sensor: string(shimmer_host_core_logandstream_config_exg_mode_sensor(c, $0)) ?? "")
        }
    }

    /// The index in `exgModes` of the mode the chips are in; -1 for none.
    public var exgMode: Int {
        Int(shimmer_host_core_logandstream_config_exg_mode(c))
    }

    /// Puts the ExG chips in mode `i` of `exgModes`, or off for -1, as the Java driver sets them when
    /// the mode's sensor is turned on; two modes are never on together. What else that changed, one
    /// note each. Throws `ShimmerLibraryError.refused` for a mode this device does not have.
    @discardableResult
    public func setExgMode(_ i: Int) throws -> [String] {
        guard let mode = Int32(exactly: i) else {
            throw i < -1
                ? ShimmerLibraryError.refusedCall(SHIMMER_ERROR_ARGUMENT)
                : ShimmerLibraryError.refused("no ExG mode \(i)")
        }
        try check(shimmer_host_core_logandstream_config_set_exg_mode(c, mode))
        return (0..<shimmer_host_core_logandstream_config_note_count(c)).map {
            string(shimmer_host_core_logandstream_config_note(c, $0)) ?? ""
        }
    }

    /// Replaces ExG chip `chip`'s (0 or 1) ten register bytes, configuration bytes 10-19 and then
    /// 20-29, as a host sets a bank it edits by hand (C ABI 47). Only those bytes change: `exgMode`,
    /// the sensors and the ExG settings then read what the bank holds, and this configuration keeps
    /// all it knows of the device it was read from (the calibrations its dump gave for the ranges
    /// not in use, the button mode it was read in), which one made again from these bytes loses.
    /// Throws `ShimmerLibraryError.refused` for another chip, or for anything but ten bytes,
    /// changing nothing.
    public func setExgRegisters(_ chip: Int, _ registers: Data) throws {
        guard let which = UInt32(exactly: chip) else {
            throw ShimmerLibraryError.refused("no ExG chip \(chip): the chips are 0 and 1")
        }
        let code = withBytes(registers) { shimmer_host_core_logandstream_config_set_exg_registers(c, which, $0, $1) }
        try check(code)
    }

    /// Gives this configuration the unit's calibration dump (C ABI 49): a docked unit's card file,
    /// `/Calibration/calib_<the last four hex digits of its MAC>`, or a GET_CALIB_DUMP reply. A unit
    /// read through a dock or its USB port gives its configuration and no calibrations: they are on
    /// its card, which is a drive while it is docked. Each record for a sensor and range this device
    /// has replaces what the configuration held, except one for a range a calibration was typed for
    /// (`setCalibrationForRange`); a range change then writes the unit's own calibration for the new
    /// range. Docked, the card's file is the unit's calibration, so the block for a range in use
    /// takes the file's record where the two differ, as Consensys's configuration does; no other
    /// byte changes. Returns how many records it took: 0 for bytes that are not this kind of
    /// device's dump.
    @discardableResult
    public func applyCalibrationDump(_ dump: Data) throws -> Int {
        let taken = withBytes(dump) { shimmer_host_core_logandstream_config_apply_calibration_dump(c, $0, $1) }
        try check(taken)
        return Int(taken)
    }

    /// Sets a sensor's calibration (its dump sensor ID) at any of its ranges (C ABI 49), dated
    /// `calibTimeMs` (milliseconds since 1970, this host's clock): offset and sensitivity 3 values
    /// each, alignment 9, row by row. For the range in use the sensor's block takes it, for another a
    /// later change to that range writes it. A calibration dump given after it does not replace it. A
    /// Shimmer3 LSM303DLHC's mag block holds the calibration of the mag range set, as the firmware
    /// files it. Throws `ShimmerLibraryError.invalidArgument` for values that are not 3, 3 and 9, and
    /// `ShimmerLibraryError.refused` for a sensor or range the device has no calibration for, a value
    /// that is not a number or a time before 1970, changing nothing.
    public func setCalibrationForRange(
        sensorId: UInt32, range: UInt32, offset: [Double], sensitivity: [Double], alignment: [Double],
        calibTimeMs: Int64
    ) throws {
        for (values, count, what) in [(offset, 3, "offset"), (sensitivity, 3, "sensitivity"), (alignment, 9, "alignment")]
        where values.count != count {
            throw ShimmerLibraryError.invalidArgument("a calibration's \(what) is \(count) values, not \(values.count)")
        }
        let code = offset.withUnsafeBufferPointer { o in
            sensitivity.withUnsafeBufferPointer { s in
                alignment.withUnsafeBufferPointer { a in
                    shimmer_host_core_logandstream_config_set_calibration_for_range(
                        c, sensorId, range, o.baseAddress, s.baseAddress, a.baseAddress, calibTimeMs)
                }
            }
        }
        try check(code)
    }

    /// The calibration dump to write to the unit's card after a docked configuration write (C ABI
    /// 49), to the file it was read from (`/Calibration/calib_<the last four hex digits of its
    /// MAC>`): at undock the unit reads it, and its calibrations follow the configuration. It holds
    /// every sensor and range as this configuration holds them: the records `applyCalibrationDump`
    /// took and the calibrations typed since. Nil until a dump was given, since without one the
    /// ranges the unit has its own calibration for would be written back as defaults.
    public var calibrationDump: Data? {
        var count: UInt32 = 0
        guard let bytes = shimmer_host_core_logandstream_config_calibration_dump(c, &count) else { return nil }
        return data(bytes, count)
    }

    /// Each enabled sensor's own rate against the sampling rate (C ABI 34): the gyroscope, the
    /// wide-range accelerometer and the magnetometer, in that order; one that is off or powered down
    /// has no row.
    public var rateRows: [RateRow] {
        (0..<shimmer_host_core_logandstream_config_rate_row_count(c)).map { i in
            var sensor: UnsafePointer<CChar>?
            var hz = 0.0
            var covers: Int32 = 0
            let rc = shimmer_host_core_logandstream_config_rate_row(c, i, &sensor, &hz, &covers)
            precondition(rc == SHIMMER_OK, "shimmer_host_core_logandstream_config_rate_row failed: \(rc)")
            return RateRow(sensor: string(sensor) ?? "", hz: hz, covers: covers != 0)
        }
    }

    /// Why a setting is held or hidden on this configuration, or nil when it is free (C ABI 34): the
    /// event channel's and the audio ones until the device has said it has them, and "tcxo", always.
    public func settingGate(_ key: String) -> String? {
        string(shimmer_host_core_logandstream_config_setting_gate(c, key))
    }

    /// What the bytes as they stand break: sensors on that conflict, a sensor the board lacks, an
    /// IMU slower than the sampling rate. Empty if nothing.
    public var problems: [String] {
        (0..<shimmer_host_core_logandstream_config_problem_count(c)).map {
            string(shimmer_host_core_logandstream_config_problem(c, $0)) ?? ""
        }
    }

    // MARK: Configuration bytes 232 and 233 (C ABI 22)
    //
    // Byte 232 holds the event channel's settings: button_mode (what a press does, and whether
    // presses are recorded), log_triggers (what else starts SD logging) and ttl_input (whether the
    // TTL input is recorded). Byte 233 holds a Shimmer3R's audio_mode and sound_level (the
    // microphone's A-weighted level, a channel in the data). A configuration offers a byte's
    // settings only where the firmware has the byte. log_triggers is held, not offered, while
    // button_mode is "As before" (settingGate says why), and is still read and set by name.

    /// What the device's board supports of the event channel's inputs, as the firmware decides it
    /// (C ABI 45): a Shimmer3R with an SR48-6-0 board neither records presses nor has the TTL
    /// input, and the firmware drops both from byte 232; every other board has both.
    public var boardSupport: BoardSupport {
        let flags = shimmer_host_core_logandstream_config_board_support(c)
        return BoardSupport(
            recordsPresses: flags & Int32(SHIMMER_LOGANDSTREAM_BOARD_RECORDS_PRESSES) != 0,
            ttlInput: flags & Int32(SHIMMER_LOGANDSTREAM_BOARD_TTL_INPUT) != 0)
    }

    /// What configuration byte 232 does on the device as the bytes stand, as the firmware works it
    /// out with Start Logging On Button Press (byte 217) and the board (C ABI 45); nil without the
    /// event channel, whose firmware does not read the byte.
    public var buttonLogModeBehaviour: ButtonLogModeBehaviour? {
        let flags = shimmer_host_core_logandstream_config_button_log_mode_behaviour(c)
        return flags < 0 ? nil : ButtonLogModeBehaviour(flags: flags)
    }

    /// Says whether the firmware these bytes are for has the event channel, which brings byte
    /// 232's settings in or takes them out: list `settings` again afterwards. For bytes read some
    /// other way (`init(_:device:)`, a dock's); a connected device's
    /// (`LogAndStreamProtocol.editConfiguration()`) has them where the device had said so when it
    /// was taken. Ignored for bytes too short to hold the byte.
    public func setEventChannel(_ on: Bool) throws {
        try check(shimmer_host_core_logandstream_config_set_event_channel(c, on ? 1 : 0))
    }

    /// Says whether the firmware these bytes are for records audio, which brings byte 233's
    /// settings in or takes them out, as `setEventChannel(_:)` does byte 232's. Ignored on a
    /// Shimmer3, which has no microphone.
    public func setAudio(_ on: Bool) throws {
        try check(shimmer_host_core_logandstream_config_set_audio(c, on ? 1 : 0))
    }

    /// Makes on these bytes the checks the connected device's firmware will make when it takes
    /// them, so that what is written is what reads back: the TCXO setting cleared, always; where
    /// the device has said it has the event channel (`LogAndStreamProtocol.eventChannel`), byte
    /// 232 corrected, single touch cleared and Start Logging On Button Press held at the button
    /// mode's nearest equivalent (and on an SR48-6-0 board no press recording and no TTL input);
    /// where it has said it records audio (`LogAndStreamProtocol.audio`), byte 233 corrected. How
    /// many bytes it changed, 0 for none. Call it before `LogAndStreamProtocol.writeConfiguration(_:)`.
    @discardableResult
    public func applyFirmwareRules(of device: LogAndStreamProtocol) throws -> Int {
        let changed = shimmer_host_core_logandstream_config_apply_firmware_rules(device.handle, c)
        try check(changed)
        return Int(changed)
    }

    /// Whether a value of configuration byte 233, or of its audio_mode setting, keeps raw audio,
    /// which records speech: modes 2 and 3, by the value's bits 0-1. Ask the user before writing
    /// such a mode, and everyone near the device needs to know. False for a value that is not a
    /// byte.
    public static func audioModeRecordsSpeech(_ value: Int) -> Bool {
        shimmer_host_core_logandstream_audio_mode_records_speech(UInt32(clamping: value)) == 1
    }

    /// Whether the firmware has the sound-level channel, from configuration byte 233 as a host
    /// wrote it and as the device read it back (C ABI 45): true when bit 4 came back, false when
    /// the firmware cleared it, which it does where it has no such channel; nil when the byte
    /// written did not set bit 4, which asks nothing. Ask only where the configuration has audio:
    /// firmware from before audio recording stores the byte as written. Throws
    /// `ShimmerLibraryError.invalidArgument` for a value that is not a byte.
    public static func soundLevelSupportedByReadback(written: Int, readBack: Int) throws -> Bool? {
        for value in [written, readBack] where !(0...255).contains(value) {
            throw ShimmerLibraryError.invalidArgument("byte 233 is a byte, not \(value)")
        }
        let has = shimmer_host_core_logandstream_sound_level_supported_by_readback(UInt32(written), UInt32(readBack))
        return has < 0 ? nil : has == 1
    }

    // MARK: The button mode in two parts (C ABI 23)
    //
    // Byte 232's button_mode (bits 0-2) holds two settings a host can show apart: whether every
    // press and release is recorded, which can be offered as an enable of its own beside the
    // sensors, and what a press does to logging, a setting with its choices. The firmware has a
    // mode for only some of them together: presses are recorded only with no press or a double
    // press.

    /// A value of byte 232, or of its button_mode setting, as its two settings, read as the
    /// firmware reads the byte (corrected first: a reserved mode, or a byte with bit 7 set, is as
    /// before). Throws `ShimmerLibraryError.invalidArgument` for a value that is not a byte.
    public static func splitButtonMode(_ raw: Int) throws -> ButtonModeParts {
        let value = UInt32(exactly: raw) ?? .max
        let records = try buttonModeAnswer(shimmer_host_core_logandstream_button_mode_records_presses(value), raw)
        let code = try buttonModeAnswer(shimmer_host_core_logandstream_button_mode_logging(value), raw)
        guard let logging = ButtonLogging(rawValue: code) else { throw ShimmerLibraryError.refusedCall(code) }
        return ButtonModeParts(recordsPresses: records == 1, logging: logging)
    }

    /// The button mode to set (`set("button_mode", to:)`) for the two settings together; nil where
    /// the firmware has no mode for them (`canRecordPressesWith(_:)` is false).
    public static func joinButtonMode(recordsPresses: Bool, logging: ButtonLogging) -> ButtonMode? {
        let mode = shimmer_host_core_logandstream_join_button_mode(recordsPresses ? 1 : 0, logging.rawValue)
        return ButtonMode(rawValue: Int(mode))
    }

    /// Whether presses can be recorded while a press does this to logging: for none and for a
    /// double press only, which are the firmware's modes with recording.
    public static func canRecordPressesWith(_ logging: ButtonLogging) -> Bool {
        shimmer_host_core_logandstream_can_record_presses_with(logging.rawValue) == 1
    }

    /// A value of byte 232, corrected, with press recording turned on: what a press does to
    /// logging moved to the nearest choice that goes with recording, a single press to a double
    /// press, and as before to what Start Logging On Button Press (byte 217 bit 5,
    /// `userButtonEnable`) made of it. Throws `ShimmerLibraryError.invalidArgument` for a value that
    /// is not a byte.
    public static func withPressRecording(_ raw: Int, userButtonEnable: Bool) throws -> Int {
        let value = UInt32(exactly: raw) ?? .max
        let byte = shimmer_host_core_logandstream_with_press_recording(value, userButtonEnable ? 1 : 0)
        return try Int(buttonModeAnswer(byte, raw))
    }

    /// The choices of what a press does to logging, with their labels, as a setting offers them:
    /// as before first.
    public static func buttonLoggingOptions() -> [ButtonLoggingOption] {
        (0..<shimmer_host_core_logandstream_button_logging_option_count()).compactMap { i -> ButtonLoggingOption? in
            guard let logging = ButtonLogging(rawValue: shimmer_host_core_logandstream_button_logging_option_value(i)) else {
                return nil
            }
            let label = string(shimmer_host_core_logandstream_button_logging_option_label(i)) ?? ""
            return ButtonLoggingOption(logging: logging, label: label)
        }
    }

    /// A button mode call's answer: the library's argument error, a value that is not a byte,
    /// thrown as this binding's.
    private static func buttonModeAnswer(_ code: Int32, _ raw: Int) throws -> Int32 {
        if code == SHIMMER_ERROR_ARGUMENT {
            throw ShimmerLibraryError.invalidArgument("\(raw) is not a byte, as a value of configuration byte 232 is")
        }
        try ShimmerHostCore.check(code)
        return code
    }

    // MARK: Internals

    /// A change's outcome: a refusal throws with the core's reason, read at once.
    private func check(_ code: Int32) throws {
        if code == SHIMMER_ERROR_REFUSED {
            throw ShimmerLibraryError.refused(string(shimmer_host_core_logandstream_config_message(c)) ?? "")
        }
        try ShimmerHostCore.check(code)
    }
}

/// What a press of the button does to logging (SHIMMER_BUTTON_LOGGING_*, C ABI 23): one of the
/// two settings configuration byte 232's button_mode holds (`Configuration.splitButtonMode(_:)`).
public enum ButtonLogging: Int32, CaseIterable, Sendable {
    /// Start Logging On Button Press (byte 217 bit 5) decides, as before the event channel: mode 0.
    case asBefore = 0
    /// A press never starts or stops logging: modes 1 and 5.
    case none = 1
    /// A press starts and stops logging: mode 2.
    case singlePress = 2
    /// A double press starts and stops logging: modes 3 and 4.
    case doublePress = 3
}

/// Configuration byte 232's button_mode, bits 0-2 (SHIMMER_BUTTON_MODE_*, C ABI 23): the value
/// `Configuration.set("button_mode", to:)` takes.
public enum ButtonMode: Int, CaseIterable, Sendable {
    /// As before: Start Logging On Button Press decides.
    case legacy = 0
    case disabled = 1
    /// A press starts and stops logging.
    case singlePress = 2
    /// A double press starts and stops logging.
    case doublePress = 3
    /// A double press starts and stops logging, and every press and release is recorded.
    case doubleRecorded = 4
    /// Every press and release is recorded, logging untouched.
    case recorded = 5
}

/// A button mode's two settings (`Configuration.splitButtonMode(_:)`), which
/// `Configuration.joinButtonMode(recordsPresses:logging:)` joins again.
public struct ButtonModeParts: Equatable, Sendable {
    /// Whether every press and release is recorded.
    public var recordsPresses: Bool
    /// What a press does to logging.
    public var logging: ButtonLogging

    public init(recordsPresses: Bool, logging: ButtonLogging) {
        self.recordsPresses = recordsPresses
        self.logging = logging
    }
}

/// What a configuration's device's board supports of the event channel's inputs (C ABI 45):
/// `Configuration.boardSupport`. A Shimmer3R with an SR48-6-0 board has neither; every other board
/// has both.
public struct BoardSupport: Equatable, Sendable {
    /// The board passes the button's presses to the firmware, which can record them.
    public var recordsPresses: Bool
    /// The board has the TTL input.
    public var ttlInput: Bool

    public init(recordsPresses: Bool, ttlInput: Bool) {
        self.recordsPresses = recordsPresses
        self.ttlInput = ttlInput
    }
}

/// What configuration byte 232 does on a device as the bytes stand, as the firmware works it out
/// with byte 217 and the board (C ABI 45): `Configuration.buttonLogModeBehaviour`.
public struct ButtonLogModeBehaviour: Equatable, Sendable {
    /// A press starts and stops logging.
    public var pressTogglesLogging: Bool
    /// It takes a double press.
    public var doublePress: Bool
    /// Every press is recorded in the event file.
    public var recordsPresses: Bool
    /// Undocking starts logging.
    public var undockStartsLogging: Bool
    /// Nothing can start SD logging.
    public var loggingDisabled: Bool
    /// The button does nothing, its LED included.
    public var buttonDisabled: Bool

    public init(
        pressTogglesLogging: Bool = false, doublePress: Bool = false, recordsPresses: Bool = false,
        undockStartsLogging: Bool = false, loggingDisabled: Bool = false, buttonDisabled: Bool = false
    ) {
        self.pressTogglesLogging = pressTogglesLogging
        self.doublePress = doublePress
        self.recordsPresses = recordsPresses
        self.undockStartsLogging = undockStartsLogging
        self.loggingDisabled = loggingDisabled
        self.buttonDisabled = buttonDisabled
    }

    init(flags: Int32) {
        self.init(
            pressTogglesLogging: flags & Int32(SHIMMER_LOGANDSTREAM_BUTTON_PRESS_TOGGLES_LOGGING) != 0,
            doublePress: flags & Int32(SHIMMER_LOGANDSTREAM_BUTTON_DOUBLE_PRESS) != 0,
            recordsPresses: flags & Int32(SHIMMER_LOGANDSTREAM_BUTTON_RECORDS_PRESSES) != 0,
            undockStartsLogging: flags & Int32(SHIMMER_LOGANDSTREAM_BUTTON_UNDOCK_STARTS_LOGGING) != 0,
            loggingDisabled: flags & Int32(SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_DISABLED) != 0,
            buttonDisabled: flags & Int32(SHIMMER_LOGANDSTREAM_BUTTON_DISABLED) != 0)
    }
}

/// One choice of what a press does to logging, with its label (`Configuration.buttonLoggingOptions()`).
public struct ButtonLoggingOption: Equatable, Sendable {
    public var logging: ButtonLogging
    public var label: String
}
