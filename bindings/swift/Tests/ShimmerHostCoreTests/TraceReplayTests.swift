// Every conformance trace (conformance/traces; see conformance/README.md) replayed through the
// Swift binding: each call made through LogAndStreamProtocol, or for an SD trace through
// SdDataFile, a module update's through If820Update, a dock's through DockProtocol, a base's
// through SmartDockProtocol (and a DockProtocol on its Shimmer's UART), an SD session's through
// SdSession, a factory report's through FactoryTestReport, a file records trace's through
// FileRecords, a Verisense session's through VerisenseSession, a Verisense DFU's through
// VerisenseDfu, a button mode trace's through Configuration's button mode calls, a reconnect
// trace's through Reconnector and planStreamResume, and a NeuroLynQ Span's through SpanProtocol,
// and what it produced written back in the trace's form, must be the trace's lines exactly. Values
// are compared as their IEEE bits.

import Foundation
import ShimmerHostCore
import ShimmerIf820
import ShimmerLogAndStream
import ShimmerNeuroLynq
import ShimmerSmartDock
import ShimmerVerisense
import Testing

/// The checkout: this file is bindings/swift/Tests/ShimmerHostCoreTests/TraceReplayTests.swift.
let repository = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    .deletingLastPathComponent().deletingLastPathComponent()
let traces = repository.appendingPathComponent("conformance/traces")
let header = "shimmer-host-core-trace\t1"
let sdHeader = "shimmer-host-core-sd-trace\t1"
let if820Header = "shimmer-host-core-if820-trace\t1"
let dockHeader = "shimmer-host-core-dock-trace\t1"
let smartDockHeader = "shimmer-host-core-smart-dock-trace\t1"
let sdSessionHeader = "shimmer-host-core-sd-session-trace\t1"
let factoryReportHeader = "shimmer-host-core-factory-report-trace\t1"
let fileRecordsHeader = "shimmer-host-core-file-records-trace\t1"
let verisenseSessionHeader = "shimmer-host-core-verisense-session-trace\t1"
let verisenseDfuHeader = "shimmer-host-core-verisense-dfu-trace\t1"
let buttonModeHeader = "shimmer-host-core-button-mode-trace\t1"
let reconnectHeader = "shimmer-host-core-reconnect-trace\t1"
let spanHeader = "shimmer-host-core-span-trace\t1"

/// Every trace, as its family's folder and its file name (`logandstream/shimmer3r_session.trace`), in
/// the order of their file names.
func traceNames() -> [String] {
    let families = (try? FileManager.default.contentsOfDirectory(atPath: traces.path)) ?? []
    return families.flatMap { family in
        ((try? FileManager.default.contentsOfDirectory(atPath: traces.appendingPathComponent(family).path)) ?? [])
            .filter { $0.hasSuffix(".trace") }.map { "\(family)/\($0)" }
    }.sorted { fileName($0) < fileName($1) }
}

/// A trace's file name, without its family's folder.
func fileName(_ trace: String) -> String {
    String(trace.split(separator: "/").last ?? Substring(trace))
}

