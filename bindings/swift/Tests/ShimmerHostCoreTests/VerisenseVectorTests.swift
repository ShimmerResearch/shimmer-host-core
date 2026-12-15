// Every Verisense vector file (conformance/verisense; see conformance/README.md) replayed through the
// Swift binding: each call made through VerisenseMessages, VerisenseOperationalConfig,
// VerisenseDataStream, VerisenseDataFile, VerisenseDfu, VerisenseCalibration or
// VerisenseUtilities, and what it gave written back in the vectors' form, must be the file's lines
// exactly. Numbers are compared as their IEEE bits.

import Foundation
import ShimmerHostCore
import ShimmerVerisense
import Testing

let verisenseVectors = repository.appendingPathComponent("conformance/verisense")
let verisenseHeader = "shimmer-host-core-verisense-vectors\t1"

func vectorNames() -> [String] {
    let names = (try? FileManager.default.contentsOfDirectory(atPath: verisenseVectors.path)) ?? []
    return names.filter { $0.hasSuffix(".vectors") }.sorted()
}

/// The camel-case name of a vector's snake-case one: `read_status2` is `readStatus2`.
func camelCase(_ name: String) -> String {
    let words = name.split(separator: "_").map(String.init)
    let rest = words.dropFirst().map { word -> String in word.prefix(1).uppercased() + word.dropFirst() }
    return (words.first ?? "") + rest.joined()
}

/// A request by the name the vectors give it, through the method a host would call.
func verisenseRequest(_ m: VerisenseMessages, _ name: String, _ timeMs: Int64, _ data: Data) throws -> Data {
    switch name {
    case "write_time": return try m.writeTime(timeMs)
    case "write_production_config": return try m.writeProductionConfig(data)
    case "write_operational_config": return try m.writeOperationalConfig(data)
    case "read_ble_link_parameters": return try m.readBleLinkParameters(data.isEmpty ? nil : data)
    case "write_ble_link_optimisation": return try m.writeBleLinkOptimisation(data.isEmpty ? nil : data)
    default:
        let request = try #require(VerisenseRequest.allCases.first { String(describing: $0) == camelCase(name) })
        return try m.request(request)
    }
}

/// A refusal as the vectors write it; anything else is thrown on.
func refusedLine(_ error: Error) throws -> String {
    guard let e = error as? ShimmerLibraryError, case .refused(let why) = e else { throw error }
    return "refused\t" + why
}

/// A change's outcome as the vectors write it: ok and its notes, or why it was refused; the bytes.
func changedLines(_ c: VerisenseOperationalConfig, _ change: () throws -> [String]) throws -> [String] {
    var lines: [String]
    do {
        let notes = try change()
        lines = ["ok"] + notes.map { "note\t" + $0 }
    } catch {
        lines = [try refusedLine(error)]
    }
    return lines + ["bytes\t" + hex(c.bytes)]
}

/// Two lowercase hex digits.
func hexByte(_ b: UInt8) -> String {
    hex(Data([b]))
}

/// A record's fields as the vectors write them.
func fieldLines(_ record: FieldRecord) -> [String] {
    record.fields.map { field -> String in
        switch field.value {
        case .number(let n): return "number\t" + field.key + "\t" + bits(n)
        case .text(let t): return "text\t" + field.key + "\t" + t
        }
    }
}

/// Doubles as the vectors write them, separated by spaces.
func allBits(_ values: [Double]) -> String {
    values.map(bits).joined(separator: " ")
}

/// A block as the vectors write it: its fields, its channels, its times, its values channel by
/// channel.
func blockLines(_ b: VerisenseDataBlock) -> [String] {
    var lines = fieldLines(b.fields)
    for c in b.channels {
        lines.append("channel\t" + c.name + "\t" + c.units + (c.hasRaw ? "\t1" : "\t0"))
    }
    lines.append("times\t" + allBits(b.times))
    lines.append("calibrated\t" + allBits(b.calibrated.flatMap { $0 }))
    lines.append("raw\t" + allBits(b.raw.flatMap { $0 }))
    return lines
}

