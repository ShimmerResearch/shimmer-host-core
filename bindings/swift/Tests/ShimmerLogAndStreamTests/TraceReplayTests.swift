// Every conformance trace (conformance/traces; see conformance/README.md) replayed through the
// Swift binding: each call made through LogAndStreamProtocol, or for an SD trace through
// SdDataFile, and what it produced written back in the trace's form, must be the trace's lines
// exactly. Values are compared as their IEEE bits.

import Foundation
import ShimmerLogAndStream
import Testing

/// The checkout: this file is bindings/swift/Tests/ShimmerLogAndStreamTests/TraceReplayTests.swift.
let repository = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    .deletingLastPathComponent().deletingLastPathComponent()
let traces = repository.appendingPathComponent("conformance/traces")
let header = "shimmer-logandstream-trace\t1"
let sdHeader = "shimmer-logandstream-sd-trace\t1"

func traceNames() -> [String] {
    let names = (try? FileManager.default.contentsOfDirectory(atPath: traces.path)) ?? []
    return names.filter { $0.hasSuffix(".trace") }.sorted()
}

/// A trace's lines; the file ends with a newline.
func lines(of trace: String) throws -> [String] {
    try String(contentsOf: traces.appendingPathComponent(trace), encoding: .utf8)
        .split(separator: "\n").map(String.init)
}