/// A trace by its name alone, from whichever family's folder holds it.
func tracePath(_ name: String) -> String {
    traceNames().first { fileName($0) == "\(name).trace" } ?? "\(name).trace"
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
    if lines[0] == if820Header {
        try replayIf820Update(lines)
        return
    }
    if lines[0] == dockHeader {
        try replayDock(lines)
        return
    }
    if lines[0] == smartDockHeader {
        try replaySmartDock(lines)
        return
    }
    if lines[0] == sdSessionHeader {
        try replaySdSession(lines)
        return
    }
    if lines[0] == factoryReportHeader {
        try replayFactoryReports(lines)
        return
    }
    if lines[0] == fileRecordsHeader {
        try replayFileRecords(lines)
        return
    }
    if lines[0] == verisenseSessionHeader {
        try replayVerisenseSession(lines)
        return
    }
    if lines[0] == verisenseDfuHeader {
        try replayVerisenseDfu(lines)
        return
    }
    if lines[0] == buttonModeHeader {
        try replayButtonMode(lines)
        return
    }
    if lines[0] == reconnectHeader {
        try replayReconnect(lines)
        return
    }
    if lines[0] == spanHeader {
        try replaySpan(lines)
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
        } else if fields[1] == "rewrittenbytes" {
            let ranges = p.configRewrittenRanges.map { r in
                "\(r.start)+\(r.length)/" + (r.mask < 16 ? "0" : "") + String(r.mask, radix: 16)
            }.joined(separator: " ")
            got = [
                "rewrittenbytes\t\(ranges.isEmpty ? "none" : ranges)",
                p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone",
            ]
        } else if fields[1] == "if820unsupported" {
            got = [
                "if820unsupported\t\(p.if820Unsupported ?? "none")",
                p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone",
            ]
        } else if fields[1] == "crc" {
            got = [
                "crc\t\(p.crcMode)\t\(p.crcFailures)",
                p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone",
            ]
        } else if fields[1] == "memoryread" {
            let line = p.memoryRead.map { r in "memoryread\t\(r.command)\t\(r.offset)\t\(hex(r.bytes))" }
            got = [line ?? "memoryread\tnone", p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
        } else if fields[1] == "autoclock" {
            // A setting that sends nothing (C ABI 27).
            p.autoClock = args[0] == "1"
            got = [p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
        } else if fields[1] == "firststreamquiet" {
            // A setting that sends nothing (C ABI 40), and the setting read back.
            p.firstStreamQuiet = args[0] == "1"
            #expect(p.firstStreamQuiet == (args[0] == "1"))
            got = [p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
        } else if fields[1] == "streamkeepalive" {
            // A setting that sends nothing (C ABI 39), and the setting read back.
            p.streamKeepAlive = args[0] == "1"
            #expect(p.streamKeepAlive == (args[0] == "1"))
            got = [p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
        } else if fields[1] == "keepalive" {
            // A setting that sends nothing (C ABI 38), and the setting read back.
            p.keepAlive = args[0] == "1"
            #expect(p.keepAlive == (args[0] == "1"))
            got = [p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
        } else if fields[1] == "sensorclocktime" {
            // A setting that sends nothing (C ABI 32), and the setting read back.
            let on = Int32(args[0])! != 0
            p.sensorClockTime = on
            try #require(p.sensorClockTime == on, "the setting read back")
            got = [p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
        } else if fields[1] == "timeline" {
            // A query (C ABI 32): its six values (C ABI 37) as their IEEE bits, then the deadline.
            // Nil is the core's source 0, whose other values are NaN, NaN, 0, NaN and NaN.
            let nan = Double(bitPattern: 0x7ff8_0000_0000_0000)
            let values: [Double] = p.timeline.map { t in
                [
                    Double(t.source.rawValue), t.firstSampleMs, t.uncertaintyMs, Double(t.recoveredWraps),
                    t.wrapMarginMs, t.skewMs,
                ]
            } ?? [0, nan, nan, 0, nan, nan]
            got = [
                "timeline\t" + values.map(bits).joined(separator: " "),
                p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone",
            ]
        } else if fields[1] == "handshakecrc" {
            // A setting that sends nothing (C ABI 28).
            try p.setHandshakeCrcMode(Int(args[0])!)
            got = [p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
        } else if fields[1] == "calibdump" {
            let line = p.calibrationDump.map { "calibdump\t\(hex($0))" }
            got = [line ?? "calibdump\tnone", p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
        } else if fields[1] == "inquiry" {
            var line = "inquiry\tnone"
            if let reply = p.inquiryResponse, let ids = p.inquiryChannelIds {
                line = "inquiry\t\(hex(reply))\t\(hex(ids))"
            }
            got = [line, p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
        } else if fields[1] == "statusbytes" {
            var line = "statusbytes\tnone"
            if let status = p.statusBytes, let pushed = p.statusPushed {
                line = "statusbytes\t\(hex(status))\t\(pushed ? 1 : 0)"
            }
            got = [line, p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
        } else if fields[1] == "olderconfig" {
            let line = p.editOlderConfiguration().map { c in "olderconfig\t\(hex(c.bytes))" }
            got = [line ?? "olderconfig\tnone", p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
        } else if fields[1] == "eventchannel" {
            got = [
                "eventchannel\t\(probeAnswer(p.eventChannel))",
                p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone",
            ]
        } else if fields[1] == "audio" {
            got = [
                "audio\t\(probeAnswer(p.audio))",
                p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone",
            ]
        } else if ["sensorunavailable", "exgmodes", "raterows", "settinggate"].contains(fields[1]) {
            let line = try configViewLine(p, fields[1], args)
            got = ["\(fields[1])\t\(line)", p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
        } else if fields[1] == "firmwarerules" {
            let line = try firmwareRulesLine(p, bytes(hex: args[0]))
            got = [line, p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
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
        } else if fields[1] == "calibrationwarnings" {
            // A query (C ABI 30): a line per warning, none when there are none, then the deadline.
            got = p.calibrationWarnings.map { "calibrationwarning\t\($0.key)\t\($0.message)" }
                + [p.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
        } else {
            got = traceLines(try call(p, fields[1], UInt64(fields[2])!, UInt64(fields[3])!, args), p)
        }
        let end = nextCall(lines, after: i)
        try #require(got == Array(lines[i + 1..<end]), "the output of the call on line \(i + 1)")
        i = end
    }
}

@Test func thereAreTraces() {
    let names = traceNames().map(fileName)
    #expect(names.count >= 20)
    #expect(names.filter { $0.hasPrefix("sd_") }.count >= 7)
    #expect(names.filter { $0.hasPrefix("smart_dock_") }.count >= 20)
    #expect(names.filter { $0.hasPrefix("sd_session_") }.count >= 3)
    #expect(names.filter { $0.hasPrefix("factory_report_") }.count >= 11)
    #expect(names.filter { $0.hasPrefix("event_channel_") }.count >= 14)
    #expect(names.filter { $0.hasPrefix("audio_") }.count >= 10)
    #expect(names.filter { $0.hasPrefix("span_") }.count >= 8)
    #expect(names.filter { $0.hasPrefix("file_records_") }.count >= 3)
    #expect(names.filter { $0.hasPrefix("verisense_session_") }.count >= 19)
    #expect(names.filter { $0.hasPrefix("verisense_dfu_") }.count >= 6)
    #expect(names.filter { $0.hasPrefix("button_mode_") }.count >= 1)
    #expect(names.filter { $0.hasPrefix("reconnect_") }.count >= 5)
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
    case "setclockat": return try p.setRealTimeClockAt(UInt64(arg)!, monotonicMs: m, wallMs: w)
    case "inquire": return try p.inquire(monotonicMs: m, wallMs: w)
    case "readcalibdump": return try p.readCalibrationDump(monotonicMs: m, wallMs: w)
    case "startlogging": return try p.startLogging(monotonicMs: m, wallMs: w)
    case "stoplogging": return try p.stopLogging(monotonicMs: m, wallMs: w)
    case "startstreamingandlogging": return try p.startStreamingAndLogging(monotonicMs: m, wallMs: w)
    case "stopstreamingandlogging": return try p.stopStreamingAndLogging(monotonicMs: m, wallMs: w)
    case "factorytest": return try p.startFactoryTest(suite: UInt32(arg)!, monotonicMs: m, wallMs: w)
    case "readbtversion": return try p.readBluetoothModuleVersion(monotonicMs: m, wallMs: w)
    case "toggleled": return try p.toggleLed(monotonicMs: m, wallMs: w)
    case "updatesdlogconfig": return try p.updateSdLogConfig(monotonicMs: m, wallMs: w)
    case "crcmode": return try p.setCrcMode(UInt32(arg)!, monotonicMs: m, wallMs: w)
    case "updatecalibdump": return try p.updateCalibrationDump(monotonicMs: m, wallMs: w)
    case "readconfig": return try p.readConfiguration(monotonicMs: m, wallMs: w)
    case "writecalibdump": return try p.writeCalibrationDump(bytes(hex: arg), monotonicMs: m, wallMs: w)
    case "runsettings":
        let gsr = Int32(args[2])!
        let power = Int32(args[3])!
        return try p.writeRunningSettings(
            rateHz: double(bits: arg), sensors: args[1] == "-" ? nil : bytes(hex: args[1]),
            gsrRange: gsr < 0 ? nil : gsr, internalExpPower: power < 0 ? nil : power == 1, monotonicMs: m, wallMs: w)
    case "readinfomem":
        return try p.readConfigurationMemory(offset: UInt32(arg)!, length: UInt32(args[1])!, monotonicMs: m, wallMs: w)
    case "writeinfomem":
        return try p.writeConfigurationMemory(offset: UInt32(arg)!, bytes(hex: args[1]), monotonicMs: m, wallMs: w)
    case "readcardmem":
        return try p.readExpansionBoardMemory(offset: UInt32(arg)!, length: UInt32(args[1])!, monotonicMs: m, wallMs: w)
    case "writecardmem":
        return try p.writeExpansionBoardMemory(offset: UInt32(arg)!, bytes(hex: args[1]), monotonicMs: m, wallMs: w)
    case "configure": return try p.configure(bytes(hex: arg), monotonicMs: m, wallMs: w)
    case "writeboard":
        return try p.writeExpansionBoard(
            boardId: UInt32(arg)!, revision: UInt32(args[1])!, specialRevision: UInt32(args[2])!,
            monotonicMs: m, wallMs: w)
    case "probeevents": return try p.probeEventChannel(monotonicMs: m, wallMs: w)
    case "eventstream": return try p.setEventStream(UInt32(arg)! != 0, monotonicMs: m, wallMs: w)
    case "readeventstatus": return try p.readEventChannelStatus(monotonicMs: m, wallMs: w)
    case "probeaudio": return try p.probeAudio(monotonicMs: m, wallMs: w)
    case "readaudiostatus": return try p.readAudioStatus(monotonicMs: m, wallMs: w)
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

/// A probe's answer as a trace writes it: 1, 0, or -1 while the device has not been asked.
func probeAnswer(_ answer: Bool?) -> Int {
    guard let answer else { return -1 }
    return answer ? 1 : 0
}

/// A configuration of the connected device with a trace's edits made, and the view `op` asks of it:
/// the answer line without its op.
func configViewLine(_ p: LogAndStreamProtocol, _ op: String, _ args: [String]) throws -> String {
    guard let c = p.editConfiguration() else { throw ShimmerLibraryError.refused("no configuration after the handshake") }
    if args[0] != "-" {
        for edit in args[0].split(separator: ",") {
            let parts = edit.split(separator: "=", maxSplits: 1).map(String.init)
            let (name, value) = (parts[0], parts[1])
            if name.hasPrefix("sensor:") {
                try c.setSensorEnabled(String(name.dropFirst(7)), value != "0")
            } else if name == "exgmode" {
                try c.setExgMode(Int(value)!)
            } else if name == "eventchannel" {
                try c.setEventChannel(value != "0")
            } else if name == "audio" {
                try c.setAudio(value != "0")
            } else if name == "sampling" {
                try c.setSamplingRate(Double(value)!)
            } else {
                try c.set(name, to: Int64(value)!)
            }
        }
    }
    func join(_ parts: [String], _ separator: String) -> String {
        parts.isEmpty ? "none" : parts.joined(separator: separator)
    }
    switch op {
    case "sensorunavailable": return "\(args[1])\t\(c.sensorUnavailable(args[1]) ?? "none")"
    case "settinggate": return "\(args[1])\t\(c.settingGate(args[1]) ?? "none")"
    case "exgmodes":
        return "\(c.exgMode)\t\(join(c.exgModes.map(\.label), "|"))\t\(hex(c.bytes))"
    default:
        let rows = c.rateRows.map { "\($0.sensor):\(bits($0.hz)):\($0.covers ? 1 : 0)" }
        return "\(join(rows, " "))\t\(join(c.problems, "|"))"
    }
}

/// A `firmwarerules` call's answer: a configuration of the bytes for the connected device, the
/// firmware's checks made on it for that device, then how many bytes they changed and the bytes
/// afterwards; `none` where the bytes make no configuration.
func firmwareRulesLine(_ p: LogAndStreamProtocol, _ data: Data) throws -> String {
    guard let device = p.deviceIdentity, let c = try? Configuration(data, device: device) else {
        return "firmwarerules\tnone"
    }
    let changed: Int = try c.applyFirmwareRules(of: p)
    return "firmwarerules\t\(changed)\t\(hex(c.bytes))"
}

/// An SD trace through SdDataFile. An ERROR is thrown as SdDataFileError, and written back as the
/// trace's error line.
/// An update's steps, as trace lines.
func stepLines(_ steps: [If820Update.Step]) -> [String] {
    steps.map { step in
        switch step {
        case .open(let attempt): return "step\topen\t\(attempt)"
        case .reconnect(let attempt): return "step\treconnect\t\(attempt)"
        case .drop: return "step\tdrop"
        case .write(let id, let toData, let bytes): return "step\twrite\t\(id)\t\(toData ? 1 : 0)\t\(hex(bytes))"
        case .progress(let sent, let total): return "step\tprogress\t\(sent)\t\(total)"
        case .status(let text): return "step\tstatus\t\(text)"
        case .finished(let r):
            let service = r.service.map { $0 == .secure ? 1 : 0 } ?? -1
            let values = [
                r.complete ? 1 : 0, r.cancelled ? 1 : 0, r.transient ? 1 : 0, r.status.map(Int.init) ?? -1, r.bytes,
                Int(r.crc32), r.chunk, service, Int(r.durationMs),
            ]
            return "step\tfinished\t\(values.map(String.init).joined(separator: "\t"))\t\(r.message)"
        }
    }
}

/// A module update's trace through If820Update.
func replayIf820Update(_ lines: [String]) throws {
    let new = lines[1].split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
    let u = If820Update(image: bytes(hex: new[1]), firstChunk: UInt32(new[2])!)
    var i = 2
    while i < lines.count {
        let f = lines[i].split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        try #require(f[0] == "call", "line \(i + 1)")
        let n = { (k: Int) -> UInt64 in UInt64(f[k + 2])! }
        let steps: [If820Update.Step]
        switch f[1] {
        case "start": steps = try u.start(n(0))
        case "opened": steps = try u.opened(attempt: UInt32(n(0)), service: n(1) == 1 ? .secure : .plain, n(2))
        case "openfailed": steps = try u.openFailed(attempt: UInt32(n(0)), why: f[5], transient: n(1) == 1, n(2))
        case "written": steps = try u.written(id: UInt32(n(0)), ok: n(1) == 1, n(2))
        case "status": steps = try u.status(UInt8(n(0)), n(1))
        case "linklost": steps = try u.linkLost(n(0))
        case "cancel": steps = try u.cancel(n(0))
        case "tick": steps = try u.tick(n(0))
        default: throw ShimmerLibraryError.refusedCall(-1)
        }
        let got = stepLines(steps) + [u.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
        let end = nextCall(lines, after: i)
        try #require(got == Array(lines[i + 1..<end]), "the output of the call on line \(i + 1)")
        i = end
    }
}

func replaySdDataFile(_ lines: [String]) throws {
    let f = SdDataFile()
    var i = 1
    while i < lines.count {
        let fields = lines[i].split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        try #require(fields[0] == "call", "line \(i + 1)")
        var got: [String]
        if fields[1] == "calibrationwarnings" {
            // A query (C ABI 30): its answer is the warnings alone, no events and no records line.
            got = f.calibrationWarnings.map { "calibrationwarning\t\($0.key)\t\($0.message)" }
        } else {
            do {
                let events = fields[1] == "receive" ? try f.receive(bytes(hex: fields[2])) : try f.finish()
                got = eventLines(events, f.channels)
            } catch let error as SdDataFileError {
                got = eventLines(error.eventsBefore, f.channels) + ["event\terror\t\(error.message)"]
            }
            got.append("records\t\(f.records)\t\(f.droppedRecords)")
        }
        let end = nextCall(lines, after: i)
        try #require(got == Array(lines[i + 1..<end]), "the output of the call on line \(i + 1)")
        i = end
    }
}

/// A dock query's answer, the trace's lines before the deadline.
func dockAnswer(_ d: DockProtocol, _ op: String, _ args: [String]) throws -> [String] {
    switch op {
    case "identity":
        let device = d.deviceIdentity.map { i in
            [i.hardwareVersion, i.firmwareIdentifier, i.firmwareMajor, i.firmwareMinor, i.firmwareInternal,
             i.expansionBoardId, i.expansionBoardRevision, i.expansionBoardSpecial].map(String.init)
                .joined(separator: "\t")
        }
        let config = d.configuration
        return [
            "identity\t\(d.macAddress ?? "none")\t\(device ?? "none")",
            "configuration\t\(config.isEmpty ? "none" : hex(config))",
        ]
    case "namesunsupported":
        return ["namesunsupported\t\(d.namesUnsupported ?? "none")"]
    case "clocksettime":
        return ["clocksettime\t\(d.clockSetTime.map { bits(Double($0)) } ?? "none")"]
    case "readnames":
        let valid = try d.readNames(bytes(hex: args[0]))
        let r = try #require(d.names)
        try #require(r.valid == valid)
        let names = NameField.allCases.map { r.names[$0] }.joined(separator: "\t")
        return ["names\t\(valid ? 1 : 0)\t\(names)\t\(d.namesProblem ?? "none")"]
    case "buildnames":
        let record = d.buildNames(Names(btClassic: args[0], ble: args[1], usbProduct: args[2], usbManufacturer: args[3]))
        return ["record\t\(record.map(hex) ?? "none")"]
    case "namecheck":
        let field = try #require(NameField(rawValue: UInt32(args[0])!))
        let text = args[1]
        return [
            "namecheck\t\(d.nameLimit(field))\t\(d.nameProblem(field, text) ?? "none")\t"
                + "\(d.namePreview(field, text))\t\(d.stockName(field))"
        ]
    // C ABI 36: the docked device's calibrations, their warnings and the rewritten bytes.
    case "calibrations":
        return d.calibrations.map { c in
            let values = c.inForce.values + c.defaults.values + [c.own ? 1 : 0, Double(c.source.rawValue), c.calibratedAtMs]
            return "calibration\t\(c.sensorId)\t\(c.range)\t\(c.sensor)\t\(c.rangeLabel)\t"
                + values.map(bits).joined(separator: " ")
        }
    case "calibrationwarnings":
        return d.calibrationWarnings.map { "calibrationwarning\t\($0.key)\t\($0.message)" }
    case "rewrittenbytes":
        let ranges = d.configRewrittenRanges.map { r in
            "\(r.start)+\(r.length)/" + (r.mask < 16 ? "0" : "") + String(r.mask, radix: 16)
        }.joined(separator: " ")
        return ["rewrittenbytes\t\(ranges.isEmpty ? "none" : ranges)"]
    // C ABI 49: a new configuration of the docked device given the card's calibration file ("-"
    // gives nothing), then each edit in order: a setting's key and number, or a calibration typed
    // for a range.
    case "hostcalibrations":
        let c = try #require(d.editConfiguration(), "a configuration once it is read")
        let taken = try c.applyCalibrationDump(args[0] == "-" ? Data() : bytes(hex: args[0]))
        if args[1] != "-" {
            for edit in args[1].split(separator: ",").map(String.init) {
                let eq = try #require(edit.firstIndex(of: "="), "name=value")
                let name = String(edit[..<eq]), value = String(edit[edit.index(after: eq)...])
                if name.hasPrefix("calibration:") {
                    let f = name.dropFirst("calibration:".count).split(separator: ":").map(String.init)
                    let v = value.split(separator: ";").map { Double($0)! }
                    try c.setCalibrationForRange(
                        sensorId: UInt32(f[0])!, range: UInt32(f[1])!, offset: Array(v[0..<3]),
                        sensitivity: Array(v[3..<6]), alignment: Array(v[6...]), calibTimeMs: Int64(f[2])!)
                } else {
                    try c.set(name, to: Int64(value)!)
                }
            }
        }
        return ["hostcalibrations\t\(taken)\t\(hex(c.bytes))\t\(c.calibrationDump.map(hex) ?? "none")"]
    default:
        return []
    }
}

/// Makes one dock trace call; nil for a query or a setting, which make none.
func dockCall(_ d: DockProtocol, _ op: String, _ m: UInt64, _ w: UInt64, _ args: [String]) throws -> Output? {
    switch op {
    case "connect": return try d.connect(monotonicMs: m, wallMs: w)
    case "receive": return try d.receive(bytes(hex: args[0]), monotonicMs: m, wallMs: w)
    case "tick": return try d.tick(monotonicMs: m, wallMs: w)
    case "linklost": return try d.linkLost(reason: args.first ?? "", monotonicMs: m, wallMs: w)
    case "readbattery": return try d.readBattery(monotonicMs: m, wallMs: w)
    case "readclock": return try d.readRealTimeClock(monotonicMs: m, wallMs: w)
    case "setclock": return try d.setRealTimeClock(monotonicMs: m, wallMs: w)
    case "readconfig": return try d.readConfiguration(monotonicMs: m, wallMs: w)
    case "clockwithconfig":
        // A setting that sends nothing (C ABI 31), and the setting read back.
        let on = Int32(args[0])! != 0
        d.clockWithConfiguration = on
        try #require(d.clockWithConfiguration == on, "the setting read back")
        return nil
    case "writeconfig": return try d.writeConfiguration(bytes(hex: args[0]), monotonicMs: m, wallMs: w)
    case "readmemory":
        return try d.readExpansionBoardMemory(
            offset: UInt32(args[0])!, length: UInt32(args[1])!, monotonicMs: m, wallMs: w)
    case "writememory":
        return try d.writeExpansionBoardMemory(offset: UInt32(args[0])!, bytes(hex: args[1]), monotonicMs: m, wallMs: w)
    case "readbtversion": return try d.readBluetoothModuleVersion(monotonicMs: m, wallMs: w)
    case "factorytest": return try d.startFactoryTest(suite: UInt32(args[0])!, monotonicMs: m, wallMs: w)
    case "readclocksettime": return try d.readClockSetTime(monotonicMs: m, wallMs: w)
    case "writeboardid":
        return try d.writeExpansionBoardId(offset: UInt32(args[0])!, bytes(hex: args[1]), monotonicMs: m, wallMs: w)
    case "enterbootloader": return try d.enterBootloader(seconds: UInt32(args[0])!, monotonicMs: m, wallMs: w)
    case "writeboard":
        return try d.writeExpansionBoard(
            boardId: UInt32(args[0])!, revision: UInt32(args[1])!, specialRevision: UInt32(args[2])!,
            monotonicMs: m, wallMs: w)
    default: return nil
    }
}

/// An SD session's trace through one SdSession: its ERROR events are events, as the trace's.
func replaySdSession(_ lines: [String]) throws {
    let s = SdSession()
    var i = 1
    while i < lines.count {
        let fields = lines[i].split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        try #require(fields[0] == "call", "line \(i + 1)")
        var got: [String]
        switch fields[1] {
        case "choosefiles":
            do {
                got = [(["files"] + (try SdSession.chooseFiles(Array(fields.dropFirst(2))))).joined(separator: "\t")]
            } catch ShimmerLibraryError.refused(let why) {
                got = ["refused\t\(why)"]
            }
        default:
            let events: [Event]
            switch fields[1] {
            case "startfile": events = try s.startFile(fields[2])
            case "receive": events = try s.receive(bytes(hex: fields[2]))
            case "finishfile": events = try s.finishFile()
            case "finish": events = try s.finish()
            default: throw TraceError.unknownCall(fields[1])
            }
            got = eventLines(events, s.channels) + ["records\t\(s.records)\t\(s.droppedRecords)"]
        }
        let end = nextCall(lines, after: i)
        try #require(got == Array(lines[i + 1..<end]), "the output of the call on line \(i + 1)")
        i = end
    }
}

/// A factory report trace: each text read through FactoryTestReport, its records written back,
/// text as the hex of its UTF-8. Each test's own members must be its fields'.
func replayFactoryReports(_ lines: [String]) throws {
    var i = 1
    while i < lines.count {
        let fields = lines[i].split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        try #require(fields[0] == "call" && ["parse", "verisenseparse"].contains(fields[1]), "line \(i + 1)")
        let text = try #require(String(data: bytes(hex: fields[2]), encoding: .utf8))
        let report = fields[1] == "parse" ? FactoryTestReport.parse(text) : FactoryTestReport.parseVerisense(text)
        var got: [String] = []
        for (n, record) in ([report.fields] + report.tests.map(\.fields)).enumerated() {
            got.append("record\t\(n)")
            for f in record.fields {
                switch f.value {
                case .number(let v): got.append("number\t\(f.key)\t\(bits(v))")
                case .text(let t): got.append("text\t\(f.key)\t\(hex(Data(t.utf8)))")
                }
            }
        }
        for t in report.tests {
            try #require(t.number.map(Double.init) == t.fields.number("number"))
            try #require(t.test == t.fields.text("test") && t.verdict == t.fields.text("verdict"))
            try #require(t.detail.joined(separator: "\n") == t.fields.text("detail"))
        }
        got += report.failed.map { "failed\t\($0.number)\t\($0.test ?? "none")" }
        let end = nextCall(lines, after: i)
        try #require(got == Array(lines[i + 1..<end]), "the output of the call on line \(i + 1)")
        i = end
    }
}

/// A file records trace: each file's bytes read through FileRecords, and its records written back
/// as a factory report's are, text as the hex of its UTF-8; or why it does not read, which
/// FileRecords throws.
func replayFileRecords(_ lines: [String]) throws {
    var i = 1
    while i < lines.count {
        let fields = lines[i].split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        try #require(fields[0] == "call", "line \(i + 1)")
        // A field of the call; empty where the line ends before it.
        let field = { (k: Int) -> String in k < fields.count ? fields[k] : "" }
        var got: [String] = []
        do {
            let file: FileRecords
            switch fields[1] {
            case "eventfile":
                file = try FileRecords.parseEventFile(bytes(hex: field(2)))
            case "audiowav":
                // The file's length, 0 where the host does not know it, then the bytes.
                let length = try #require(UInt64(field(2)), "line \(i + 1)")
                let fileLength: UInt64? = length == 0 ? nil : length
                file = try FileRecords.parseAudioWavHeader(bytes(hex: field(3)), fileLength: fileLength)
            case "audiofingerprint":
                file = try FileRecords.parseAudioFingerprintFile(bytes(hex: field(2)))
            default:
                throw TraceError.unknownCall(fields[1])
            }
            for (n, record) in file.records.enumerated() {
                got.append("record\t\(n)")
                for f in record.fields {
                    switch f.value {
                    case .number(let v): got.append("number\t\(f.key)\t\(bits(v))")
                    case .text(let t): got.append("text\t\(f.key)\t\(hex(Data(t.utf8)))")
                    }
                }
            }
        } catch ShimmerLibraryError.refused(let why) {
            got = ["refused\t\(why)"]
        }
        let end = nextCall(lines, after: i)
        try #require(got == Array(lines[i + 1..<end]), "the output of the call on line \(i + 1)")
        i = end
    }
}

/// A dock trace through one DockProtocol.
func replayDock(_ lines: [String]) throws {
    let d = DockProtocol()
    var i = 1
    while i < lines.count {
        let fields = lines[i].split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        try #require(fields[0] == "call", "line \(i + 1)")
        let args = Array(fields.dropFirst(4))
        var got = try dockAnswer(d, fields[1], args)
        let out = try dockCall(d, fields[1], UInt64(fields[2])!, UInt64(fields[3])!, args)
        got += (out?.writes ?? []).map { "write\t\(hex($0))" }
        got += eventLines(out?.events ?? [], [])
        got.append(d.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone")
        let end = nextCall(lines, after: i)
        try #require(got == Array(lines[i + 1..<end]), "the output of the call on line \(i + 1)")
        i = end
    }
}

func smartDockCall(_ b: SmartDockProtocol, _ op: String, _ m: UInt64, _ w: UInt64, _ args: [String]) throws
    -> Output?
{
    switch op {
    case "connect": return try b.connect(monotonicMs: m, wallMs: w)
    case "receive": return try b.receive(bytes(hex: args[0]), monotonicMs: m, wallMs: w)
    case "tick": return try b.tick(monotonicMs: m, wallMs: w)
    case "linklost": return try b.linkLost(reason: args.first ?? "", monotonicMs: m, wallMs: w)
    case "readoccupancy": return try b.readOccupancy(monotonicMs: m, wallMs: w)
    case "readactiveslot": return try b.readActiveSlot(monotonicMs: m, wallMs: w)
    case "selectslot":
        return try b.selectSlot(
            UInt32(args[0])!, access: SlotAccess(rawValue: Int32(args[1])!)!, monotonicMs: m, wallMs: w)
    case "disconnectall": return try b.disconnectAllSlots(monotonicMs: m, wallMs: w)
    default: return nil
    }
}

/// A smart dock trace through one SmartDockProtocol, and a DockProtocol for its Shimmer's UART: a
/// new one at each `uartconnect`.
func replaySmartDock(_ lines: [String]) throws {
    let b = SmartDockProtocol()
    var uart: DockProtocol?
    var i = 1
    while i < lines.count {
        let fields = lines[i].split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        try #require(fields[0] == "call", "line \(i + 1)")
        let args = Array(fields.dropFirst(4))
        let (m, w) = (UInt64(fields[2])!, UInt64(fields[3])!)
        var got: [String] = []
        if fields[1].hasPrefix("uart") {
            let op = String(fields[1].dropFirst("uart".count))
            if op == "connect" { uart = DockProtocol() }
            let d = try #require(uart, "line \(i + 1): the Shimmer's UART before uartconnect")
            let out = try dockCall(d, op, m, w, args)
            got += (out?.writes ?? []).map { "write\t\(hex($0))" }
            got += eventLines(out?.events ?? [], [])
            got.append(d.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone")
        } else {
            if fields[1] == "base" {
                let version = b.smartDockVersion.map {
                    "\($0.hardware)\t\($0.firmwareIdentifier)\t\($0.major)\t\($0.minor)\t\($0.internalVersion)"
                }
                got.append("base\t\(version ?? "none")\t\(b.slotCount)")
            }
            let out = try smartDockCall(b, fields[1], m, w, args)
            got += (out?.writes ?? []).map { "write\t\(hex($0))" }
            got += eventLines(out?.events ?? [], [])
            got.append(b.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone")
        }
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
        case .factoryTestReportText: lines.append("event\tfactorytestreporttext\t\(hex(Data(message.utf8)))")
        case .commandResult: lines.append("event\tcommandresult\t\(values)\t\(message)")
        case .eventStreamResult: lines.append("event\teventstream\t\(values)\t\(message)")
        case .eventRecord: lines.append("event\teventrecord\t\(values)\t\(message)")
        case .eventChannelStatus: lines.append("event\teventstatus\t\(values)\t\(message)")
        case .audioSupport: lines.append("event\taudiosupport\t\(values)\t\(message)")
        case .audioStatus: lines.append("event\taudiostatus\t\(values)\t\(message)")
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
        case .expansionBoardMemory:
            lines.append("event\tmemory\t\(bits(Double(e.memoryOffset!)))\t\(hex(e.packet!))")
        case .dockResult:
            // From the typed result, so that its reading of the codes is checked too.
            let r = e.dock!
            lines.append("event\tdockresult\t\(r.values.map(bits).joined(separator: " "))\t\(r.message)")
        case .occupancy:
            // From the typed fields, so that their reading of the values is checked too.
            lines.append("event\toccupancy\t\(e.occupancy!.map { bits($0 ? 1 : 0) }.joined(separator: " "))")
        case .activeSlot:
            let values: [Double] = e.activeSlot.map { [Double($0.slot), Double($0.access.rawValue)] } ?? [0, -1]
            lines.append("event\tactiveslot\t\(values.map(bits).joined(separator: " "))")
        case .smartDockRestarted: lines.append("event\trestarted")
        case .smartDockResult:
            let r = e.smartDock!
            lines.append("event\tbaseresult\t\(r.values.map(bits).joined(separator: " "))\t\(r.message)")
        case .error: lines.append("event\terror\t\(message)")
        case .discarded: lines.append("event\tdiscarded\t\(message)")
        case .linkLost: lines.append("event\tlinklost\t\(message)")
        case .verisenseReady, .verisenseResult, .verisenseStream, .verisenseSyncData, .verisenseSyncResult,
            .verisenseCalibration, .verisensePpgLedTestFailed, .verisenseDebugReply, .verisensePayloadCrcErrors,
            .verisenseFactoryTestReportText, .verisenseFactoryTestReport, .verisenseOperationResult,
            .verisenseQueryResult, .verisenseThroughput, .verisenseHubFirmwareProgress, .verisenseHubFirmwareVersion:
            // A Verisense session's own, which a protocol, a reader and a dock never make.
            lines += verisenseEventLines(e, nil)
        // A Span's (C ABI 41), each from its typed fields, so that their reading is checked too.
        case .spanSettings:
            lines.append("event\tspansettings\t\(e.spanSettings!.values.map(bits).joined(separator: " "))")
        case .spectrum:
            lines.append("event\tspectrum\t\(e.spectrum!.map { bits($0 ?? quietNaN) }.joined(separator: " "))")
        case .nodeData:
            let d = e.nodeData!
            let v = e.frame!.values + [Double(d.gsrRange), Double(d.gsrAdc), Double(d.heartRate ?? -1)]
            lines.append("event\tnodedata\t\(v.map(bits).joined(separator: " "))\t\(hex(e.frame!.payload))")
        case .nodeStatus:
            let st = e.nodeStatus!
            let fields = [Double(st.status), Double(st.batteryAdc), Double(st.charger), Double(st.usedKib ?? -1)]
            let v = e.frame!.values + fields
            lines.append("event\tnodestatus\t\(v.map(bits).joined(separator: " "))\t\(hex(e.frame!.payload))")
        case .radioFrame:
            lines.append(
                "event\tradioframe\t\(e.frame!.values.map(bits).joined(separator: " "))\t\(hex(e.frame!.payload))")
        case .powerOnReset: lines.append("event\tpoweronreset")
        case .spanResult:
            let r = e.span!
            lines.append("event\tspanresult\t\(r.values.map(bits).joined(separator: " "))\t\(r.message)")
        }
    }
    return lines
}

/// The core's quiet NaN, as a trace writes a spectrum's point not measured.
let quietNaN = double(bits: "7ff8000000000000")

// MARK: - The NeuroLynQ Span (C ABI 41)

func spanCall(_ s: SpanProtocol, _ op: String, _ m: UInt64, _ w: UInt64, _ a: [String]) throws -> Output? {
    func n(_ i: Int) -> UInt32 { UInt32(a[i])! }
    func i(_ k: Int) -> Int { Int(a[k])! }
    switch op {
    case "connect": return try s.connect(monotonicMs: m, wallMs: w)
    case "receive": return try s.receive(bytes(hex: a[0]), monotonicMs: m, wallMs: w)
    case "tick": return try s.tick(monotonicMs: m, wallMs: w)
    case "linklost": return try s.linkLost(reason: a.first ?? "", monotonicMs: m, wallMs: w)
    case "readsettings": return try s.readSettings(monotonicMs: m, wallMs: w)
    case "writesettings":
        return try s.writeSettings(
            SpanSettings(channel: i(0), group: i(1), address: i(2), windowTicks: i(3)), monotonicMs: m, wallMs: w)
    case "spectrumscan": return try s.spectrumScan(monotonicMs: m, wallMs: w)
    case "send": return try s.send(n(0), bytes(hex: a[1]), monotonicMs: m, wallMs: w)
    case "requestdata": return try s.requestData(n(0), monotonicMs: m, wallMs: w)
    case "requeststatus": return try s.requestStatus(n(0), monotonicMs: m, wallMs: w)
    case "startrecording": return try s.startRecording(n(0), session: n(1), monotonicMs: m, wallMs: w)
    case "stoprecording": return try s.stopRecording(n(0), monotonicMs: m, wallMs: w)
    case "stopall": return try s.stopAll(n(0), monotonicMs: m, wallMs: w)
    case "testcommand":
        // The trace's code, which may be one the core refuses.
        return try s.testCommand(n(0), .sdAndLed, led: n(2), subCode: n(1), monotonicMs: m, wallMs: w)
    case "sync": return try s.sync(n(0), monotonicMs: m, wallMs: w)
    case "sweep":
        // Sends nothing; its times are only the line's.
        try s.setSweep(windowTicks: n(0), highestAddress: n(1))
        return nil
    case "span": return nil  // a query: its answer comes first, below
    default: throw TraceError.unknownCall(op)
    }
}

/// A Span query's answer, the trace's line before the call's output.
func spanAnswer(_ s: SpanProtocol, _ op: String) -> [String] {
    guard op == "span" else { return [] }
    let version = s.spanVersion.map {
        "\($0.hardware)\t\($0.firmwareIdentifier)\t\($0.major)\t\($0.minor)\t\($0.internalVersion)"
    }
    let settings = s.settings.map { "\($0.channel)\t\($0.group)\t\($0.address)\t\($0.windowTicks)" }
    return ["span\t\(version ?? "none")\t\(settings ?? "none")"]
}

/// A Span trace through one SpanProtocol.
func replaySpan(_ lines: [String]) throws {
    let s = SpanProtocol()
    var i = 1
    while i < lines.count {
        let fields = lines[i].split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        try #require(fields[0] == "call", "line \(i + 1)")
        let args = Array(fields.dropFirst(4))
        var got = spanAnswer(s, fields[1])
        let out = try spanCall(s, fields[1], UInt64(fields[2])!, UInt64(fields[3])!, args)
        got += (out?.writes ?? []).map { "write\t\(hex($0))" }
        got += eventLines(out?.events ?? [], [])
        got.append(s.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone")
        let end = nextCall(lines, after: i)
        try #require(got == Array(lines[i + 1..<end]), "the output of the call on line \(i + 1)")
        i = end
    }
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

// MARK: - A Verisense on one link, and its firmware update (ABI 20)

let verisenseCauses: [VerisenseCause: String] = [
    .timeout: "timeout", .linkLost: "linklost", .unexpectedReply: "unexpectedreply", .refused: "refused",
]
let verisenseSessionRequests: [VerisenseSessionRequest: String] = [
    .startStreaming: "start_streaming", .stopStreaming: "stop_streaming",
    .writeOperationalConfig: "write_operational_config",
]

/// A session's queries (C ABI 51 and 53) by the traces' names: the test's own table, not the binding's
/// names.
let verisenseQueries: [String: VerisenseQuery] = [
    "status": .status, "status2": .status2, "time": .time, "set_time": .setTime,
    "ble_link_parameters": .bleLinkParameters, "ble_link_optimisation": .bleLinkOptimisation,
    "pending_events": .pendingEvents, "event_log": .eventLog, "record_buffer_details": .recordBufferDetails,
    "rwc_schedule": .rwcSchedule, "flash_lookup_table": .flashLookupTable,
    "production_config": .productionConfig, "operational_config": .operationalConfig,
]

/// The link a session runs over (C ABI 53), by the traces' numbers.
let verisenseLinks: [String: VerisenseLink] = ["0": .ble, "1": .usb]

/// A Verisense session's event in the trace's form; READY's production and operational configurations
/// read from the session, which holds them until its next call.
func verisenseEventLines(_ e: Event, _ s: VerisenseSession?) -> [String] {
    let message = e.message ?? ""
    switch e.type {
    case .verisenseReady:
        var lines = ["event\tready"]
        let production = s?.production?.fields ?? []
        lines.append("production\t\(production.count)")
        lines += fieldLines(FieldRecord(fields: production))
        lines.append("operational\t" + (s?.operational.map(hex) ?? "none"))
        return lines
    case .verisenseResult:
        let r = e.verisenseResult!
        return ["event\tresult\t\(verisenseSessionRequests[r.request]!)\t\(r.complete ? 1 : 0)\t\(r.message)"]
    case .verisenseStream: return ["event\tstream\t\(hex(e.packet!))"]
    case .verisenseSyncData: return ["event\tsyncdata\t\(e.verisenseSyncIndex!)\t\(hex(e.packet!))"]
    case .verisenseSyncResult:
        let r = e.verisenseSyncResult!
        return ["event\tsyncresult\t\(r.complete ? 1 : 0)\t\(r.payloads)\t\(r.message)"]
    case .stateChanged: return ["event\tstate\t\(stateName(e.state!))"]
    case .discarded: return ["event\tdiscarded\t\(message)"]
    case .error: return ["event\terror\t\(verisenseCauses[e.verisenseCause!]!)\t\(message)"]
    // An operation's (ABI 23), from the typed fields, so that their reading of the values and the
    // names of the binding's own types are checked too.
    case .verisenseCalibration:
        let c = e.verisenseCalibration!
        return ["event\tcalibration\t\(c.blocks.map { String($0) } ?? "none")\t\(hex(c.bytes))"]
    case .verisensePpgLedTestFailed:
        let f = e.ppgLedTestFailed!
        let support = f.hasMax86xxx.map { $0 ? "1" : "0" } ?? "unknown"
        return ["event\tppgledtestfailed\t\(f.failure.name)\t\(support)"]
    case .verisenseDebugReply:
        let r = e.verisenseDebugReply!
        return ["event\tdebugreply\t\(r.command.name)\t\(hex(r.bytes))"]
    case .verisensePayloadCrcErrors:
        let banks = e.payloadCrcErrors!
        return ["event\tpayloadcrcerrors\t\(banks.count)\t\(banks.map { String($0) }.joined(separator: ","))"]
    case .verisenseFactoryTestReportText: return ["event\tfactorytestreporttext\t\(hex(Data(message.utf8)))"]
    case .verisenseFactoryTestReport:
        let r = e.verisenseFactoryTestReport!
        return ["event\tfactorytestreport\t\(r.outcome.rawValue)\t\(hex(Data(r.report.utf8)))"]
    case .verisenseOperationResult:
        let r = e.verisenseOperationResult!
        // A debug command by its own name, a hardware test (C ABI 53) by its number; the other
        // operations carry neither.
        let name: String
        switch r.operation {
        case .debugCommand: name = r.command!.name
        case .hardwareTest: name = "hardware_test_\(r.test!.rawValue)"
        default: name = r.operation.name
        }
        #expect(r.operation == .debugCommand || r.command == nil)
        #expect(r.operation == .hardwareTest || r.test == nil)
        return ["event\toperation\t\(name)\t\(r.complete ? 1 : 0)\t\(r.message)"]
    case .verisenseQueryResult:
        let r = e.verisenseQueryResult!
        #expect(verisenseQueries[r.query.name] == r.query)
        let payload = r.payload.map(hex) ?? "none"
        return ["event\tquery\t\(r.query.name)\t\(r.complete ? 1 : 0)\t\(payload)\t\(r.message)"]
    // An operation's for production and service (C ABI 53), from the typed fields too.
    case .verisenseThroughput:
        let c = e.verisenseThroughput!
        let values: [Double] = [Double(c.bytes), Double(c.chunks), Double(c.elapsedMs), c.bytesPerSecond]
        return ["event\tthroughput\t\(values.map(bits).joined(separator: " "))"]
    case .verisenseHubFirmwareProgress:
        let p = e.verisenseHubFirmwareProgress!
        return ["event\thubfirmwareprogress\t\(p.page)\t\(p.pages)"]
    case .verisenseHubFirmwareVersion:
        return ["event\thubfirmwareversion\t\(e.verisenseHubFirmwareVersion!)"]
    default: return ["event\t\(e.type)\t\(message)"]
    }
}

/// A trace's `debugcommand` request bytes as the call's arguments: the debug mode after the
/// header and the length, as the binding's command, then the first argument (one byte, or two LSB
/// first) and the second (two, LSB first), 0 where there is none.
func debugCommandArguments(_ request: Data) throws -> (VerisenseDebugCommand, Int, Int) {
    let r = [UInt8](request)
    let command = try #require(VerisenseDebugCommand(rawValue: Int32(r[3])), "debug mode \(r[3])")
    let args = Array(r[4...])
    let split = min(args.count, 2)
    let littleEndian = { (bytes: ArraySlice<UInt8>) -> Int in bytes.reversed().reduce(0) { ($0 << 8) | Int($1) } }
    return (command, littleEndian(args[0..<split]), littleEndian(args[split...]))
}

/// A Verisense session trace through VerisenseSession, made afresh at each `new`, and a
/// VerisenseConnectRetry.
func replayVerisenseSession(_ lines: [String]) throws {
    var s = VerisenseSession()
    var retry: VerisenseConnectRetry?
    var i = 1
    while i < lines.count {
        let f = lines[i].split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        try #require(f[0] == "call", "line \(i + 1)")
        let t = { UInt64(f[2])! }
        var out: VerisenseSession.Output?
        var got: [String] = []
        switch f[1] {
        case "connect": out = try s.connect(monotonicMs: t())
        case "receive": out = try s.receive(bytes(hex: f[3]), monotonicMs: t())
        case "tick": out = try s.tick(monotonicMs: t())
        case "linklost": out = try s.linkLost(monotonicMs: t())
        case "start": out = try s.startStreaming(monotonicMs: t())
        case "stop": out = try s.stopStreaming(monotonicMs: t())
        case "writeconfig": out = try s.writeOperationalConfig(bytes(hex: f[3]), monotonicMs: t())
        case "sync": out = try s.sync(monotonicMs: t())
        case "readcalibration": out = try s.readCalibration(monotonicMs: t())
        case "writecalibration": out = try s.writeCalibration(bytes(hex: f[3]), monotonicMs: t())
        case "ppgledtest": out = try s.max86xxxLedTest(UInt32(f[3])! != 0, monotonicMs: t())
        case "debugcommand":
            let (command, arg0, arg1) = try debugCommandArguments(bytes(hex: f[3]))
            out = try s.debugCommand(command, arg0: arg0, arg1: arg1, monotonicMs: t())
        case "factorytestreport":
            // The board's hardware major, minor and internal version, the suite, the quiet period.
            let n = { (k: Int) -> Int in Int(f[k])! }
            out = try s.runFactoryTestReport(
                hardwareMajor: n(3), hardwareMinor: n(4), hardwareInternal: n(5), suite: n(6),
                quietMs: UInt64(f[7])!, monotonicMs: t())
        case "query":
            out = f[3] == "set_time"
                ? try s.setTime(Int64(f[4])!, monotonicMs: t()) : try s.query(verisenseQueries[f[3]]!, monotonicMs: t())
        // The operations for production and service (C ABI 53).
        case "stopfactorytestreport": out = try s.stopFactoryTestReport(monotonicMs: t())
        case "writeproductionconfig": out = try s.writeProductionConfig(bytes(hex: f[3]), monotonicMs: t())
        case "hardwaretest":
            // The test's number, then the board's hardware major, minor and internal version.
            let test = try #require(VerisenseHardwareTest(rawValue: Int32(f[3])!), "hardware test \(f[3])")
            out = try s.runHardwareTest(
                test, hardwareMajor: Int(f[4])!, hardwareMinor: Int(f[5])!, hardwareInternal: Int(f[6])!,
                monotonicMs: t())
        case "enterdfumode": out = try s.enterDfuMode(verisenseLinks[f[3]]!, monotonicMs: t())
        case "throughputtest": out = try s.runThroughputTest(durationMs: Int(f[3])!, monotonicMs: t())
        case "uploadhubfirmware":
            out = try s.uploadHubFirmware(bytes(hex: f[4]), link: verisenseLinks[f[3]]!, monotonicMs: t())
        case "new": s = VerisenseSession()
        case "retry": retry = VerisenseConnectRetry(retries: UInt32(f[2])!)
        case "retrybegin": try retry!.begin()
        case "retrycancel": try retry!.cancel()
        case "retryfailed":
            let cause = verisenseCauses.first { $0.value == f[2] }?.key
            switch try retry!.failed(cause) {
            case .again(let n, let reason): got = ["again\t\(n)\t\(reason)"]
            case .cancelled: got = ["cancelled"]
            case .giveUp: got = ["giveup"]
            }
        default: throw TraceError.unknownCall(f[1])
        }
        if let out {
            got = out.writes.map { "write\t\($0.withResponse ? 1 : 0)\t\(hex($0.bytes))" }
            got += out.events.flatMap { verisenseEventLines($0, s) }
            got.append(s.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone")
        }
        let end = nextCall(lines, after: i)
        try #require(got == Array(lines[i + 1..<end]), "the output of the call on line \(i + 1)")
        i = end
    }
}

let dfuChannels: [VerisenseDfu.Channel: String] = [
    .serial: "serial", .controlPoint: "controlpoint", .packet: "packet", .buttonless: "buttonless",
]

/// A DFU's steps, as trace lines.
func dfuStepLines(_ steps: [VerisenseDfu.Step]) -> [String] {
    steps.map { step in
        switch step {
        case .write(let id, let channel, let bytes): return "step\twrite\t\(id)\t\(dfuChannels[channel]!)\t\(hex(bytes))"
        case .progress(let object, let sent, let total):
            return "step\tprogress\t\(object == .initPacket ? "init" : "firmware")\t\(sent)\t\(total)"
        case .status(let text): return "step\tstatus\t\(text)"
        case .log(let text): return "step\tlog\t\(text)"
        case .finished(let o):
            let values = [
                o.complete ? 1 : 0, o.cancelled ? 1 : 0, o.transient ? 1 : 0, o.result.map(Int.init) ?? -1,
                o.extendedError.map(Int.init) ?? -1, o.firmwareBytes,
            ]
            return "step\tfinished\t\(values.map(String.init).joined(separator: "\t"))\t\(o.message)"
        }
    }
}

/// A Verisense DFU trace through VerisenseDfu, made afresh at each `secure` or `buttonless`, and
/// VerisenseDfuAttempts.
func replayVerisenseDfu(_ lines: [String]) throws {
    var d: VerisenseDfu?
    var attempts: VerisenseDfuAttempts?
    var i = 1
    while i < lines.count {
        let f = lines[i].split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        try #require(f[0] == "call", "line \(i + 1)")
        let n = { (k: Int) -> UInt64 in UInt64(f[k + 2])! }
        var got: [String] = []
        var steps: [VerisenseDfu.Step]?
        let attemptLine = { "attempt\t\(attempts!.attempt)\t\(attempts!.total)" }
        switch f[1] {
        case "secure":
            let transport: VerisenseDfu.Transport =
                f[2] == "serial" ? .serial : .ble(writeSize: UInt32(n(1)), packetGapMs: UInt32(n(2)))
            d = VerisenseDfu(
                transport: transport, initPacket: bytes(hex: f[8]), image: bytes(hex: f[9]), pingId: UInt8(n(3)),
                objectAttempts: UInt32(n(4)), requestTimeoutMs: UInt32(n(5)))
        case "buttonless": d = VerisenseDfu.buttonless()
        case "start": steps = try d!.start(n(0))
        case "received": steps = try d!.received(bytes(hex: f[3]), n(0))
        case "written": steps = try d!.written(id: UInt32(n(0)), ok: n(1) == 1, n(2))
        case "linklost": steps = try d!.linkLost(n(0))
        case "cancel": steps = try d!.cancel(n(0))
        case "tick": steps = try d!.tick(n(0))
        case "writesize": got = ["writesize\t\(d!.writeSize)"]
        case "attempts":
            attempts = VerisenseDfuAttempts(stage: f[2] == "enterdfumode" ? .enterDfuMode : .transfer, total: UInt32(n(1)))
            got = [attemptLine()]
        case "attemptfailed":
            let retry = attempts!.failed(
                VerisenseDfuOutcome(complete: n(0) == 1, cancelled: n(1) == 1, transient: n(2) == 1))
            got = [retry.map { "retry\t\($0.attempt)\t\($0.delayMs)\t\($0.status)" } ?? "retry\tnone", attemptLine()]
        default: throw TraceError.unknownCall(f[1])
        }
        if let steps {
            got = dfuStepLines(steps) + [d!.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
        }
        let end = nextCall(lines, after: i)
        try #require(got == Array(lines[i + 1..<end]), "the output of the call on line \(i + 1)")
        i = end
    }
}

// MARK: - The button mode in two parts (ABI 23)

/// What a press does to logging, by the code a trace writes (SHIMMER_BUTTON_LOGGING_*), and the
/// button modes by theirs (SHIMMER_BUTTON_MODE_*): the test's own tables, so that a case of the
/// binding's with the wrong code fails the replay.
let buttonLoggings: [ButtonLogging] = [.asBefore, .none, .singlePress, .doublePress]
let buttonModes: [ButtonMode] = [.legacy, .disabled, .singlePress, .doublePress, .doubleRecorded, .recorded]

/// A button mode trace through Configuration's button mode calls, each code turned into the
/// binding's types and back.
func replayButtonMode(_ lines: [String]) throws {
    var i = 1
    while i < lines.count {
        let f = lines[i].split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        try #require(f[0] == "call", "line \(i + 1)")
        let n = { (k: Int) -> Int in Int(f[k])! }
        let code = { (logging: ButtonLogging) -> Int in buttonLoggings.firstIndex(of: logging)! }
        let got: [String]
        switch f[1] {
        case "split":
            let parts = try Configuration.splitButtonMode(n(2))
            got = ["split\t\(parts.recordsPresses ? 1 : 0)\t\(code(parts.logging))"]
        case "join":
            let mode = Configuration.joinButtonMode(recordsPresses: n(2) != 0, logging: buttonLoggings[n(3)])
            got = ["join\t" + (mode.map { String(buttonModes.firstIndex(of: $0)!) } ?? "none")]
        case "canrecord":
            got = ["canrecord\t\(Configuration.canRecordPressesWith(buttonLoggings[n(2)]) ? 1 : 0)"]
        case "withrecording":
            let byte = try Configuration.withPressRecording(n(2), userButtonEnable: n(3) != 0)
            got = ["withrecording\t\(byte)"]
        case "options":
            got = Configuration.buttonLoggingOptions().map { "option\t\(code($0.logging))\t\($0.label)" }
        default:
            throw TraceError.unknownCall(f[1])
        }
        let end = nextCall(lines, after: i)
        try #require(got == Array(lines[i + 1..<end]), "the output of the call on line \(i + 1)")
        i = end
    }
}

// MARK: - Reconnecting after a lost link (ABI 33)

/// The trace's words for each reason, outcome and resume: the test's own tables, so that a case of
/// the binding's with the wrong code fails the replay.
let reconnectAbandonReasons: [Reconnector.AbandonReason: String] = [.timeout: "timeout", .cancelled: "cancelled"]
let reconnectOutcomes: [Reconnector.Outcome: String] = [
    .connected: "connected", .cancelled: "cancelled", .gaveUp: "gaveup",
]
let streamResumeActions: [StreamResumeAction: String] = [
    .none: "none", .startStreaming: "start", .startStreamingAndLogging: "startandlog",
]

/// A reconnect's actions, as trace lines.
func reconnectActionLines(_ actions: [Reconnector.Action]) -> [String] {
    actions.map { action in
        switch action {
        case .startAttempt(let attempt): return "action\tstart\t\(attempt)"
        case .abandonAttempt(let attempt, let reason):
            return "action\tabandon\t\(attempt)\t\(reconnectAbandonReasons[reason]!)"
        case .attemptFailed(let attempt, let timedOut, let nextDelayMs):
            let next = nextDelayMs.map { "\($0)" } ?? "none"
            return "action\tfailed\t\(attempt)\t\(timedOut ? 1 : 0)\t\(next)"
        case .closeLateLink(let attempt): return "action\tcloselate\t\(attempt)"
        case .finished(let outcome): return "action\tfinished\t\(reconnectOutcomes[outcome]!)"
        }
    }
}

/// A reconnect trace through Reconnector (made with the trace's policy), and its `resume` calls
/// through planStreamResume.
func replayReconnect(_ lines: [String]) throws {
    let p = lines[1].split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
    try #require(p[0] == "new", "line 2")
    let limit = { (v: String) -> Int64? in Int64(v)! < 0 ? nil : Int64(v)! }
    let policy = Reconnector.Policy(
        initialDelayMs: UInt64(p[1])!, retryDelayMs: UInt64(p[2])!, backoffFactor: Double(p[3])!,
        maxDelayMs: UInt64(p[4])!, attemptTimeoutMs: UInt64(p[5])!, settleMs: UInt64(p[6])!,
        maxAttempts: limit(p[7]).map { UInt32($0) }, maxDurationMs: limit(p[8]).map { UInt64($0) })
    let r = Reconnector(policy: policy, UInt64(p[9])!)
    var i = 2
    while i < lines.count {
        let f = lines[i].split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        try #require(f[0] == "call", "line \(i + 1)")
        let n = { (k: Int) -> Int64 in Int64(f[k + 2])! }
        let got: [String]
        if f[1] == "resume" {
            let known = { (v: Int64) -> Bool? in v < 0 ? nil : v != 0 }
            let action = planStreamResume(
                streamingBefore: n(0) != 0, sdLoggingBefore: n(1) != 0, streamingAfter: known(n(2)),
                sdLoggingAfter: known(n(3)))
            got = ["resume\t\(streamResumeActions[action]!)"]
        } else {
            let actions: [Reconnector.Action]
            switch f[1] {
            case "tick": actions = try r.tick(UInt64(n(0)))
            case "succeeded": actions = try r.attemptSucceeded(attempt: UInt32(n(0)), UInt64(n(1)))
            case "failed": actions = try r.attemptFailed(attempt: UInt32(n(0)), UInt64(n(1)))
            case "cancel": actions = try r.cancel()
            default: throw TraceError.unknownCall(f[1])
            }
            got = reconnectActionLines(actions) + [r.nextDeadline.map { "deadline\t\($0)" } ?? "deadline\tnone"]
        }
        let end = nextCall(lines, after: i)
        try #require(got == Array(lines[i + 1..<end]), "the output of the call on line \(i + 1)")
        i = end
    }
}
