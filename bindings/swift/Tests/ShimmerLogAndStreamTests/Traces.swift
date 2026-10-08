import Foundation
import ShimmerLogAndStream

/// The conformance traces (conformance/README.md) and their format.
enum Traces {
    static let header = "shimmer-logandstream-trace\t1"

    /// conformance/traces, found from this file, or SHIMMER_TRACES.
    static var directory: URL {
        if let dir = ProcessInfo.processInfo.environment["SHIMMER_TRACES"] {
            return URL(fileURLWithPath: dir)
        }
        // bindings/swift/Tests/ShimmerLogAndStreamTests/Traces.swift, five levels below the root.
        var root = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 {
            root.deleteLastPathComponent()
        }
        return root.appendingPathComponent("conformance").appendingPathComponent("traces")
    }

    static func files() throws -> [URL] {
        try FileManager.default.contentsOfDirectory(at: directory, includingPropertiesForKeys: nil)
            .filter { $0.pathExtension == "trace" }
            .sorted { $0.lastPathComponent < $1.lastPathComponent }
    }

    /// A trace's lines, without the empty one after the last LF.
    static func lines(_ url: URL) throws -> [String] {
        var lines = try String(contentsOf: url, encoding: .utf8)
            .split(separator: "\n", omittingEmptySubsequences: false)
            .map(String.init)
        if lines.last == "" {
            lines.removeLast()
        }
        return lines
    }

    static func fields(_ line: String) -> [String] {
        line.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
    }

    static func hex(_ bytes: [UInt8]) -> String {
        bytes.map { byte in
            let digits = String(byte, radix: 16)
            return digits.count == 1 ? "0" + digits : digits
        }.joined()
    }

    static func unhex(_ text: String) -> [UInt8] {
        let digits = Array(text.utf8)
        return stride(from: 0, to: digits.count - 1, by: 2).map { i in
            UInt8(String(decoding: digits[i...i + 1], as: UTF8.self), radix: 16)!
        }
    }

    /// One double as the 16 hex digits of its IEEE bits.
    static func bits(_ value: Double) -> String {
        let digits = String(value.bitPattern, radix: 16)
        return String(repeating: "0", count: 16 - digits.count) + digits
    }

    static func bits(_ values: [Double]) -> String {
        values.map { bits($0) }.joined(separator: " ")
    }

    /// A call's output in the trace's form: writes, events, the next deadline.
    static func lines(_ out: Output, _ p: LogAndStreamProtocol) -> [String] {
        var lines = out.writes.map { "write\t" + hex($0) }
        for event in out.events {
            switch event {
            case .stateChanged(let state):
                lines.append("event\tstate\t\(state)")
            case .initialised(let text):
                lines.append("event\tinitialised\t" + text)
                for c in p.channels {
                    lines.append("channel\t\(c.format == .calibrated ? "CAL" : "UNCAL")\t\(c.units)\t\(c.name)")
                }
            case .sample(let values, let packet):
                lines.append("event\tsample\t\(hex(packet))\t\(bits(values))")
            case .dataRateProgress(let rate):
                lines.append("event\trateprogress\t" + bits(rate.values))
            case .dataRateResult(let rate, let message):
                lines.append("event\trateresult\t\(bits(rate.values))\t\(message)")
            case .error(let text):
                lines.append("event\terror\t" + text)
            case .discarded(let text):
                lines.append("event\tdiscarded\t" + text)
            case .linkLost(let text):
                lines.append("event\tlinklost\t" + text)
            }
        }
        lines.append("deadline\t" + (p.nextDeadline.map { String($0) } ?? "none"))
        return lines
    }
}
