// The HIL's USB items (hil/SPEC.md) through the Swift binding's DockProtocol, over a macOS serial
// port: usb.reads by default, and usb.config_write only with --write. Writes
// hil/out/<time>-swift/report.json.
//
//     swift run --package-path hil/swift-usb SwiftUsbHIL /dev/cu.usbmodem1 [--write]

import Darwin
import Foundation
import ShimmerHostCore
import ShimmerLogAndStream

setvbuf(stdout, nil, _IOLBF, 0)

struct CheckError: Error, CustomStringConvertible {
    let description: String
    init(_ description: String) { self.description = description }
}

final class UsbBench {
    let protocol_ = DockProtocol()
    private let fd: Int32
    private(set) var events: [Event] = []
    /// The library's INITIALISED text: the hardware and the firmware.
    private(set) var identity: String?
    /// Why the link was lost, once it was.
    private(set) var lost: String?

    init(port: String) throws {
        fd = Darwin.open(port, O_RDWR | O_NOCTTY | O_NONBLOCK)
        guard fd >= 0 else { throw CheckError("cannot open USB serial port: \(String(cString: strerror(errno)))") }
        var settings = termios()
        guard tcgetattr(fd, &settings) == 0 else { throw CheckError("tcgetattr failed") }
        cfmakeraw(&settings)
        guard cfsetspeed(&settings, speed_t(B115200)) == 0,
            tcsetattr(fd, TCSANOW, &settings) == 0
        else { throw CheckError("setting USB serial port to 115200 failed") }
    }

    private var closed = false

    /// Closes the port; a new link to the same port opens only after this one is closed.
    func close() {
        guard !closed else { return }
        closed = true
        Darwin.close(fd)
    }

    deinit { close() }

    private func linkLost(_ why: String) -> CheckError {
        lost = why
        return CheckError("the USB link was lost: \(why)")
    }

    func apply(_ output: Output) throws {
        for data in output.writes {
            try data.withUnsafeBytes { raw in
                guard let base = raw.baseAddress else { return }
                var offset = 0
                while offset < data.count {
                    let n = Darwin.write(fd, base.advanced(by: offset), data.count - offset)
                    guard n > 0 else { throw linkLost("write failed: \(String(cString: strerror(errno)))") }
                    offset += n
                }
            }
        }
        events += output.events
        for e in output.events where e.type == .initialised { identity = e.message }
        if let error = output.events.first(where: { $0.type == .error }) {
            throw CheckError(error.message ?? "dock protocol error")
        }
    }

    func runUntil(_ done: () throws -> Bool, seconds: Double = 15) throws {
        let end = Date().addingTimeInterval(seconds)
        var buffer = [UInt8](repeating: 0, count: 4096)
        while try !done() {
            let n = Darwin.read(fd, &buffer, buffer.count)
            if n > 0 {
                try apply(protocol_.receive(Data(buffer.prefix(n))))
                continue
            }
            // A lost link: a raw, non-blocking port with nothing to read gives EAGAIN, so end of
            // file (0) or another error is the port gone. Fail now, rather than wait out the timeout.
            if n == 0 { throw linkLost("the port closed") }
            if errno != EAGAIN { throw linkLost("read failed: \(String(cString: strerror(errno)))") }
            guard Date() < end else { throw CheckError("no USB response in \(Int(seconds)) s") }
            if let deadline = protocol_.nextDeadline,
                UInt64(clock_gettime_nsec_np(CLOCK_MONOTONIC) / 1_000_000) >= deadline {
                try apply(protocol_.tick())
            }
            if try protocol_.state == .failed { throw CheckError("dock protocol failed") }
            usleep(10_000)
        }
    }

    func connect() throws {
        try apply(protocol_.connect())
        try runUntil({ try protocol_.state == .ready })
    }

