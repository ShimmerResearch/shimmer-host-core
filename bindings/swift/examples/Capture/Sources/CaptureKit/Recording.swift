// A recording: a CSV file per device and recording, as bindings/CAPTURE.md says, the same in every
// app. Every channel the library decodes, calibrated and raw, in its order: a row of names, a row
// of formats (CAL or RAW), a row of units, then a row per sample.

import Foundation
import ShimmerLogAndStream

/// A value as the CSV writes it: the shortest text that reads back to the same double, a whole
/// number with no decimal point, NaN as `NaN` and infinities as `Infinity` and `-Infinity`, as
/// JavaScript writes a number.
public func csvNumber(_ value: Double) -> String {
    if value.isNaN { return "NaN" }
    if value.isInfinite { return value < 0 ? "-Infinity" : "Infinity" }
    if value == value.rounded(), abs(value) < 1e15 { return String(Int64(value)) }
    return "\(value)"
}

/// `shimmer-<device>-<yyyy-mm-ddThh-mm-ss>.csv`: anything in the name but letters, digits, `-` and
/// `_` made `_`; the time the recording started, in UTC.
public func recordingFileName(device: String, started: Date) -> String {
    let safe = String(device.map { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_") ? $0 : "_" })
    let stamp = DateFormatter()
    stamp.locale = Locale(identifier: "en_US_POSIX")
    stamp.timeZone = TimeZone(identifier: "UTC")
    stamp.dateFormat = "yyyy-MM-dd'T'HH-mm-ss"
    return "shimmer-\(safe)-\(stamp.string(from: started)).csv"
}

final class Recording {
    let url: URL
    private(set) var rows = 0
    private let handle: FileHandle
    private var pending = ""

    init(folder: URL, device: String, channels: [Channel], started: Date = Date()) throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        url = folder.appendingPathComponent(recordingFileName(device: device, started: started))
        guard FileManager.default.createFile(atPath: url.path, contents: nil) else {
            throw LinkError("cannot create \(url.path)")
        }
        handle = try FileHandle(forWritingTo: url)
        pending = [
            channels.map(\.name).joined(separator: ","),
            channels.map { $0.format == .calibrated ? "CAL" : "RAW" }.joined(separator: ","),
            channels.map(\.units).joined(separator: ","),
        ].joined(separator: "\n") + "\n"
    }

    func append(_ values: [Double]) {
        pending += values.map(csvNumber).joined(separator: ",") + "\n"
        rows += 1
        if pending.utf8.count > 64 * 1024 { flush() }
    }

    func close() {
        flush()
        try? handle.close()
    }

    private func flush() {
        handle.write(Data(pending.utf8))
        pending = ""
    }
}
