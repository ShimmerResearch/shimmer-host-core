// The configuration editor's ExG card and the rest of what it shows beside the library's settings
// (bindings/CAPTURE.md, "The configuration" and "The ExG card"): Off and the board's ExG modes, what
// the chips hold, the gain and resolution up front and the rest of the ExG settings under Advanced,
// the two chips' register banks as hex; the sensors and settings the library holds, with why; and
// each enabled sensor's rate against the stream's. Every value is the library's, read from and
// written to the same `Configuration` as the rest of the editor.

import Foundation
import ShimmerHostCore
import ShimmerLogAndStream

/// The ExG modes a unit holds but the card does not offer to pick: they show only while held.
/// Custom alone: three unipolar inputs are offered, as Consensys's ECG/EMG tile offers them.
public let exgHeldOnly: Set<String> = ["exg_custom"]

/// The ExG settings the card shows up front; the rest are folded under Advanced.
public let exgFront = ["exg_gain", "exg_resolution"]

/// Whether a sensor is one of the ExG chips' (the card's, on an ExG board).
public func isExgSensor(_ key: String) -> Bool {
    key == "ecg" || key == "emg" || key.hasPrefix("exg_")
}

/// Whether the configuration shows the ExG card: its board has ExG (`exgModes` is not empty).
public func showsExgCard(_ c: Configuration) -> Bool { !c.exgModes.isEmpty }

/// One choice of the card's mode: Off (`index` -1, no sensor) or one of the board's `exgModes`.
public struct ExgChoice: Equatable, Sendable {
    /// The mode's sensor key; empty for Off.
    public var sensor: String
    public var label: String
    /// Its index in `exgModes`, for `setExgMode`; -1 for Off.
    public var index: Int
}

/// The card's choices: Off, then each of the board's modes in the library's order; custom only
/// while the chips hold it, since the card does not offer it.
public func exgChoices(_ c: Configuration) -> [ExgChoice] {
    let current = c.exgMode
    let modes = c.exgModes.enumerated().map { ExgChoice(sensor: $0.element.sensor, label: $0.element.label, index: $0.offset) }
    return ([ExgChoice(sensor: "", label: "Off", index: -1)] + modes)
        .filter { !exgHeldOnly.contains($0.sensor) || $0.index == current }
}

/// What the card says the chips hold ("The chips hold: ECG."), then each ExG mode the library holds
/// on this board with its reason.
public func exgHolds(_ c: Configuration) -> String {
    let modes = c.exgModes
    let current = c.exgMode
    let holds = modes.indices.contains(current) ? modes[current].label : "Off"
    let held = c.sensors.filter { key in isExgSensor(key) && !modes.contains { $0.sensor == key } }
        .compactMap { key in c.sensorUnavailable(key).map { " \(sensorName(key)): \($0)" } }
    return "The chips hold: \(holds)." + held.joined()
}

/// The library's ExG settings for the card: the gain and resolution up front, in that order, and the
/// rest as the library lists them, for Advanced.
public func exgSettings(_ c: Configuration) -> (front: [Setting], advanced: [Setting]) {
    let all = c.settings.filter { $0.key.hasPrefix("exg_") }
    let front = exgFront.compactMap { key in all.first { $0.key == key } }
    return (front, all.filter { !exgFront.contains($0.key) })
}

/// The settings the editor's list shows: all the library's, less the ExG ones where the card shows them.
public func listedSettings(_ c: Configuration) -> [Setting] {
    let card = showsExgCard(c)
    return c.settings.filter { !(card && $0.key.hasPrefix("exg_")) }
}

/// The sensors the editor's grid shows as switches: all the library's, less the ExG ones where the
/// card shows them.
public func listedSensors(_ c: Configuration) -> [String] {
    let card = showsExgCard(c)
    return c.sensors.filter { !(card && isExgSensor($0)) }
}

/// Chip `chip`'s (0 or 1) 10 register bytes in the configuration (bytes 10-19, then 20-29), as hex:
/// "02 a0 10 40 40 2d 00 00 02 03". Empty for bytes too short to hold them.
public func exgBankHex(_ bytes: Data, chip: Int) -> String {
    let start = 10 + chip * 10
    guard chip == 0 || chip == 1, bytes.count >= start + 10 else { return "" }
    let from = bytes.startIndex + start
    return bytes[from..<from + 10].map { String(format: "%02x", $0) }.joined(separator: " ")
}

/// A bank edit refused: the text is not 10 bytes of hex, or there is no configuration to edit.
public struct ExgBankRefused: Error, Equatable, CustomStringConvertible {
    public var description: String

    public init(description: String) {
        self.description = description
    }
}