    func request(_ kind: DockRequest, _ call: () throws -> Output) throws {
        let before = events.count
        try apply(call())
        try runUntil({ events.dropFirst(before).contains { $0.dock?.request == kind } })
        guard let result = events.dropFirst(before).last(where: { $0.dock?.request == kind })?.dock else {
            throw CheckError("missing \(kind) result")
        }
        print("\(kind): \(result.outcome); \(result.message)")
        guard result.complete else { throw CheckError("\(kind): \(result.message)") }
    }

    /// The bytes that differ, leaving out the bit the firmware owns: hil/SPEC.md, the byte-230
    /// rule. Bytes of another length differ as a whole: [-1].
    static func writableDifferences(_ a: Data, _ b: Data) -> [Int] {
        guard a.count == b.count else { return [-1] }
        let aa = [UInt8](a), bb = [UInt8](b)
        return aa.indices.filter { i in ((aa[i] ^ bb[i]) & (i == 230 ? 0xFE : 0xFF)) != 0 }
    }

    func verify(_ expected: Data, value: Int64) throws {
        let differ = Self.writableDifferences(expected, protocol_.configuration)
        guard differ.isEmpty else { throw CheckError("the read-back differs at byte(s) \(differ)") }
        guard let config = protocol_.editConfiguration() else { throw CheckError("no configuration after the write") }
        let got = try config.get("rtc_error_leds")
        guard got == value else { throw CheckError("rtc_error_leds reads back \(got), not \(value)") }
    }
}

let args = CommandLine.arguments
guard args.count == 2 || (args.count == 3 && args[2] == "--write") else {
    fputs("Usage: SwiftUsbHIL <USB serial port> [--write]\n", stderr)
    exit(2)
}
let port = args[1]
let started = Date()
var results: [[String: Any]] = []
var identity: String?
var platform = ""

func record(_ id: String, _ problems: [String], _ passNote: String) {
    let status = problems.isEmpty ? "pass" : "fail"
    let note = String(("\(port) usb: " + (problems.isEmpty ? passNote : problems.joined(separator: "; "))).prefix(2000))
    print("\(status.uppercased().padding(toLength: 11, withPad: " ", startingAt: 0)) \(id)  \(note)")
    results.append(["id": id, "status": status, "runs": 1, "note": note])
}

// usb.reads: the handshake, then each read.
var reads: [String] = []
var bench: UsbBench?
do {
    let b = try UsbBench(port: port)
    bench = b
    try b.connect()
    identity = b.identity
    platform = b.protocol_.deviceIdentity?.hardwareVersion == 10 ? "shimmer3r" : "shimmer3"
    print("READY: \(identity ?? "?"), configuration \(b.protocol_.configuration.count) bytes")
    try b.request(.readBattery) { try b.protocol_.readBattery() }
    try b.request(.readRealTimeClock) { try b.protocol_.readRealTimeClock() }
    try b.request(.readBluetoothModuleVersion) { try b.protocol_.readBluetoothModuleVersion() }
    try b.request(.readConfiguration) { try b.protocol_.readConfiguration() }
} catch {
    reads.append("\(error)")
}
record("usb.reads", reads, "battery, clock, Bluetooth module and configuration read")

// usb.config_write, only with --write. The write and the restore each report their own failure.
if args.count == 3 {
    var problems: [String] = []
    if !reads.isEmpty || bench == nil {
        problems.append("not run: usb.reads failed, so nothing was written")
    } else if let b = bench {
        bench = writeAndRestore(b, &problems)
    }
    record("usb.config_write", problems, "rtc_error_leds toggled, read back, restored, and read again on a fresh link")
}
bench?.close()

