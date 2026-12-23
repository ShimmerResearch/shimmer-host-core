// What Shimmer Capture says of the Bluetooth module (bindings/CAPTURE.md): the module as the device's
// figures and the event log give it, an image once chosen, and why the module may not be updated.
// The label, the CRC-32 and the reason are the library's; these are the words around them.

import Foundation
import ShimmerIf820
import ShimmerLogAndStream

/// The Bluetooth module as the app shows it (bindings/CAPTURE.md, "What each device shows"): the
/// library's label for the text `readBluetoothModuleVersion` gave (`bluetoothModuleLabel`, C ABI
/// 48), or "not reported" for a module that gave none.
public func bluetoothModuleShown(_ label: String?) -> String {
    label ?? "not reported"
}

/// What the event log says of the module once read: its label, then the module's own text in
/// brackets, left out where the module gave none or the label is that text.
public func bluetoothModuleLogLine(_ label: String?, _ text: String) -> String {
    let own = text.trimmingCharacters(in: .whitespacesAndNewlines)
    if let label, !own.isEmpty, own != label { return "Bluetooth module: \(label) (\(own))" }
    return "Bluetooth module: \(bluetoothModuleShown(label))"
}

/// A module image once chosen: its name, its size and its CRC-32 in eight hex digits, to check
/// against the CRC the image's source gives.
public func moduleImageLine(_ name: String, size: Int, crc32: UInt32) -> String {
    let hex = String(format: "%08x", crc32)
    return "\(name), \(byteCount(UInt64(size))), CRC-32 \(hex)"
}

/// The line of an image's bytes, with the library's CRC-32 of them (`if820Crc32`, C ABI 47).
public func moduleImageLine(_ name: String, _ image: Data) -> String {
    moduleImageLine(name, size: image.count, crc32: if820Crc32(image))
}

/// Why a module may not be updated, as the card shows it: the library's words (`if820Unsupported`),
/// ending ": update the firmware first" where a firmware update would allow it
/// (`if820UnsupportedReason`, C ABI 47: not LogAndStream, or LogAndStream too old).
public func moduleRefusalLine(_ why: String, _ reason: If820Unsupported) -> String {
    reason == .notLogAndStream || reason == .firmwareTooOld ? "\(why): update the firmware first" : why
}