/// A bank's text as its 10 bytes: hex, with or without "0x", separated by anything that is not hex.
/// Throws `ExgBankRefused` for anything else.
public func parseExgBank(_ text: String) throws -> [UInt8] {
    let parts = text.replacingOccurrences(of: "0x", with: "", options: .caseInsensitive)
        .replacingOccurrences(of: "[^0-9a-fA-F]", with: " ", options: .regularExpression)
        .split(separator: " ")
    let bytes = parts.compactMap { $0.count <= 2 ? UInt8($0, radix: 16) : nil }
    guard parts.count == 10, bytes.count == 10 else {
        throw ExgBankRefused(description: "10 bytes of hex, such as 02 a0 10 40 40 2d 00 00 02 03")
    }
    return bytes
}

/// Chip `chip`'s register bank set from hex: a new configuration from `c`'s bytes with those 10
/// replaced, for the device `device` (the edit's identity), with the event channel's and audio's
/// settings where the device has said it has them. `c` is left as it was; a refused edit throws.
public func editExgBank(
    _ c: Configuration, chip: Int, hex text: String, device: DeviceIdentity, eventChannel: Bool?, audio: Bool?
) throws -> Configuration {
    let bank = try parseExgBank(text)
    var bytes = c.bytes
    let start = 10 + chip * 10
    guard chip == 0 || chip == 1, bytes.count >= start + 10 else {
        throw ExgBankRefused(description: "no ExG registers to edit")
    }
    for (i, b) in bank.enumerated() { bytes[bytes.startIndex + start + i] = b }
    let next = try Configuration(bytes, device: device)
    if eventChannel == true { try next.setEventChannel(true) }
    if audio == true { try next.setAudio(true) }
    return next
}

/// The sensors in the layout's groups, in order (as the TypeScript app groups them), so that a
/// sensor the board lacks is still shown, held with the library's reason.
public let sensorLayout = [
    "accel_ln", "accel_wr", "alt_accel", "gyro", "mag", "alt_mag",
    "pressure", "battery",
    "gsr", "ppg", "bridge_amp", "resistance_amp", "skin_temperature_probe",
    "ecg", "emg", "exg_test", "exg_respiration", "exg_three_unipolar", "exg_custom",
    "ext_exp_adc_a7", "ext_exp_adc_a6", "ext_exp_adc_a15",
    "int_exp_adc_a1", "int_exp_adc_a12", "int_exp_adc_a13", "int_exp_adc_a14",
]

/// A sensor or setting the library holds on this configuration, with why.
public struct HeldItem: Equatable, Sendable {
    public var key: String
    public var name: String
    public var why: String
}

/// The sensors of the layout this configuration does not offer, each with the library's reason
/// (`sensorUnavailable`); the ExG ones left to the card where it shows.
public func heldSensors(_ c: Configuration) -> [HeldItem] {
    let have = Set(c.sensors)
    let card = showsExgCard(c)
    return sensorLayout.filter { !have.contains($0) && !(card && isExgSensor($0)) }
        .map { HeldItem(key: $0, name: sensorName($0), why: c.sensorUnavailable($0) ?? "not on this device") }
}

/// The settings a form shows as held when the library says why (`settingGate`), with the names they
/// would have: the event channel's, the audio ones and the TCXO.
public let gatedSettings: [(key: String, name: String)] = [
    ("button_mode", "Button mode"), ("log_triggers", "What else starts logging"), ("ttl_input", "Record TTL input"),
    ("audio_mode", "Audio recording"), ("sound_level", "Sound level"), ("tcxo", "TCXO"),
]

/// The gated settings this configuration does not offer, each with the library's reason.
public func heldSettings(_ c: Configuration) -> [HeldItem] {
    let offered = Set(c.settings.map(\.key))
    return gatedSettings.filter { !offered.contains($0.key) }
        .compactMap { g in c.settingGate(g.key).map { HeldItem(key: g.key, name: g.name, why: $0) } }
}

/// A rate as JavaScript prints it: 256, 51.2.
public func hzText(_ hz: Double) -> String {
    hz.isFinite && hz == hz.rounded() && abs(hz) < 1e15 ? String(Int64(hz)) : "\(hz)"
}

/// One of the library's rate rows, in words: "Gyroscope: 256 Hz, keeps up with the 51.2 Hz stream".
public func rateRowText(_ r: RateRow, samplingRate: Double) -> String {
    "\(sensorName(r.sensor)): \(hzText(r.hz)) Hz, \(r.covers ? "keeps up with" : "slower than") the "
        + "\(hzText(samplingRate)) Hz stream"
}