/// A file as the vectors write it: each payload's fields and blocks, then each problem's fields.
func fileLines(_ i: Int, _ f: VerisenseDataFile) -> [String] {
    var lines = ["file\t\(i)"]
    for (p, payload) in f.payloads.enumerated() {
        lines.append("payload\t\(p)")
        lines += fieldLines(payload.fields)
        for (n, block) in payload.blocks.enumerated() {
            lines.append("block\t\(n)")
            lines += blockLines(block)
        }
    }
    for (k, problem) in f.problems.enumerated() {
        lines.append("problem\t\(k)")
        lines += fieldLines(problem)
    }
    return lines
}

/// One file's objects: the messages for the whole file, a configuration from each config call to
/// the next, a stream from each stream call, and the files read since each files call.
final class VerisenseReplay {
    let m = VerisenseMessages()
    var config: VerisenseOperationalConfig?
    var stream: VerisenseDataStream?
    var files: [Data] = []
    /// The calibration a parse or seed last read (nil after a refusal), and the one the files read with.
    var calibration: VerisenseCalibration?
    var filesCalibration: VerisenseCalibration?

    func run(_ call: [String]) throws -> [String] {
        switch call[1] {
        case "request":
            do {
                let built = try verisenseRequest(m, call[2], Int64(call[3])!, bytes(hex: call[4]))
                return ["request\t" + hex(built)]
            } catch {
                return [try refusedLine(error)]
            }
        case "receive":
            var lines: [String] = []
            for r in try m.receive(bytes(hex: call[2])) {
                switch r {
                case .message(let header, let payload):
                    lines.append("message\t" + hexByte(header) + "\t" + hex(payload))
                case .dropped(let n):
                    lines.append("dropped\t\(n)")
                }
            }
            return lines
        case "reset":
            try m.reset()
            return []
        case "payload":
            let kind = try #require(
                VerisensePayloadKind.allCases.first { String(describing: $0) == camelCase(call[2]) })
            let p: VerisensePayload
            do {
                p = try m.parsePayload(kind, bytes(hex: call[3]))
            } catch {
                return [try refusedLine(error)]
            }
            var lines: [String] = []
            for (i, record) in ([p.fields] + p.entries).enumerated() {
                lines.append("record\t\(i)")
                for field in record.fields {
                    switch field.value {
                    case .number(let n): lines.append("number\t" + field.key + "\t" + bits(n))
                    case .text(let t): lines.append("text\t" + field.key + "\t" + t)
                    }
                }
            }
            return lines
        case "crccheck":
            return [VerisenseMessages.crcCheck(bytes(hex: call[2])) ? "crccheck\t1" : "crccheck\t0"]
        case "config":
            config = nil
            let n = call[2..<7].map { Int($0)! }
            let board = VerisenseBoard(
                hardwareMajor: n[0], hardwareMinor: n[1], firmwareMajor: n[2], firmwareMinor: n[3],
                firmwareInternal: n[4])
            guard let c = try? VerisenseOperationalConfig(bytes(hex: call[7]), board: board) else {
                return ["config\tnone"]
            }
            config = c
            var lines = ["bytes\t" + hex(c.bytes)]
            for s in c.settings {
                let value = try c.get(s.key)
                lines.append("setting\t" + s.key + "\t" + s.label + "\t\(value)")
                for o in s.options {
                    lines.append("option\t\(o.value)\t" + o.label)
                }
            }
            for key in c.sensors {
                let on = try c.sensorEnabled(key)
                lines.append("sensor\t" + key + (on ? "\t1" : "\t0"))
            }
            return lines
        case "set":
            let c = try #require(config)
            return try changedLines(c) { try c.set(call[2], to: Int64(call[3])!) }
        case "get":
            let c = try #require(config)
            do {
                let value = try c.get(call[2])
                return ["value\t\(value)"]
            } catch {
                return [try refusedLine(error)]
            }
        case "sensor":
            let c = try #require(config)
            return try changedLines(c) { try c.setSensorEnabled(call[2], call[3] == "1") }
        case "ppgneedshub":
            let c = try #require(config)
            return ["ppgneedshub\t\(c.ppgNeedsAlgorithmHub ? 1 : 0)"]
        case "hubissues":
            let c = try #require(config)
            let issues = c.algorithmHubIssues()
            return ["issues\t\(issues.count)"] + issues.map { "issue\t\($0.key)\t\($0.message)" }
        case "stream":
            let n = call[2..<7].map { Int($0)! }
            let board = VerisenseBoard(
                hardwareMajor: n[0], hardwareMinor: n[1], firmwareMajor: n[2], firmwareMinor: n[3],
                firmwareInternal: n[4])
            let made = try VerisenseOperationalConfig(bytes(hex: call[7]), board: board)
            stream = VerisenseDataStream(made)
            return []
        case "decode":
            let s = try #require(stream)
            do {
                let block = try s.decode(bytes(hex: call[2]))
                return blockLines(block)
            } catch {
                return [try refusedLine(error)]
            }
        case "files":
            files = []
            filesCalibration = nil
            return []
        case "read":
            files.append(bytes(hex: call[2]))
            let file = VerisenseDataFile.read(files[files.count - 1], calibration: filesCalibration)
            return fileLines(files.count - 1, file)
        case "recover":
            return VerisenseDataFile.recoverRtc(files, calibration: filesCalibration).enumerated().flatMap {
                fileLines($0.offset, $0.element)
            }
        default:
            if let lines = try runAbi19(self, call) { return lines }
            if let lines = try runUtilities(call) { return lines }
            Issue.record("unknown call \(call[1])")
            return []
        }
    }
}

