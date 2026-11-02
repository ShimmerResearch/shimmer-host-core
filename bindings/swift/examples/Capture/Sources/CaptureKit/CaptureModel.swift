// Shimmer Capture's state and commands (bindings/CAPTURE.md), with no UI: the devices found and
// connected, their figures, the Reception chart's points and the event log. The window shows it
// and sends it commands; the no-hardware check drives it the same way.

import Combine
import Foundation
import ShimmerLogAndStream

@MainActor
public final class CaptureModel: ObservableObject {
    /// Devices to connect: from a BLE scan, the serial ports, and the recorded sensor.
    @Published public private(set) var found: [Target] = [.recorded]
    @Published public private(set) var sessions: [DeviceSession] = []
    @Published public var selection: DeviceSession.ID?
    @Published public private(set) var figures: [DeviceSession.ID: DeviceFigures] = [:]
    @Published public private(set) var reception: [DeviceSession.ID: [ReceptionPoint]] = [:]
    @Published public private(set) var log: [LogEntry] = []
    @Published public private(set) var scanning = false
    @Published public private(set) var findStatus = "Scan for BLE, or list the serial ports of paired devices."
    /// Where recordings go.
    @Published public var recordingFolder: URL

    public static let samplingRates: [Double] = [51.2, 102.4, 128, 204.8, 256, 512, 1024]
    public static let dataRateSeconds = [5, 10, 30]
    /// The Reception chart's length: ten minutes at a point a second.
    public static let receptionPoints = 600

    private let epoch = monotonicSeconds()
    private var timers: [Timer] = []