/// Toggles the setting, reads it back, restores it whatever happened, and reads it again on a
/// fresh link. Returns the bench left open.
func writeAndRestore(_ first: UsbBench, _ problems: inout [String]) -> UsbBench {
    var b = first
    let original = b.protocol_.configuration
    guard let config = b.protocol_.editConfiguration() else {
        problems.append("no editable configuration")
        return b
    }
    let old: Int64
    let edited: Data
    do {
        old = try config.get("rtc_error_leds")
        guard old == 0 || old == 1 else {
            problems.append("rtc_error_leds is \(old), not an on/off setting")
            return b
        }
        try config.set("rtc_error_leds", to: 1 - old)
        edited = config.bytes
    } catch {
        problems.append("edit: \(error)")
        return b
    }
    guard UsbBench.writableDifferences(original, edited).count == 1 else {
        problems.append("the edit changed more than one byte")
        return b
    }
    do {
        try b.request(.writeConfiguration) { try b.protocol_.writeConfiguration(edited) }
        try b.verify(edited, value: 1 - old)
        print("Temporary setting read back")
    } catch {
        problems.append("write: \(error)")
    }
    // The restore runs whatever the write did: firmware can store a write whose result is lost.
    do {
        if b.lost != nil {
            b.close()
            b = try UsbBench(port: port)
            try b.connect()
        }
        let restoring = b
        try restoring.request(.writeConfiguration) { try restoring.protocol_.writeConfiguration(original) }
        try restoring.verify(original, value: old)
        print("Original setting restored")
    } catch {
        problems.append("restore: \(error); check the unit's configuration by hand")
    }
    // A fresh link reads what the unit kept.
    do {
        b.close()
        b = try UsbBench(port: port)
        try b.connect()
        try b.verify(original, value: old)
        print("Fresh configuration read verified")
    } catch {
        problems.append("fresh read: \(error)")
    }
    return b
}

// MARK: The report, hil/SPEC.md's format

func git(_ args: String...) -> String? {
    let process = Process()
    process.executableURL = URL(fileURLWithPath: "/usr/bin/git")
    process.arguments = ["-C", repository.path] + args
    let pipe = Pipe()
    process.standardOutput = pipe
    process.standardError = Pipe()
    guard (try? process.run()) != nil else { return nil }
    process.waitUntilExit()
    guard process.terminationStatus == 0 else { return nil }
    return String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
        .trimmingCharacters(in: .whitespacesAndNewlines)
}

let repository = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    .deletingLastPathComponent().deletingLastPathComponent()
let stamp = DateFormatter()
stamp.dateFormat = "yyyyMMdd-HHmmss"
let out = repository.appendingPathComponent("hil/out/\(stamp.string(from: started))-swift")
let iso = ISO8601DateFormatter()
let commit: String
if let head = git("rev-parse", "HEAD"), let status = git("status", "--porcelain", "--untracked-files=no") {
    commit = head + (status.isEmpty ? "" : "+dirty")
} else {
    commit = "unknown"
}
let report: [String: Any] = [
    "schema": "shimmer-host-core-hil-report/1",
    "kind": "automated",
    "binding": "swift",
    "subject": "shimmer-host-core: the Swift binding's DockProtocol over USB",
    "commit": commit,
    "library": ["version": libraryVersion(), "abi": libraryAbiVersion(), "binding": "swift"],
    "os": "macOS \(ProcessInfo.processInfo.operatingSystemVersionString)",
    "bench": "unnamed",
    "operator": "",
    "created": iso.string(from: Date()),
    "duration_s": Int(Date().timeIntervalSince(started).rounded()),
    "units": [["name": port, "platform": platform, "transports": ["usb"], "identity": identity ?? NSNull()] as [String: Any]],
    "results": results.sorted { ($0["id"] as! String) < ($1["id"] as! String) },
]
do {
    try FileManager.default.createDirectory(at: out, withIntermediateDirectories: true)
    let json = try JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys])
    try json.write(to: out.appendingPathComponent("report.json"))
    print("report: \(out.appendingPathComponent("report.json").path)")
} catch {
    fputs("FAIL: the report was not written: \(error)\n", stderr)
    exit(1)
}
exit(results.contains { ($0["status"] as? String) == "fail" } ? 1 : 0)
