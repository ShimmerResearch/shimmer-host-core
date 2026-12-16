// shimmer-hil: the hardware-in-the-loop suite (hil/README.md) through the Swift binding, over BLE
// with CoreBluetooth, on real Shimmer3 and Shimmer3R units. The default items change nothing on a
// unit; config.sampling_rate is an explicit InfoMem-write item. The report is the Python suite's
// format, in hil/out/<time>-swift/report.json.
//
//     swift run -c release shimmer-hil Shimmer3R-86F8 Shimmer3-3E36:2
//     swift run -c release shimmer-hil --items stream.rest,link.data_rate Shimmer3R-86F8
//
// A unit is named as it advertises; after a colon, its accel_tolerance_ms2 (the rig file's key),
// for one holding only its default calibration. Units lying still, connected to nothing else.

import Foundation
import ShimmerHostCore
import ShimmerLogAndStream

setvbuf(stdout, nil, _IOLBF, 0)  // each line as it comes, also into a pipe

let settleS = 8.0  // the rest between links: hil/SPEC.md, as the Python HIL's SETTLE_S
let volts = 3.0...4.5

typealias Item = (id: String, run: (Unit, @escaping (String) -> Void) async throws -> [String])

let items: [Item] = [
    ("smoke.quick", { unit, say in
        var problems: [String] = []
        _ = try await withHost(unit, say) { h in
            let before = h.events.count
            try h.apply(h.p.readBattery())
            guard try await h.run(seconds: 5, until: { h.events.dropFirst(before).contains { $0.type == .battery } }),
                let battery = h.events.dropFirst(before).compactMap(\.battery).first
            else {
                problems.append("no battery reply")
                return []
            }
            if !volts.contains(battery.volts) {
                problems.append(String(format: "battery %.2f V outside 3.0-4.5 V", battery.volts))
            }
            for number in 1...2 {
                let f = figures(try await h.streamFor(5), unit.platform)
                problems += failures(f, maxLossPercent: 20, maxSilenceS: 2, accelToleranceMs2: nil)
                    .map { "stream \(number): \($0)" }
                say("battery \(String(format: "%.2f", battery.volts)) V; stream \(number): \(f.summary); stop returned READY")
            }
            return []
        }
        return problems
    }),
    ("config.sampling_rate", { unit, say in
        // Explicit opt-in: never stream on a link that wrote InfoMem.  Each write is proved by a
        // clean reconnect, and restoration follows exactly the same sequence.
        let (originalRate, originalChannels) = try await withHost(unit, say) { h in
            (h.p.samplingRate, h.p.channels.map(\.name))
        }
        var problems: [String] = []

        func write(_ rate: Double) async throws -> (Bool, Double, String) {
            try await withHost(unit, say) { h in
                try await h.setSamplingRate(rate)
            }
        }
        func verify(_ rate: Double, label: String) async throws {
            let actual = try await withHost(unit, say) { h in
                (h.p.samplingRate, h.p.channels.map(\.name))
            }
            let (actualRate, actualChannels) = actual
            say("fresh verify \(label): \(actualRate) Hz")
            if abs(actualRate - rate) > 0.005 * rate { problems.append("asked \(rate) Hz, fresh link has \(actualRate) Hz") }
            if actualChannels != originalChannels { problems.append("\(label) changed its channels") }
        }

        do {
            for rate in [51.2, 256.0, 512.0] {
                let (complete, reported, message) = try await write(rate)
                say("write \(rate) Hz: \(message)")
                if !complete { problems.append("\(rate) Hz not written: \(message)"); continue }
                if abs(reported - rate) > 0.005 * rate { problems.append("asked \(rate) Hz, write reported \(reported) Hz") }
                try await verify(rate, label: "\(rate) Hz")
            }
        } catch {
            problems.append("configuration sequence: \(error)")
        }
        do {
            let (complete, _, message) = try await write(originalRate)
            say("restore \(originalRate) Hz: \(message)")
            if !complete { problems.append("its own \(originalRate) Hz was not restored: \(message)") }
            try await verify(originalRate, label: "restore")
        } catch {
            problems.append("restoration sequence: \(error)")
        }
        return problems
    }),
    ("stream.rest", { unit, say in
        try await withHost(unit, say) { h in
            let f = figures(try await h.streamFor(20), unit.platform)
            say(f.summary)
            return failures(f, accelToleranceMs2: unit.accelToleranceMs2)
        }
    }),
    ("link.start_on_connected", { unit, say in
        // Started the moment the library says READY, as an app does that starts on that state
        // change: open() returns before the host takes in another byte.
        try await withHost(unit, say) { h in
            let handshake = h.events
            let channels = h.p.channels.count, rate = h.p.samplingRate
            let readyAt = h.events.count
            let stream = try await h.streamFor(10)
            let ready = handshake.firstIndex { $0.type == .stateChanged && $0.state == .ready }!
            let withReady = handshake.dropFirst(ready + 1).prefix(1).map { "\($0.type)" }
            let after = h.events[readyAt...]
            let streaming = after.firstIndex { $0.type == .stateChanged && $0.state == .streaming } ?? after.endIndex
            let stray = after[..<streaming].filter { $0.type == .discarded || $0.type == .error }
                .map { "\($0.type): \($0.message ?? "")" }
            let f = figures(stream, unit.platform)
            say("started on READY (\(channels) channels, \(rate) Hz known); \(f.summary)")
            var problems = failures(f, accelToleranceMs2: unit.accelToleranceMs2)
            if withReady != ["initialised"] {
                problems.append("READY did not come with INITIALISED (next: \(withReady.first ?? "nothing"))")
            }
            if channels == 0 || rate.isNaN {
                problems.append("READY came before the channels and rate were known")
            }
            if !stray.isEmpty {
                problems.append("between READY and streaming: \(stray.joined(separator: "; "))")
            }
            return problems
        }
    }),
    ("stream.in_stream", { unit, say in
        // The battery and the status read while streaming, their replies taken from among the
        // data packets (DEV-1268).
        try await withHost(unit, say) { h in
            let before = h.events.count
            var askedAt = 0
            let stream = try await h.streamFor(10) { h in
                askedAt = h.events.count
                try h.apply(h.p.readBattery())
                try h.apply(h.p.readStatus())
            }
            let replies = h.events[askedAt...]
            let battery = replies.compactMap(\.battery).first
            let status = replies.first { $0.type == .status }
            let discarded = h.events[before...].filter { $0.type == .discarded }.compactMap(\.message)
            let f = figures(stream, unit.platform)
            say(f.summary)
            var problems = failures(f, accelToleranceMs2: unit.accelToleranceMs2)
            if let battery {
                say(String(format: "battery %.2f V, %.0f %%", battery.volts, battery.percent))
                if !volts.contains(battery.volts) {
                    problems.append(String(format: "battery %.2f V, outside 3.0-4.5 V", battery.volts))
                }
            } else {
                problems.append("no battery reply while streaming")
            }
            if let status {
                say("status: \(status.message ?? "")")
                if status.status?.streaming != true {
                    problems.append("the status read while streaming does not say streaming")
                }
            } else {
                problems.append("no status reply while streaming")
            }
            if !discarded.isEmpty {
                problems.append("discarded while streaming: \(discarded.joined(separator: "; "))")
            }
            return problems
        }
    }),
    ("link.data_rate", { unit, say in
        // The firmware's data-rate test (SET_DATA_RATE_TEST), measured by the library.
        try await withHost(unit, say) { h in
            let (rate, message) = try await h.dataRateTest(durationMs: 5000)
            say(message)
            var problems: [String] = []
            if !rate.complete { problems.append(message) }
            if rate.missingPackets != 0 || rate.droppedBytes != 0 { problems.append(message) }
            return problems
        }
    }),
    ("link.reconnect_loop", { unit, say in
        // Connect, stream 5 s and close, five times over: each cycle a fresh link and protocol.
        var problems: [String] = []
        for n in 1...5 {
            do {
                let p = try await withHost(unit, say) { h in
                    let f = figures(try await h.streamFor(5), unit.platform)
                    say("cycle \(n): \(f.summary)")
                    return failures(f, accelToleranceMs2: unit.accelToleranceMs2)
                }
                problems += p.map { "cycle \(n): \($0)" }
            } catch {
                return problems + ["cycle \(n) of 5: \(error)"]
            }
            if n < 5 { try await Task.sleep(nanoseconds: UInt64(settleS * 1e9)) }
        }
        say("5 cycles connected, streamed 5 s and closed")
        return problems
    }),
]