@Test func thereAreVerisenseVectors() {
    #expect(vectorNames().count == 9)
}

@Test(arguments: vectorNames())
func verisenseVectorsReplayIdentically(_ name: String) throws {
    let lines = try String(contentsOf: verisenseVectors.appendingPathComponent(name), encoding: .utf8)
        .split(separator: "\n").map(String.init)
    try #require(lines[0] == verisenseHeader)
    let replay = VerisenseReplay()
    var i = 1
    while i < lines.count {
        let call = lines[i].split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        try #require(call[0] == "call", "line \(i + 1)")
        let end = nextCall(lines, after: i)
        let got = try replay.run(call)
        try #require(got == Array(lines[i + 1..<end]), "the output of the call on line \(i + 1)")
        i = end
    }
}

// MARK: - The firmware update's way in and the calibration blob (ABI 20)

/// A calibration as the vectors write it: its bytes, its header's values, each block's values and
/// data.
func calibrationLines(_ c: VerisenseCalibration) -> [String] {
    let h = c.header
    let header = [
        h.formatVersion, h.board.hardwareMajor, h.board.hardwareMinor, h.board.firmwareMajor, h.board.firmwareMinor,
        h.board.firmwareInternal, h.reserved,
    ].map(Double.init)
    var lines = ["bytes\t" + hex(c.bytes), "header\t" + allBits(header)]
    for (i, b) in c.blocks.enumerated() {
        let values = [Double(b.sensorId), Double(b.range), Double(b.quality), Double(b.timeS)]
        lines.append("block\t\(i)\t" + allBits(values) + "\t" + hex(b.data))
    }
    return lines
}

/// The ABI 20 calls of the vectors; nil for another.
func runAbi19(_ replay: VerisenseReplay, _ call: [String]) throws -> [String]? {
    let n = { (k: Int) -> Int in Int(call[k])! }
    switch call[1] {
    case "usbdfurefused":
        return [VerisenseDfu.usbDfuRefused(header: UInt8(call[2], radix: 16)!) ? "usbdfurefused\t1" : "usbdfurefused\t0"]
    case "calibration":
        replay.calibration = nil
        return []
    case "parsecalibration":
        replay.calibration = nil
        do {
            let c = try VerisenseCalibration(bytes(hex: call[2]))
            replay.calibration = c
            return calibrationLines(c)
        } catch {
            return [try refusedLine(error)]
        }
    case "seed":
        let c = try VerisenseCalibration(
            seedFor: VerisenseBoard(
                hardwareMajor: n(2), hardwareMinor: n(3), firmwareMajor: n(4), firmwareMinor: n(5),
                firmwareInternal: n(6)))
        replay.calibration = c
        return calibrationLines(c)
    case "imu":
        guard let imu = replay.calibration?.imu(sensorId: UInt16(n(2)), range: n(3)) else { return ["imu\tnone"] }
        return ["imu\t" + allBits(imu.bias + imu.sensitivity + imu.alignment)]
    case "calibrationcrc":
        return ["crc\t\(VerisenseCalibration.crc(bytes(hex: call[2])))"]
    case "calibrationsensors":
        let ids = VerisenseCalibration.sensors(hardwareMajor: n(2), hardwareMinor: n(3)).map(String.init)
        return [(["sensors"] + [ids.joined(separator: "\t")]).joined(separator: "\t")]
    case "hasblob":
        let has = VerisenseCalibration.firmwareHasBlob(major: n(2), minor: n(3), internal: n(4))
        return [has ? "hasblob\t1" : "hasblob\t0"]
    case "streamcalibration":
        try #require(replay.stream).setCalibration(call[2] == "1" ? replay.calibration : nil)
        return []
    case "filescalibration":
        replay.filesCalibration = call[2] == "1" ? replay.calibration : nil
        return []
    default:
        return nil
    }
}

