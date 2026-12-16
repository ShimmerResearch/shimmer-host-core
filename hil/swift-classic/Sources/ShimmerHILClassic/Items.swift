// The items, as the Python suite makes them (hil/test_*.py), with its ids, sequences and limits.
// Each opens its own links and closes them; a unit rests settleS between links.

import ClassicHILCore
import Foundation
import ShimmerHostCore
import ShimmerLogAndStream

/// Between two links, a unit's rest: the Python suite's SETTLE_S.
let settleS = 8.0
let volts = 3.0...4.5

typealias Say = (String) -> Void

/// The links a run opens, and what their handshakes said of each unit.
final class Bench {
    private(set) var records: [String: UnitRecord] = [:]
    /// Why the last link did not close cleanly; nil if it did.
    private(set) var lastCloseProblem: String?

    init(_ units: [HilUnit]) {
        for u in units {
            records[u.name] = UnitRecord(name: u.name, platform: u.platform, port: u.port)
        }
    }

    /// Opens a host on the unit, runs `body` on it, and closes it whatever happens.
    func withHost<T>(_ unit: HilUnit, _ say: @escaping Say, _ body: (ClassicHost) throws -> T) throws -> T {
        let h = ClassicHost(unit, say: say)
        defer {
            h.close()
            lastCloseProblem = h.closeProblem
        }
        try h.open()
        records[unit.name] = UnitRecord(
            name: unit.name, platform: h.platform, port: unit.port, mac: h.p.macAddress, identity: h.initialised,
            firmware: h.p.deviceIdentity?.description)
        return try body(h)
    }
}

typealias ItemRun = (Bench, HilUnit, @escaping Say) throws -> [String]

/// Each item the runner makes, by its id: the problems it found, empty for a pass.
let itemRuns: [String: ItemRun] = [
    "smoke.quick": smokeQuick,
    "stream.rest": streamRest,
    "classic.idle_start": idleStart,
    "link.start_on_connected": startOnConnected,
    "stream.in_stream": inStream,
    "link.data_rate": dataRate,
    "link.reconnect_loop": reconnectLoop,
    "config.sampling_rate": configSamplingRate,
    "stream.rollover": rollover,
]

/// smoke.quick: identity, battery, stream 5 s, stop, stream 5 s again, on one link; a connectivity
/// smoke's 20 % loss and 2 s silence (hil/test_quick_ble.py).
func smokeQuick(_ b: Bench, _ unit: HilUnit, _ say: @escaping Say) throws -> [String] {
    try b.withHost(unit, say) { h in
        let before = h.events.count
        try h.apply(h.p.readBattery())
        guard try h.run(seconds: 5, until: { h.events.dropFirst(before).contains { $0.type == .battery } }),
            let battery = h.events.dropFirst(before).compactMap({ $0.battery }).first
        else {
            return ["no battery reply"]
        }
        var problems: [String] = []
        if !volts.contains(battery.volts) {
            problems.append(String(format: "battery %.2f V outside 3.0-4.5 V", battery.volts))
        }
        for number in 1...2 {
            let f = figures(try h.streamFor(5), h.platform)
            problems += failures(f, maxLossPercent: 20, maxSilenceS: 2, accelToleranceMs2: nil)
                .map { "stream \(number): \($0)" }
            say(
                "\(h.initialised ?? ""); battery \(String(format: "%.2f", battery.volts)) V; stream \(number): "
                    + "\(f.summary); stop returned READY")
        }
        return problems
    }
}

/// stream.rest: 20 s at the unit's own configuration, lying still (hil/test_stream.py).
func streamRest(_ b: Bench, _ unit: HilUnit, _ say: @escaping Say) throws -> [String] {
    try b.withHost(unit, say) { h in
        let f = figures(try h.streamFor(20), h.platform)
        say(f.summary)
        return failures(f, accelToleranceMs2: unit.accelToleranceMs2)
    }
}