var identities: [String: String] = [:]

/// Opens a host on the unit, runs `body` on it, and closes it whatever happens.
@MainActor
func withHost<T>(_ unit: Unit, _ say: @escaping (String) -> Void, _ body: (Host) async throws -> T) async throws -> T
{
    let h = Host(unit, say: say)
    do {
        try await h.open()
        identities[unit.name] = h.initialised
        let problems = try await body(h)
        await h.close()
        return problems
    } catch {
        await h.close()
        throw error
    }
}

// MARK: The run

var arguments = Array(CommandLine.arguments.dropFirst())
var only: Set<String>?
if let i = arguments.firstIndex(of: "--items"), i + 1 < arguments.count {
    only = Set(arguments[i + 1].split(separator: ",").map(String.init))
    arguments.removeSubrange(i...i + 1)
}
let units = arguments.map { spec -> Unit in
    let parts = spec.split(separator: ":", maxSplits: 1).map(String.init)
    let platform = parts[0].hasPrefix("Shimmer3R") ? "shimmer3r" : "shimmer3"
    return Unit(name: parts[0], platform: platform, accelToleranceMs2: parts.count > 1 ? Double(parts[1]) : 1)
}
guard !units.isEmpty else {
    print("usage: shimmer-hil [--items a,b] Shimmer3R-86F8 Shimmer3-3E36:2")
    exit(2)
}

