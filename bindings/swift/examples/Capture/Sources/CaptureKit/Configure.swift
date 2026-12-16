// Configuring a device (bindings/CAPTURE.md): what the configuration editor shows beside the
// library's own settings, which are listed with their labels: the sensors' names, the same in every
// app, and the Java driver's labels made plain.

import Foundation
import ShimmerHostCore
import ShimmerLogAndStream

/// The sensors' names, as bindings/CAPTURE.md gives them.
public let sensorNames: [String: String] = [
    "accel_ln": "Low-noise accelerometer", "gyro": "Gyroscope", "mag": "Magnetometer",
    "accel_wr": "Wide-range accelerometer", "alt_accel": "High-g accelerometer", "alt_mag": "Second magnetometer",
    "pressure": "Pressure and temperature", "battery": "Battery voltage",
    "ext_exp_adc_a7": "External ADC A7", "ext_exp_adc_a6": "External ADC A6", "ext_exp_adc_a15": "External ADC A15",
    "int_exp_adc_a1": "Internal ADC A1", "int_exp_adc_a12": "Internal ADC A12", "int_exp_adc_a13": "Internal ADC A13",
    "int_exp_adc_a14": "Internal ADC A14", "gsr": "GSR", "ppg": "PPG", "ecg": "ECG", "emg": "EMG",
    "exg_test": "ExG test signal", "exg_respiration": "Respiration", "exg_three_unipolar": "ExG three unipolar inputs",
    "exg_custom": "ExG custom", "bridge_amp": "Bridge amplifier", "resistance_amp": "Resistance amplifier",
    "skin_temperature_probe": "Skin temperature probe",
]

/// A sensor's name; its key where the spec gives none.
public func sensorName(_ key: String) -> String { sensorNames[key] ?? key }

/// A label of the Java driver's, some of which are HTML ("<html>SD Log Recording<br>Only</html>").
public func plainLabel(_ label: String) -> String {
    label.replacingOccurrences(of: "<br\\s*/?>", with: " ", options: [.regularExpression, .caseInsensitive])
        .replacingOccurrences(of: "<[^>]+>", with: "", options: .regularExpression)
        .trimmingCharacters(in: .whitespaces)
}

/// The configuration's range setting for each calibrated sensor, to mark the range in use.
public let rangeSettings: [String: String] = [
    "accel_ln": "accel_ln_range", "gyro": "gyro_range", "accel_wr": "wr_accel_range", "mag": "mag_range",
    "alt_accel": "alt_accel_range", "alt_mag": "alt_mag_range",
]

/// Where a calibration was read, in words.
public func calibrationSource(_ source: CalibrationSource) -> String {
    switch source {
    case .none: return "nowhere"
    case .sdHeader: return "an SD file's header"
    case .configuration: return "the configuration"
    case .dump: return "the calibration dump"
    }
}

/// Whether a configuration's Audio Recording keeps raw audio, which records speech (the library's
/// `audioModeRecordsSpeech`, of its `audio_mode` setting); false where it has no such setting.
public func recordsSpeech(_ configuration: Configuration) -> Bool {
    guard let mode = try? configuration.get("audio_mode") else { return false }
    return Configuration.audioModeRecordsSpeech(Int(mode))
}

/// What the configuration editor asks before a Write that would keep raw audio.
public let speechQuestion = "Raw audio records speech. This Audio Recording setting keeps the microphone's raw audio "
    + "on the SD card while the device logs, and everyone near the device needs to know. Write it?"

/// How the configuration editor's Write went (`DeviceSession.writeEdit`).
public enum ConfigurationWrite: Equatable, Sendable {
    /// Sent to the device, after the firmware's own checks changed this many bytes of the edit; the
    /// result comes as every configuration write's does.
    case written(corrected: Int)
    /// Raw audio records speech, and the answer was no: nothing was written.
    case declined
    /// No device to write to: nothing was written.
    case notConnected
}

/// How many bytes `edited` changes of `device`'s.
public func changedBytes(_ edited: Data, from device: Data) -> Int {
    zip(edited, device).filter { $0 != $1 }.count + abs(edited.count - device.count)
}
