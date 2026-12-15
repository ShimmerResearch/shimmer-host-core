// The host: one Bluetooth Classic link to one unit, and the library's protocol on it, as hil/host.py
// is for the Python binding. The same loop every host of the library runs: pass every received
// chunk to the protocol, send what it writes, tick it at its deadline. One thread, polling the port.

import ClassicHILCore
import Foundation
import ShimmerHostCore
import ShimmerLogAndStream

struct HostError: Error, CustomStringConvertible {
    let description: String
    init(_ description: String) { self.description = description }
}

/// Monotonic seconds, for arrival times.
func monotonicSeconds() -> Double {
    Double(clock_gettime_nsec_np(CLOCK_MONOTONIC)) / 1e9
}

final class ClassicHost {
    let unit: HilUnit
    let say: (String) -> Void
    let p = LogAndStreamProtocol()
    private var port: SerialPort?
    private(set) var events: [Event] = []
    private(set) var initialised: String?
    /// Why the link did not close cleanly, once closed; nil if it did.
    private(set) var closeProblem: String?
    private var stream: SampleStream?
    private var timestamp: Int?
    private var timestampMs: Int?
    private var accel: [Int]?
    private var arrived = 0.0

    init(_ unit: HilUnit, say: @escaping (String) -> Void) {
        self.unit = unit
        self.say = say
    }

    /// The unit's platform: as the handshake read its hardware (10 is a Shimmer3R), else as its
    /// port's name says.
    var platform: String {
        guard let identity = p.deviceIdentity else { return unit.platform }
        return identity.hardwareVersion == 10 ? "shimmer3r" : "shimmer3"
    }

    // MARK: The link

    /// Opens the link, trying again after a pause if it does not open: a Shimmer takes one link at
    /// a time, and can take a few seconds after one closes to take the next. Then the handshake.
    func open(attempts: Int = 3, retryAfterS: Double = 3) throws {
        for attempt in 1...attempts {
            let port = SerialPort(path: unit.port)
            do {
                try port.open()
                self.port = port
                say("link: Classic, \(unit.port)")
                break
            } catch {
                port.close()
                if attempt == attempts {
                    throw HostError("the classic link did not open in \(attempts) tries: \(error)")
                }
                say("the link did not open (\(error)); again in \(retryAfterS) s")
                Thread.sleep(forTimeInterval: retryAfterS)
            }
        }
        try apply(p.connect())
        guard try run(seconds: 30, until: { try self.p.state == .ready }) else {
            throw HostError("not READY after the handshake (state \(try p.state))")
        }
        say("READY: \(initialised ?? "")")
    }

    /// Stops a stream and closes the link, whatever state `open` reached: a link left open holds
    /// the unit, and the next open is then refused.
    func close() {
        do {
            if port != nil, try p.state == .streaming {
                try apply(p.stopStreaming())
                try run(seconds: 5, until: { try self.p.state != .stopping })
            }
        } catch {
            say("while stopping: \(error)")
        }
        if let port, let why = port.close() {
            closeProblem = why
            say("while closing the link: \(why)")
        }
        port = nil
    }

    // MARK: The loop

    func apply(_ out: Output) throws {
        for write in out.writes {
            guard let port else { throw HostError("no link to write to") }
            do {
                try port.write(write)
            } catch {
                throw HostError("the link was lost: \(error)")
            }
        }
        for e in out.events {
            events.append(e)
            switch e.type {
            case .sample:
                guard stream != nil, let timestamp else { break }
                stream!.ticks.append(e.values[timestamp])
                stream!.arrived.append(arrived)
                if let accel {
                    stream!.accel.append((e.values[accel[0]], e.values[accel[1]], e.values[accel[2]]))
                }
                if let timestampMs {
                    stream!.calibratedMs.append(e.values[timestampMs])
                }
            case .initialised:
                initialised = e.message
                timestamp = p.channelIndex("Timestamp", format: .raw)
                timestampMs = p.channelIndex("Timestamp")
                accel = accelChannels()
            case .error, .discarded, .battery, .status:
                say("\(e.type): \(e.message ?? "")")
            default:
                break
            }
        }
    }

    private func accelChannels() -> [Int]? {
        for kind in ["LN", "WR"] {
            let axes = ["X", "Y", "Z"].compactMap { p.channelIndex("Accel_\(kind)_\($0)") }
            if axes.count == 3 {
                return axes
            }
        }
        return nil
    }

    /// Runs the loop until `until()` or `seconds` pass; whether `until()` came true. One received
    /// chunk at a time, so that a test can act on a state change before the next byte is taken in.
    @discardableResult
    func run(seconds: Double, until: () throws -> Bool = { false }) throws -> Bool {
        let end = monotonicSeconds() + seconds
        while try !until() && monotonicSeconds() < end {
            if try p.state == .failed {
                let error = events.last { $0.type == .error }?.message ?? "?"
                throw HostError("the protocol failed: \(error)")
            }
            guard let port else { throw HostError("no link to read from") }
            let data: Data?
            do {
                data = try port.read()
            } catch {
                throw HostError("the link was lost: \(error)")
            }
            if let data {
                arrived = monotonicSeconds()
                try apply(p.receive(data))
            } else {
                usleep(2_000)
            }
            if let deadline = p.nextDeadline, monotonicMs() >= deadline {
                arrived = monotonicSeconds()
                try apply(p.tick())
            }
        }
        return try until()
    }

    // MARK: What the items do

    /// Streams for `seconds`; `midway`, if given, runs with the host halfway through.
    func streamFor(_ seconds: Double, midway: ((ClassicHost) throws -> Void)? = nil) throws -> SampleStream {
        stream = SampleStream(rateHz: p.samplingRate)
        defer { stream = nil }
        try apply(p.startStreaming())
        guard try run(seconds: 5, until: { try self.p.state == .streaming }) else {
            throw HostError("did not start streaming (state \(try p.state))")
        }
        if let midway {
            try run(seconds: seconds / 2)
            try midway(self)
            try run(seconds: seconds / 2)
        } else {
            try run(seconds: seconds)
        }
        try apply(p.stopStreaming())
        guard try run(seconds: 10, until: { try self.p.state == .ready }) else {
            throw HostError("did not stop streaming (state \(try p.state))")
        }
        return stream!
    }

    /// The configuration result's (complete, rate afterwards, message).
    func setSamplingRate(_ rateHz: Double) throws -> (Bool, Double, String) {
        let before = events.count
        try apply(p.setSamplingRate(rateHz))
        let result = { self.events[before...].last { $0.type == .configurationResult } }
        guard try run(seconds: 20, until: { try result() != nil && self.p.state == .ready }),
            let event = result()
        else {
            throw HostError("no configuration result within 20 s")
        }
        return (event.values[0] != 0, event.values[1], event.message ?? "")
    }

    /// The firmware's data-rate test: the result's figures and its message.
    func dataRateTest(durationMs: UInt32) throws -> (DataRate, String) {
        let before = events.count
        try apply(p.startDataRateTest(durationMs: durationMs))
        let result = { self.events[before...].last { $0.type == .dataRateResult } }
        guard
            try run(seconds: Double(durationMs) / 1000 + 10, until: { try result() != nil && self.p.state == .ready }),
            let e = result(), let rate = e.dataRate
        else {
            throw HostError("no data-rate result")
        }
        return (rate, e.message ?? "")
    }
}
