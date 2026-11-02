// The event log: what each device reported and what the app did, with the time and the device.

import Foundation

public struct LogEntry: Identifiable, Sendable {
    public enum Level: Int, Sendable, Comparable {
        case info = 0
        case warning = 1
        case error = 2

        public static func < (a: Level, b: Level) -> Bool { a.rawValue < b.rawValue }
    }

    public let id = UUID()
    public var time: Date
    /// The device's name; empty for the app's own.
    public var device: String
    public var level: Level
    public var text: String

    public init(time: Date = Date(), device: String, level: Level, text: String) {
        self.time = time
        self.device = device
        self.level = level
        self.text = text
    }

    /// `hh:mm:ss.mmm  device  text`, as saved.
    public var line: String {
        let clock = DateFormatter()
        clock.dateFormat = "HH:mm:ss.SSS"
        let mark = level == .error ? "ERROR " : level == .warning ? "WARN  " : ""
        return "\(clock.string(from: time))  \(device.isEmpty ? "-" : device)  \(mark)\(text)"
    }
}