// MARK: - A host's utilities (ABI 23)

/// The ABI 23 calls of the vectors, a host's utilities through VerisenseUtilities, each one line;
/// nil for another.
func runUtilities(_ call: [String]) throws -> [String]? {
    let n = { (k: Int) -> Int in Int(call[k])! }
    let ms = { (k: Int) -> Int64 in Int64(call[k])! }
    // The text a call gave, or why the library refused it.
    func given(_ what: String, _ f: () throws -> String) throws -> String {
        do {
            let text = try f()
            return what + "\t" + text
        } catch {
            return try refusedLine(error)
        }
    }
    // The text a call gave, or none.
    func maybe(_ what: String, _ text: String?) -> String {
        what + "\t" + (text ?? "none")
    }
    switch call[1] {
    case "pairingpin":
        return try [given("pin") { try VerisenseUtilities.pairingPin(call[2]) }]
    case "defaultpasskey":
        return [maybe("passkey", VerisenseUtilities.defaultPasskeyForId(call[2]))]
    case "parsename":
        guard let name = VerisenseUtilities.parseAdvertisedName(call[2]) else { return ["name\tnone"] }
        return ["name\t" + [name.prefix, name.passkeyId, name.uniqueId].joined(separator: "\t")]
    case "buildname":
        let name = VerisenseUtilities.buildAdvertisedName(prefix: call[2], passkeyId: call[3], uniqueId: call[4])
        return [maybe("name", name)]
    case "macid":
        return [maybe("macid", VerisenseUtilities.macIdFromName(call[2]))]
    case "filetag":
        return ["filetag\t" + VerisenseUtilities.deviceFileTag(call[2])]
    case "binaryfilename":
        return try [given("filename") {
            try VerisenseUtilities.uploadBinaryFileName(uploadTimeMs: ms(2), firstPayloadIndex: n(3))
        }]
    case "calibrationfilename":
        return try [given("filename") {
            try VerisenseUtilities.calibrationFileName(readTimeMs: ms(2), calibrationCrc: n(3))
        }]
    case "csvfilename":
        return try [given("filename") {
            try VerisenseUtilities.parsedCsvFileName(startTimeMs: ms(2), dataSource: call[3], firstPayloadIndex: n(4))
        }]
    case "folders":
        let folders = [
            VerisenseUtilities.binaryFiles, VerisenseUtilities.calibrationParameters,
            VerisenseUtilities.sensorCalibration,
        ]
        return ["folders\t" + folders.joined(separator: "\t")]
    case "sensorfolders":
        return try [given("segments") {
            try VerisenseUtilities.sensorFolderSegments(trialId: call[2], participantId: call[3], sensorUniqueId: call[4])
                .joined(separator: "\t")
        }]
    case "duplicate":
        return try [given("filename") { try VerisenseUtilities.applyDuplicateSuffix(call[2], duplicateIndex: n(3)) }]
    case "nextavailable":
        // The names already there, each a field of its own after the file's name.
        let existing = Array(call[3...])
        return try [given("filename") { try VerisenseUtilities.nextAvailableDuplicateFileName(call[2], existing: existing) }]
    case "chargerstatus":
        let text = try VerisenseUtilities.chargerStatusText(
            hardwareMajor: n(2), hardwareMinor: n(3), hardwareInternal: n(4), statusValue: n(5))
        return ["charger\t" + text]
    case "firmwaretext":
        return try [given("firmware") { try VerisenseUtilities.firmwareVersionText(major: n(2), minor: n(3), internal: n(4)) }]
    default:
        return nil
    }
}