@Test(arguments: traceNames())
func replaysIdentically(_ trace: String) throws {
    let lines = try lines(of: trace)
    if lines[0] == sdHeader {
        try replaySdDataFile(lines)
        return
    }
    try #require(lines[0] == header)
    let p = LogAndStreamProtocol()
    var i = 1
    while i < lines.count {
        let fields = lines[i].split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        try #require(fields[0] == "call", "line \(i + 1)")
        let args = fields.count > 4 ? Array(fields[4...]) : [""]
        let got: [String]
        if fields[1] == "macaddress" {
            // A query: its answer comes first, then the deadline.
            got = [
                "macaddress\t\(p.macAddress ?? "none")",
                p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone",
            ]
        } else if fields[1] == "sdbackuppath" {
            got = [
                "sdbackuppath\t\(p.sdBackupPath(args.count > 1 ? args[1] : "", importStamp: args[0]))",
                p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone",
            ]
        } else if fields[1] == "names" {
            let line = p.names.map { r in
                "names\t\(r.valid ? 1 : 0)\t\(r.names.btClassic)\t\(r.names.ble)\t\(r.names.usbProduct)\t\(r.names.usbManufacturer)"
            }
            got = [line ?? "names\tnone", p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
        } else if fields[1] == "namecheck" {
            let field = NameField(rawValue: UInt32(args[0])!)!
            let text = args.count > 1 ? args[1] : ""
            got = [
                "namecheck\t\(p.nameLimit(field))\t\(p.nameProblem(field, text) ?? "none")\t\(p.namePreview(field, text))\t\(p.stockName(field))",
                p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone",
            ]
        } else if fields[1] == "calibrations" {
            got = p.calibrations.map { c in
                let values = c.inForce.values + c.defaults.values + [c.own ? 1 : 0, Double(c.source.rawValue), c.calibratedAtMs]
                return "calibration\t\(c.sensorId)\t\(c.range)\t\(c.sensor)\t\(c.rangeLabel)\t"
                    + values.map(bits).joined(separator: " ")
            } + [p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
        } else {
            got = traceLines(try call(p, fields[1], UInt64(fields[2])!, UInt64(fields[3])!, args), p)
        }
        let end = nextCall(lines, after: i)
        try #require(got == Array(lines[i + 1..<end]), "the output of the call on line \(i + 1)")
        i = end
    }
}

@Test func thereAreTraces() {
    let names = traceNames()
    #expect(names.count >= 20)
    #expect(names.filter { $0.hasPrefix("sd_") }.count >= 7)
}

func call(_ p: LogAndStreamProtocol, _ op: String, _ m: UInt64, _ w: UInt64, _ args: [String]) throws -> Output {
    let arg = args[0]
    switch op {
    case "connect": return try p.connect(monotonicMs: m, wallMs: w)
    case "receive": return try p.receive(bytes(hex: arg), monotonicMs: m, wallMs: w)
    case "tick": return try p.tick(monotonicMs: m, wallMs: w)
    case "start": return try p.startStreaming(monotonicMs: m, wallMs: w)
    case "stop": return try p.stopStreaming(monotonicMs: m, wallMs: w)
    case "ratetest": return try p.startDataRateTest(durationMs: UInt32(arg)!, monotonicMs: m, wallMs: w)
    case "samplingrate": return try p.setSamplingRate(double(bits: arg), monotonicMs: m, wallMs: w)
    case "writeconfig": return try p.writeConfiguration(bytes(hex: arg), monotonicMs: m, wallMs: w)
    case "writeexg": return try p.writeExgRegisters(bytes(hex: arg), monotonicMs: m, wallMs: w)
    case "writecalibration":
        // The sensor ID, the range, then 15 values as their IEEE bits: offset, sensitivity, alignment.
        let v = args[2].split(separator: " ").map { double(bits: String($0)) }
        return try p.writeCalibration(
            sensorId: UInt32(args[0])!, range: UInt32(args[1])!, offset: Array(v[0..<3]),
            sensitivity: Array(v[3..<6]), alignment: Array(v[6..<15]), monotonicMs: m, wallMs: w)
    case "readclock": return try p.readRealTimeClock(monotonicMs: m, wallMs: w)
    case "setclock": return try p.setRealTimeClock(monotonicMs: m, wallMs: w)
    case "startlogging": return try p.startLogging(monotonicMs: m, wallMs: w)
    case "stoplogging": return try p.stopLogging(monotonicMs: m, wallMs: w)
    case "factorytest": return try p.startFactoryTest(suite: UInt32(arg)!, monotonicMs: m, wallMs: w)
    case "readbtversion": return try p.readBluetoothModuleVersion(monotonicMs: m, wallMs: w)
    case "toggleled": return try p.toggleLed(monotonicMs: m, wallMs: w)
    case "updatesdlogconfig": return try p.updateSdLogConfig(monotonicMs: m, wallMs: w)
    case "sdfreespace": return try p.sdFreeSpace(monotonicMs: m, wallMs: w)
    case "sdlist": return try p.sdListDirectory(args[1], start: UInt16(arg)!, monotonicMs: m, wallMs: w)
    case "sdinfo": return try p.sdFileInfo(arg, monotonicMs: m, wallMs: w)
    case "sddelete": return try p.sdDelete(arg, monotonicMs: m, wallMs: w)
    case "sddownload": return try p.sdDownload(args[1], offset: UInt64(arg)!, monotonicMs: m, wallMs: w)
    case "sdabort": return try p.sdAbort(monotonicMs: m, wallMs: w)
    case "readnames": return try p.readNames(monotonicMs: m, wallMs: w)
    case "writenames":
        let names = Names(btClassic: args[0], ble: args[1], usbProduct: args[2], usbManufacturer: args[3])
        return try p.writeNames(names, monotonicMs: m, wallMs: w)
    case "restorestocknames": return try p.restoreStockNames(monotonicMs: m, wallMs: w)
    case "rebootondisconnect": return try p.setRebootOnDisconnect(arg == "1", monotonicMs: m, wallMs: w)
    case "readbattery": return try p.readBattery(monotonicMs: m, wallMs: w)
    case "readstatus": return try p.readStatus(monotonicMs: m, wallMs: w)
    case "linklost": return try p.linkLost(reason: arg, monotonicMs: m, wallMs: w)
    default: throw TraceError.unknownCall(op)
    }
}

enum TraceError: Error {
    case unknownCall(String)
}

/// An SD trace through SdDataFile. An ERROR is thrown as SdDataFileError, and written back as the
/// trace's error line.
func replaySdDataFile(_ lines: [String]) throws {
    let f = SdDataFile()
    var i = 1
    while i < lines.count {
        let fields = lines[i].split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        try #require(fields[0] == "call", "line \(i + 1)")
        var got: [String]
        do {
            let events = fields[1] == "receive" ? try f.receive(bytes(hex: fields[2])) : try f.finish()
            got = eventLines(events, f.channels)
        } catch let error as SdDataFileError {
            got = eventLines(error.eventsBefore, f.channels) + ["event\terror\t\(error.message)"]
        }
        got.append("records\t\(f.records)\t\(f.droppedRecords)")
        let end = nextCall(lines, after: i)
        try #require(got == Array(lines[i + 1..<end]), "the output of the call on line \(i + 1)")
        i = end
    }
}

/// A call's output in the trace's form: writes, events, the next deadline.
func traceLines(_ out: Output, _ p: LogAndStreamProtocol) -> [String] {
    var lines = out.writes.map { "write\t\(hex($0))" }
    lines += eventLines(out.events, p.channels)
    lines.append(p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone")
    return lines
}

/// Events in the trace's form; INITIALISED is followed by the channel list.
func eventLines(_ events: [Event], _ channels: [Channel]) -> [String] {
    var lines: [String] = []
    for e in events {
        let values = e.values.map(bits).joined(separator: " ")
        let message = e.message ?? ""
        switch e.type {
        case .stateChanged:
            lines.append("event\tstate\t\(stateName(e.state!))")
        case .initialised:
            lines.append("event\tinitialised\t\(message)")
            for c in channels {
                lines.append("channel\t\(c.format == .calibrated ? "CAL" : "UNCAL")\t\(c.units)\t\(c.name)")
            }
        case .sample: lines.append("event\tsample\t\(hex(e.packet!))\t\(values)")
        case .dataRateProgress: lines.append("event\trateprogress\t\(values)")
        case .dataRateResult: lines.append("event\trateresult\t\(values)\t\(message)")
        case .configurationResult: lines.append("event\tconfigresult\t\(values)\t\(message)")
        case .battery: lines.append("event\tbattery\t\(values)\t\(message)")
        case .status: lines.append("event\tstatus\t\(values)\t\(message)")
        case .realTimeClock: lines.append("event\tclock\t\(values)")
        case .loggingResult: lines.append("event\tloggingresult\t\(values)\t\(message)")
        case .factoryTestResult: lines.append("event\tfactorytest\t\(values)\t\(hex(Data(message.utf8)))")
        case .commandResult: lines.append("event\tcommandresult\t\(values)\t\(message)")
        case .sdResult:
            // From the typed result, so that its reading of the values is checked too.
            let r = e.sd!
            lines.append("event\tsdresult\t\(r.values.map(bits).joined(separator: " "))\t\(r.message)")
            for entry in r.entries {
                lines.append("sdentry\t\(entry.values.map(bits).joined(separator: " "))\t\(entry.name)")
            }
        case .namesResult:
            let n = e.names!
            let values: [Double] = [n.complete ? 1 : 0, Double(n.command), n.valid.map { $0 ? 1 : 0 } ?? -1]
            lines.append("event\tnamesresult\t\(values.map(bits).joined(separator: " "))\t\(n.message)")
        case .sdData: lines.append("event\tsddata\t\(bits(Double(e.sdOffset!)))\t\(hex(e.packet!))")
        case .error: lines.append("event\terror\t\(message)")
        case .discarded: lines.append("event\tdiscarded\t\(message)")
        case .linkLost: lines.append("event\tlinklost\t\(message)")
        }
    }
    return lines
}

/// A state as the trace names it: `factoryTesting` is FACTORY_TESTING.
func stateName(_ state: State) -> String {
    String(describing: state).reduce(into: "") { name, c in
        if c.isUppercase { name += "_" }
        name += c.uppercased()
    }
}

/// Where the next call's line is: the end of what the call on line `i` produced.
func nextCall(_ lines: [String], after i: Int) -> Int {
    var end = i + 1
    while end < lines.count && !lines[end].hasPrefix("call\t") {
        end += 1
    }
    return end
}

let hexDigits = Array("0123456789abcdef")

func hex(_ data: Data) -> String {
    var s = ""
    s.reserveCapacity(data.count * 2)
    for b in data {
        s.append(hexDigits[Int(b >> 4)])
        s.append(hexDigits[Int(b & 0x0f)])
    }
    return s
}

func bytes(hex: String) -> Data {
    let digits = Array(hex.utf8)
    var data = Data(capacity: digits.count / 2)
    for i in stride(from: 0, to: digits.count, by: 2) {
        data.append(UInt8(String(decoding: digits[i..<i + 2], as: UTF8.self), radix: 16)!)
    }
    return data
}

func bits(_ value: Double) -> String {
    let s = String(value.bitPattern, radix: 16)
    return String(repeating: "0", count: 16 - s.count) + s
}

func double(bits: String) -> Double {
    Double(bitPattern: UInt64(bits, radix: 16)!)
}