/// classic.idle_start: 40 s connected and idle, then START_STREAMING, within 500 ms
/// (hil/test_idle.py). The library's status poll keeps a quiet Classic link answering promptly.
func idleStart(_ b: Bench, _ unit: HilUnit, _ say: @escaping Say) throws -> [String] {
    let idleS = 40.0
    let limitS = 0.5
    return try b.withHost(unit, say) { h in
        try h.run(seconds: idleS)
        let started = monotonicSeconds()
        try h.apply(h.p.startStreaming())
        let ok = try h.run(seconds: 5, until: { try h.p.state == .streaming })
        let took = monotonicSeconds() - started
        if ok {
            try h.apply(h.p.stopStreaming())
            try h.run(seconds: 5, until: { try h.p.state == .ready })
        }
        say(String(format: "START_STREAMING after %.0f s idle took %.0f ms", idleS, took * 1000))
        if !ok {
            return [String(format: "streaming did not start after %.0f s idle", idleS)]
        }
        if took >= limitS {
            return [String(format: "START_STREAMING took %.0f ms after %.0f s idle", took * 1000, idleS)]
        }
        return []
    }
}

/// link.start_on_connected: streaming started the moment the library says READY, and 10 s of it
/// (hil/test_start_on_connected.py). open() returns before the host takes in another byte.
func startOnConnected(_ b: Bench, _ unit: HilUnit, _ say: @escaping Say) throws -> [String] {
    try b.withHost(unit, say) { h in
        let handshake = h.events
        let channels = h.p.channels.count
        let rate = h.p.samplingRate
        let readyAt = h.events.count
        let stream = try h.streamFor(10)
        var withReady: [String] = []
        if let ready = handshake.firstIndex(where: { $0.type == .stateChanged && $0.state == .ready }) {
            withReady = handshake.dropFirst(ready + 1).prefix(1).map { "\($0.type)" }
        }
        let after = h.events[readyAt...]
        let streaming = after.firstIndex { $0.type == .stateChanged && $0.state == .streaming } ?? after.endIndex
        let stray = after[..<streaming].filter { $0.type == .discarded || $0.type == .error }
            .map { "\($0.type): \($0.message ?? "")" }
        let f = figures(stream, h.platform)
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
}

/// stream.in_stream: the battery and the status read halfway through a 10 s stream, their replies
/// taken from among the data packets (hil/test_in_stream.py, DEV-1268).
func inStream(_ b: Bench, _ unit: HilUnit, _ say: @escaping Say) throws -> [String] {
    try b.withHost(unit, say) { h in
        let before = h.events.count
        var askedAt = h.events.count
        let stream = try h.streamFor(10) { h in
            askedAt = h.events.count
            try h.apply(h.p.readBattery())
            try h.apply(h.p.readStatus())
        }
        let replies = h.events[askedAt...]
        let battery = replies.compactMap({ $0.battery }).first
        let status = replies.first { $0.type == .status }
        let discarded = h.events[before...].filter { $0.type == .discarded }.compactMap { $0.message }
        let f = figures(stream, h.platform)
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
}

/// link.data_rate: the firmware's data-rate test, 5 s, measured by the library
/// (hil/test_data_rate.py). No rig file here, so no baseline to hold it to.
func dataRate(_ b: Bench, _ unit: HilUnit, _ say: @escaping Say) throws -> [String] {
    try b.withHost(unit, say) { h in
        let (rate, message) = try h.dataRateTest(durationMs: 5000)
        say(message)
        if !rate.complete || rate.missingPackets != 0 || rate.droppedBytes != 0 {
            return [message]
        }
        return []
    }
}

/// link.reconnect_loop: connect, stream 5 s and close, five times, the unit resting between links
/// (hil/test_reconnect.py).
func reconnectLoop(_ b: Bench, _ unit: HilUnit, _ say: @escaping Say) throws -> [String] {
    let cycles = 5
    var problems: [String] = []
    for n in 1...cycles {
        do {
            let found = try b.withHost(unit, say) { h -> [String] in
                let f = figures(try h.streamFor(5), h.platform)
                say("cycle \(n): \(f.summary)")
                return failures(f, accelToleranceMs2: unit.accelToleranceMs2)
            }
            problems += found.map { "cycle \(n): \($0)" }
        } catch {
            return problems + ["cycle \(n) of \(cycles): \(error)"]
        }
        if let unclosed = b.lastCloseProblem {
            problems.append("cycle \(n): the link did not close cleanly (\(unclosed))")
        }
        if n < cycles {
            Thread.sleep(forTimeInterval: settleS)
        }
    }
    say("\(cycles) cycles connected, streamed 5 s and closed")
    return problems
}

/// config.sampling_rate, only with --write: for each rate, write it, disconnect, verify it on a
/// fresh link; then restore the unit's own rate by the same sequence, whatever happened before
/// (hil/test_config.py). Never a stream on a link that wrote InfoMem.
func configSamplingRate(_ b: Bench, _ unit: HilUnit, _ say: @escaping Say) throws -> [String] {
    func configured() throws -> (Double, [String]) {
        try b.withHost(unit, say) { h in (h.p.samplingRate, h.p.channels.map { $0.name }) }
    }
    func write(_ rate: Double) throws -> (Bool, Double, String) {
        Thread.sleep(forTimeInterval: settleS)
        return try b.withHost(unit, say) { h in try h.setSamplingRate(rate) }
    }
    func verify() throws -> (Double, [String]) {
        Thread.sleep(forTimeInterval: settleS)
        return try configured()
    }

    let (ownRate, ownChannels) = try configured()
    var problems: [String] = []
    do {
        for rate in [51.2, 256.0, 512.0] {
            let (complete, reported, message) = try write(rate)
            say("write \(rate) Hz: \(message)")
            if !complete {
                problems.append("\(rate) Hz not written: \(message)")
                continue
            }
            if abs(reported - rate) > 0.005 * rate {
                problems.append("asked \(rate) Hz, write reported \(reported) Hz")
            }
            let (verifiedRate, verifiedChannels) = try verify()
            say("fresh verify \(rate) Hz: \(verifiedRate) Hz")
            if abs(verifiedRate - rate) > 0.005 * rate {
                problems.append("asked \(rate) Hz, fresh link has \(verifiedRate) Hz")
            }
            if verifiedChannels != ownChannels {
                problems.append("\(rate) Hz changed its channels")
            }
        }
    } catch {
        problems.append("configuration sequence: \(error)")
    }
    // Even after a failure: firmware can apply a write before its ACK is lost.
    do {
        let (complete, _, message) = try write(ownRate)
        let (finalRate, finalChannels) = try verify()
        say("restore \(ownRate) Hz: \(message); fresh verify \(finalRate) Hz")
        if !complete {
            problems.append("its own \(ownRate) Hz was not restored: \(message)")
        }
        if abs(finalRate - ownRate) > 0.005 * ownRate {
            problems.append("fresh link has \(finalRate) Hz after restoring \(ownRate) Hz")
        }
        if finalChannels != ownChannels {
            problems.append("its channels changed after restoration")
        }
    } catch {
        problems.append("restoration sequence: \(error)")
    }
    return problems
}

/// stream.rollover, only with --long: ten minutes of streaming, past the 512 s wrap of the unit's
/// 3-byte timestamp; the stream checks, and the library's calibrated timestamps stepping as the
/// raw ticks do (hil/test_rollover.py).
func rollover(_ b: Bench, _ unit: HilUnit, _ say: @escaping Say) throws -> [String] {
    let seconds = 600.0
    return try b.withHost(unit, say) { h in
        let stream = try h.streamFor(seconds)
        let f = figures(stream, h.platform)
        let wrapped = wraps(stream.ticks)
        let unstamped = stream.ticks.filter { $0 == 0 }.count
        say("\(f.summary); the unit's counter wrapped \(wrapped) time(s)")
        if unstamped > 0 {
            say("\(unstamped) record(s) the firmware never stamped (DEV-1023), held at the last time")
        }
        var problems = failures(f, accelToleranceMs2: unit.accelToleranceMs2)
        if wrapped == 0 {
            problems.append("the unit's counter never wrapped in \(Int(seconds)) s")
        }
        return problems + timelineFaults(stream)
    }
}