    public init(recordingFolder: URL? = nil) {
        self.recordingFolder = recordingFolder ?? Self.defaultFolder()
        let info = ProcessInfo.processInfo
        say(.info, "\(info.operatingSystemVersionString), shimmer-logandstream \(libraryVersion()) (ABI \(libraryAbiVersion()))")
        timers = [
            Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { [weak self] _ in
                Task { @MainActor in self?.refresh() }
            },
            Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
                Task { @MainActor in self?.endWindows() }
            },
        ]
        #if os(macOS)
            listClassic()
        #endif
    }

    /// Shimmer Capture in the user's (or, on iOS, the app's) Documents folder.
    nonisolated public static func defaultFolder() -> URL {
        let documents = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first
            ?? FileManager.default.temporaryDirectory
        return documents.appendingPathComponent("Shimmer Capture", isDirectory: true)
    }

    public var selected: DeviceSession? { sessions.first { $0.id == selection } }

    // MARK: Finding devices

    public func scanBle() async {
        guard !scanning else { return }
        scanning = true
        findStatus = "Scanning for BLE for 8 s..."
        defer { scanning = false }
        do {
            let ble = try await CaptureKit.scanBle(seconds: 8)
            found = found.filter { $0.transport != .ble } + ble
            findStatus = "BLE: \(ble.count) Shimmer(s) found."
        } catch {
            findStatus = "BLE scan failed: \(error)"
            say(.error, "BLE scan failed: \(error)")
        }
    }

    #if os(macOS)
        public func listClassic() {
            let ports = classicPorts()
            found = found.filter { $0.transport != .classic } + ports
            findStatus = "Classic: \(ports.count) paired port(s). Pair a device in System Settings first."
        }
    #endif

    // MARK: Devices

    /// Connects a device found; it gets a row of its own, and is chosen. A device is connected once
    /// (bindings/CAPTURE.md): one already connected, or connecting, is only chosen, since a second
    /// link to it would put two protocols on one device; one whose session ended is connected again
    /// in its row's place.
    @discardableResult
    public func connect(_ target: Target) -> DeviceSession {
        refresh()
        if let live = sessions.first(where: { $0.target.id == target.id && figures[$0.id]?.ended == false }) {
            selection = live.id
            append(LogEntry(device: target.name, level: .info, text: "already connected"))
            return live
        }
        drop { $0.target.id == target.id }
        let session = DeviceSession(target: target, epoch: epoch)
        session.onLog = { [weak self] entry in Task { @MainActor in self?.append(entry) } }
        sessions.append(session)
        selection = session.id
        Task {
            do {
                try await session.connect()
            } catch {
                self.say(.error, "\(target.name): did not connect: \(error)")
            }
            self.refresh()
        }
        refresh()
        return session
    }

    public func disconnect(_ session: DeviceSession) {
        Task {
            await session.disconnect()
            self.refresh()
        }
    }

    public func startAll() {
        for s in sessions where figures[s.id]?.ready == true { s.startStreaming() }
    }

    public func stopAll() {
        for s in sessions where figures[s.id]?.streaming == true { s.stopStreaming() }
    }

    public func disconnectAll() {
        for s in sessions where figures[s.id]?.ended == false { disconnect(s) }
    }

    /// Drops the rows of devices no longer connected.
    public func removeEnded() {
        drop { figures[$0.id]?.ended ?? false }
    }

    /// Drops the rows `which` picks, with their figures and Reception points.
    private func drop(where which: (DeviceSession) -> Bool) {
        sessions.removeAll(where: which)
        let live = Set(sessions.map(\.id))
        figures = figures.filter { live.contains($0.key) }
        reception = reception.filter { live.contains($0.key) }
        if let selection, !live.contains(selection) { self.selection = sessions.first?.id }
    }

    public func startRecording(_ session: DeviceSession) {
        do {
            try session.startRecording(folder: recordingFolder)
        } catch {
            say(.error, "\(session.target.name): cannot record: \(error)")
        }
        refresh()
    }

    // MARK: The log

    public func logText(minimum: LogEntry.Level = .info) -> String {
        log.filter { $0.level >= minimum }.map(\.line).joined(separator: "\n") + "\n"
    }

    /// The devices' figures, the platform and the library's version, for a bug report.
    public func summary() -> String {
        var lines = ["Shimmer Capture (Swift), \(ProcessInfo.processInfo.operatingSystemVersionString), "
            + "shimmer-logandstream \(libraryVersion()) (ABI \(libraryAbiVersion()))"]
        for s in sessions {
            guard let f = figures[s.id] else { continue }
            lines.append(
                "\(f.name): \(f.link), \(f.state.map { "\($0)".uppercased() } ?? "-"), \(formatted(f.rateHz, 1)) Hz; "
                    + "\(f.samples) samples, \(f.missing) missing, reception \(formatted(f.reception, 2)) %, "
                    + "PRR \(formatted(f.prr, 1)) %, delay \(formatted(f.delayMs, 0))/\(formatted(f.worstDelayMs, 0)) ms, "
                    + "battery \(formatted(f.battery, 0)) %, link lost \(f.linkLost), errors \(f.errors)"
                    + (f.dataRate.map { ", data rate \($0)" } ?? "") + (f.hardware.map { "; \($0)" } ?? ""))
        }
        return lines.joined(separator: "\n")
    }

    public func say(_ level: LogEntry.Level, _ text: String) {
        append(LogEntry(device: "", level: level, text: text))
    }

    private func append(_ entry: LogEntry) {
        log.append(entry)
        if log.count > 5000 { log.removeFirst(log.count - 5000) }
    }

    // MARK: Refreshing

    public func refresh() {
        var out: [DeviceSession.ID: DeviceFigures] = [:]
        for s in sessions { out[s.id] = s.figures() }
        figures = out
    }

    private func endWindows() {
        for s in sessions where figures[s.id]?.connected == true {
            var points = reception[s.id] ?? []
            var point = s.endWindow()
            point.at = monotonicSeconds() - epoch
            points.append(point)
            if points.count > Self.receptionPoints { points.removeFirst(points.count - Self.receptionPoints) }
            reception[s.id] = points
        }
    }
}