let rank = ["pass": 0, "not_covered": 1, "fail": 2]
var results: [String: (status: String, notes: [String], runs: Int)] = [:]
let started = Date()
print("shimmer-host-core \(libraryVersion()) (ABI \(libraryAbiVersion())), Swift binding, BLE")

for unit in units {
    // The items asked for; with none named, all but the opt-in configuration write.
    for item in items where only?.contains(item.id) ?? (item.id != "config.sampling_rate") {
        try await Task.sleep(nanoseconds: UInt64(settleS * 1e9))  // a unit takes a moment to accept the next link
        print("\n\(item.id) on \(unit.name)")
        var log: [String] = []
        let say = { (line: String) in
            log.append(line)
            print("  \(line)")
        }
        let status: String
        let note: String
        do {
            let problems = try await item.run(unit, say)
            status = problems.isEmpty ? "pass" : "fail"
            note = "\(unit.name) ble: " + (problems.isEmpty ? (log.last ?? "") : problems.joined(separator: "; "))
        } catch {
            status = "fail"
            note = "\(unit.name) ble: \(error)"
        }
        print("  \(status.uppercased()): \(note)")
        var r = results[item.id] ?? ("pass", [], 0)
        r.runs += 1
        if rank[status]! > rank[r.status]! { r.status = status }
        r.notes.append(note)
        results[item.id] = r
    }
}

// MARK: The report, in the Python suite's format

func git(_ args: String...) -> String {
    let process = Process()
    process.executableURL = URL(fileURLWithPath: "/usr/bin/git")
    process.arguments = ["-C", repository.path] + args
    let pipe = Pipe()
    process.standardOutput = pipe
    process.standardError = Pipe()
    try? process.run()
    process.waitUntilExit()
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
let commit = git("rev-parse", "HEAD") + (git("status", "--porcelain", "--untracked-files=no").isEmpty ? "" : "+dirty")
let report: [String: Any] = [
    "schema": "shimmer-host-core-hil-report/1",
    "kind": "automated",
    "binding": "swift",
    "subject": "shimmer-host-core",
    "commit": commit,
    "library": ["version": libraryVersion(), "abi": libraryAbiVersion(), "binding": "swift"],
    "os": "macOS \(ProcessInfo.processInfo.operatingSystemVersionString)",
    // Never the host's name or the user's: hil/SPEC.md.
    "bench": "unnamed",
    "operator": "",
    "created": iso.string(from: Date()),
    "duration_s": Int(Date().timeIntervalSince(started).rounded()),
    "units": units.map {
        ["name": $0.name, "platform": $0.platform, "transports": ["ble"], "identity": identities[$0.name] ?? NSNull()]
            as [String: Any]
    },
    "results": results.keys.sorted().map { id -> [String: Any] in
        let r = results[id]!
        return ["id": id, "status": r.status, "runs": r.runs, "note": String(r.notes.joined(separator: "; ").prefix(2000))]
    },
]
try FileManager.default.createDirectory(at: out, withIntermediateDirectories: true)
let json = try JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys])
try json.write(to: out.appendingPathComponent("report.json"))

print("")
for id in results.keys.sorted() {
    let r = results[id]!
    print("\(r.status.uppercased().padding(toLength: 11, withPad: " ", startingAt: 0)) \(id) (\(r.runs) run(s))")
}
print("report: \(out.appendingPathComponent("report.json").path)")
exit(results.values.contains { $0.status == "fail" } ? 1 : 0)
