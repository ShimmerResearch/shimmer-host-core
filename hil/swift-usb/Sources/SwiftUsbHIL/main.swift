import Darwin
import Foundation
import ShimmerLogAndStream

struct CheckError: Error, CustomStringConvertible {
    let description: String
    init(_ description: String) { self.description = description }
}

final class UsbBench {
    let protocol_ = DockProtocol()
    private let fd: Int32
    private(set) var events: [Event] = []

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

    deinit { Darwin.close(fd) }

    func apply(_ output: Output) throws {
        for data in output.writes {
            try data.withUnsafeBytes { raw in
                guard let base = raw.baseAddress else { return }
                var offset = 0
                while offset < data.count {
                    let n = Darwin.write(fd, base.advanced(by: offset), data.count - offset)
                    guard n > 0 else { throw CheckError("USB write failed: \(String(cString: strerror(errno)))") }
                    offset += n
                }
            }
        }
        events += output.events
        if let error = output.events.first(where: { $0.type == .error }) {
            throw CheckError(error.message ?? "dock protocol error")
        }
    }

    func runUntil(_ done: () throws -> Bool, seconds: Double = 15) throws {
        let end = Date().addingTimeInterval(seconds)
        var buffer = [UInt8](repeating: 0, count: 4096)
        while try !done() {
            guard Date() < end else { throw CheckError("USB response timed out") }
            let n = Darwin.read(fd, &buffer, buffer.count)
            if n > 0 { try apply(protocol_.receive(Data(buffer.prefix(n)))) }
            else if n < 0 && errno != EAGAIN { throw CheckError("USB read failed: \(String(cString: strerror(errno)))") }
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

    static func differences(_ a: Data, _ b: Data) -> [Int] {
        guard a.count == b.count else { return [-1] }
        let aa = [UInt8](a), bb = [UInt8](b)
        return aa.indices.filter { i in ((aa[i] ^ bb[i]) & (i == 230 ? 0xFE : 0xFF)) != 0 }
    }

    func verify(_ expected: Data, value: Int64) throws {
        guard Self.differences(expected, protocol_.configuration).isEmpty else { throw CheckError("configuration read-back differs") }
        guard let config = protocol_.editConfiguration(), try config.get("rtc_error_leds") == value else {
            throw CheckError("RTC error LED setting differs")
        }
    }
}

do {
    let args = CommandLine.arguments
    guard args.count == 2 || (args.count == 3 && args[2] == "--write") else {
        throw CheckError("Usage: swift-usb <USB serial port> [--write]")
    }
    let bench = try UsbBench(port: args[1])
    try bench.connect()
    print("READY: configuration \(bench.protocol_.configuration.count) bytes")
    try bench.request(.readBattery) { try bench.protocol_.readBattery() }
    try bench.request(.readRealTimeClock) { try bench.protocol_.readRealTimeClock() }
    try bench.request(.readBluetoothModuleVersion) { try bench.protocol_.readBluetoothModuleVersion() }
    try bench.request(.readConfiguration) { try bench.protocol_.readConfiguration() }
    print("USB reads passed")
    if args.count == 3 {
        let original = bench.protocol_.configuration
        guard let config = bench.protocol_.editConfiguration() else { throw CheckError("no editable configuration") }
        let old = try config.get("rtc_error_leds")
        guard old == 0 || old == 1 else { throw CheckError("unexpected RTC error LED setting") }
        try config.set("rtc_error_leds", to: 1 - old)
        let edited = config.bytes
        guard UsbBench.differences(original, edited).count == 1 else { throw CheckError("edit changed more than one byte") }
        var writeFailure: Error?
        do {
            try bench.request(.writeConfiguration) { try bench.protocol_.writeConfiguration(edited) }
            try bench.verify(edited, value: 1 - old)
            print("Temporary setting read back")
        } catch { writeFailure = error }
        try bench.request(.writeConfiguration) { try bench.protocol_.writeConfiguration(original) }
        try bench.verify(original, value: old)
        print("Original setting restored")
        try bench.request(.readConfiguration) { try bench.protocol_.readConfiguration() }
        try bench.verify(original, value: old)
        print("Fresh configuration read verified")
        if let writeFailure { throw writeFailure }
    }
} catch {
    fputs("FAIL: \(error)\n", stderr)
    exit(1)
}
