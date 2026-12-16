// A recording, as shimmer-capture-web writes it (bindings/CAPTURE.md), the same in every app: a CSV
// file per device and recording, named for the platform, the MAC and the local time; a row of names
// (HostTime_ms, TIMESTAMP, then every channel the library decodes, each _CAL or _RAW, in its order),
// a row of units, then a row per sample; RFC 4180 cells, CRLF.

import Foundation
import ShimmerHostCore
import ShimmerLogAndStream

/// A value as the CSV writes it, as JavaScript writes a number (Number.prototype.toString): the
/// shortest digits that read back to the same double, plainly from 1e-7 up to 1e21 and with an
/// exponent outside (`1e-7`, `1.5e+21`), a whole number with no decimal point; NaN as `NaN` and
/// infinities as `Infinity` and `-Infinity`.
public func csvNumber(_ value: Double) -> String {
    if value.isNaN { return "NaN" }
    if value.isInfinite { return value < 0 ? "-Infinity" : "Infinity" }
    if value == value.rounded(), abs(value) < 1e15 { return String(Int64(value)) }
    // Swift's description has the same shortest digits; only where the point goes and when an
    // exponent is written differ (`1.5e-05`). n: where the point goes, counted from the first digit.
    let parts = "\(abs(value))".split(separator: "e")
    let mantissa = parts[0].split(separator: ".", omittingEmptySubsequences: false)
    let whole = String(mantissa[0])
    let all = whole + (mantissa.count > 1 ? String(mantissa[1]) : "")
    var digits = String(all.drop(while: { $0 == "0" }))
    let n = whole.count + (parts.count > 1 ? Int(parts[1])! : 0) - (all.count - digits.count)
    while digits.last == "0" { digits.removeLast() }
    let k = digits.count
    let sign = value < 0 ? "-" : ""
    if k <= n, n <= 21 { return sign + digits + String(repeating: "0", count: n - k) }
    if 0 < n, n <= 21 { return sign + String(digits.prefix(n)) + "." + String(digits.dropFirst(n)) }
    if -6 < n, n <= 0 { return sign + "0." + String(repeating: "0", count: -n) + digits }
    let point = k > 1 ? "." + String(digits.dropFirst()) : ""
    let exponent = (n > 0 ? "e+" : "e-") + String(abs(n - 1))
    return sign + String(digits.prefix(1)) + point + exponent
}

/// A cell as RFC 4180 has it: runs of white space made one space, then quoted, its quotes doubled,
/// if it holds a comma or a quote.
public func csvCell(_ text: String) -> String {
    let one = text.split(whereSeparator: \.isWhitespace).joined(separator: " ")
    return one.contains(where: { $0 == "," || $0 == "\"" })
        ? "\"" + one.replacingOccurrences(of: "\"", with: "\"\"") + "\"" : one
}

/// `Shimmer3R_2F31_20261103_142501.csv`: the platform (`Shimmer3R`, `Shimmer3`), the MAC's last four
/// hex digits in upper case (`0000` for none), and when the recording started, in local time.
public func recordingFileName(
    platform: String, macAddress: String?, started: Date, timeZone: TimeZone = .current
) -> String {
    let hex = (macAddress ?? "").filter(\.isHexDigit).uppercased()
    let stamp = DateFormatter()
    stamp.locale = Locale(identifier: "en_US_POSIX")
    stamp.timeZone = timeZone
    stamp.dateFormat = "yyyyMMdd_HHmmss"
    return "\(platform)_\(hex.isEmpty ? "0000" : String(hex.suffix(4)))_\(stamp.string(from: started)).csv"
}

/// `<prefix>-<device>-<yyyy-mm-ddThh-mm-ss>.<extension>`, for the app's other files (a factory test's
/// report, a clock drift): anything in the name but letters, digits, `-` and `_` made `_`; in UTC.
public func deviceFileName(_ prefix: String, device: String, started: Date, extension ext: String) -> String {
    let safe = String(device.map { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_") ? $0 : "_" })
    let stamp = DateFormatter()
    stamp.locale = Locale(identifier: "en_US_POSIX")
    stamp.timeZone = TimeZone(identifier: "UTC")
    stamp.dateFormat = "yyyy-MM-dd'T'HH-mm-ss"
    return "\(prefix)-\(safe)-\(stamp.string(from: started)).\(ext)"
}

/// The columns: the raw device timestamp leads as TIMESTAMP, then every other channel once per format.
func recordingColumns(_ channels: [Channel]) -> (ticks: Int?, columns: [(index: Int, header: String, units: String)]) {
    let ticks = channels.firstIndex { $0.name == "Timestamp" && $0.format == .raw }
    var seen = Set<String>()
    var columns: [(index: Int, header: String, units: String)] = []
    for (i, c) in channels.enumerated() where i != ticks {
        let header = c.name + (c.format == .calibrated ? "_CAL" : "_RAW")
        if seen.insert(header).inserted { columns.append((i, header, c.units)) }
    }
    return (ticks, columns)
}

final class Recording {
    let url: URL
    private(set) var rows = 0
    private let handle: FileHandle
    private let ticks: Int?
    private let columns: [Int]
    private var pending = ""

    init(folder: URL, platform: String, macAddress: String?, channels: [Channel], started: Date = Date()) throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        url = folder.appendingPathComponent(recordingFileName(platform: platform, macAddress: macAddress, started: started))
        guard FileManager.default.createFile(atPath: url.path, contents: nil) else {
            throw LinkError("cannot create \(url.path)")
        }
        handle = try FileHandle(forWritingTo: url)
        let (ticks, columns) = recordingColumns(channels)
        self.ticks = ticks
        self.columns = columns.map(\.index)
        pending = (["HostTime_ms", "TIMESTAMP"] + columns.map(\.header)).map(csvCell).joined(separator: ",") + "\r\n"
            + (["ms", "ticks"] + columns.map(\.units)).map(csvCell).joined(separator: ",") + "\r\n"
    }

    /// One sample: when this host received it (ms since the Unix epoch, written whole), the device's
    /// ticks, the values.
    func append(_ values: [Double], hostMs: Double) {
        let cells = [csvNumber(hostMs.rounded()), ticks.map { csvNumber(values[$0]) } ?? ""] + columns.map { csvNumber(values[$0]) }
        pending += cells.joined(separator: ",") + "\r\n"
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
