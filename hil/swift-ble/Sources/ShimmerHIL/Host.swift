// The host: one BLE link to one unit, and the library's protocol on it, as hil/host.py is for the
// Python binding. The same loop every host of the library runs: pass every received chunk to the
// protocol, send what it writes, tick it at its deadline.

import Foundation
import ShimmerHostCore
import ShimmerHostCoreBLE
import ShimmerLogAndStream

struct HostError: Error, CustomStringConvertible {
    var description: String
    init(_ description: String) { self.description = description }
}

/// Monotonic seconds, for arrival times.
func monotonicSeconds() -> Double {
    Double(clock_gettime_nsec_np(CLOCK_MONOTONIC)) / 1e9
}

/// What the link delivers, from its queue to the host's task.
final class Inbox: @unchecked Sendable {
    private let lock = NSLock()
    private var chunks: [(Data, Double)] = []
    private var lostWhy: String?

    func put(_ data: Data) {
        let at = monotonicSeconds()
        lock.lock()
        chunks.append((data, at))
        lock.unlock()
    }

    func lose(_ why: String) {
        lock.lock()
        lostWhy = why
        lock.unlock()
    }

    func take() -> [(Data, Double)] {
        lock.lock()
        defer {
            chunks = []
            lock.unlock()
        }
        return chunks
    }

    var lost: String? {
        lock.lock()
        defer { lock.unlock() }
        return lostWhy
    }
}

struct Unit {
    /// As the unit advertises, e.g. "Shimmer3R-86F8".
    var name: String
    var platform: String
    var accelToleranceMs2: Double?
}

final class Host {
    let unit: Unit
    let say: (String) -> Void
    let p = LogAndStreamProtocol()
    private let inbox = Inbox()
    private var link: BleLink?
    private var backlog: [(Data, Double)] = []
    private(set) var events: [Event] = []
    private(set) var initialised: String?
    private var stream: Stream?
    private var timestamp: Int?
    private var timestampMs: Int?
    private var accel: [Int]?
    private var arrived = 0.0

    init(_ unit: Unit, say: @escaping (String) -> Void) {
        self.unit = unit
        self.say = say
    }

    // MARK: The link

    /// Opens the link, trying again after a pause if it does not open: a Shimmer takes one link at
    /// a time, and can take a few seconds after one closes to take the next. Then the handshake.
    func open(attempts: Int = 3, retryAfterS: Double = 3) async throws {
        for attempt in 1...attempts {
            let link = BleLink()
            let inbox = inbox
            do {
                try await link.open(name: unit.name, onBytes: { inbox.put($0) }, onLost: { inbox.lose($0) })
                self.link = link
                say("link: \(link.advertisedName ?? unit.name), \(link), \(link.profile?.name ?? "?")")
                break
            } catch {
                await link.close()
                if attempt == attempts {
                    throw HostError("the BLE link did not open in \(attempts) tries: \(error)")
                }
                say("the link did not open (\(error)); again in \(retryAfterS) s")
                try await Task.sleep(nanoseconds: UInt64(retryAfterS * 1e9))
            }
        }
        // On a Mac, a Shimmer3R's first command waits for the link's quiet spell (HOST.md).
        p.firstStreamQuiet = BleLink.firstStreamQuiet
        try apply(p.connect())
        guard try await run(seconds: 30, until: { try self.p.state == .ready }) else {
            throw HostError("not READY after the handshake (state \(try p.state))")
        }
        say("READY: \(initialised ?? "")")
    }

    /// Stops a stream and closes the link, whatever state `open` reached: a link left open holds
    /// the unit, and the next open is then refused.
    func close() async {
        do {
            if link != nil, try p.state == .streaming {
                try apply(p.stopStreaming())
                _ = try await run(seconds: 5, until: { try self.p.state != .stopping })
            }
        } catch {
            say("while stopping: \(error)")
        }
        if let link {
            await link.close()
        }
        link = nil
    }

    // MARK: The loop

    func apply(_ out: Output) throws {
        for write in out.writes {
            link?.write(write)
            timeline?.writes.append((monotonicSeconds(), write))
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
    func run(seconds: Double, until: () throws -> Bool = { false }) async throws -> Bool {
        let end = monotonicSeconds() + seconds
        while try !until() && monotonicSeconds() < end {
            if let lost = inbox.lost {
                throw HostError("the link was lost: \(lost)")
            }
            if try p.state == .failed {
                let error = events.last { $0.type == .error }?.message ?? "?"
                throw HostError("the protocol failed: \(error)")
            }
            backlog += inbox.take()
            if backlog.isEmpty {
                try await Task.sleep(nanoseconds: 2_000_000)
            } else {
                let (data, at) = backlog.removeFirst()
                arrived = at
                timeline?.chunks.append((at, data.count, monotonicSeconds() - at))
                try apply(p.receive(data))
            }
            if let deadline = p.nextDeadline, monotonicMs() >= deadline {
                arrived = monotonicSeconds()
                try apply(p.tick())
            }
        }
        return try until()
    }

    // MARK: What the tests do

    /// Streams for `seconds`; `midway`, if given, is awaited with the host halfway through.
    func streamFor(_ seconds: Double, midway: ((Host) async throws -> Void)? = nil) async throws -> Stream {
        stream = Stream(rateHz: p.samplingRate)
        try apply(p.startStreaming())
        guard try await run(seconds: 5, until: { try self.p.state == .streaming }) else {
            throw HostError("did not start streaming (state \(try p.state))")
        }
        if let midway {
            try await run(seconds: seconds / 2)
            try await midway(self)
            try await run(seconds: seconds / 2)
        } else {
            try await run(seconds: seconds)
        }
        try apply(p.stopStreaming())
        guard try await run(seconds: 10, until: { try self.p.state == .ready }) else {
            throw HostError("did not stop streaming (state \(try p.state))")
        }
        defer { stream = nil }
        return stream!
    }

    /// The configuration result's (complete, rate afterwards, message).  Callers that want to
    /// prove persistence close this host and verify on another freshly opened host.
    func setSamplingRate(_ rateHz: Double) async throws -> (Bool, Double, String) {
        let before = events.count
        try apply(p.setSamplingRate(rateHz))
        let result = { self.events[before...].last { $0.type == .configurationResult } }
        guard try await run(seconds: 20, until: { try result() != nil && self.p.state == .ready }),
            let event = result()
        else {
            throw HostError("no configuration result within 20 s")
        }
        return (event.values[0] != 0, event.values[1], event.message ?? "")
    }

    /// What the link carried while a test ran: each chunk received (when it arrived, its size, and
    /// how long it waited to be taken in), and each write (when the host handed it to the link).
    struct Timeline {
        var chunks: [(at: Double, bytes: Int, waited: Double)] = []
        var writes: [(at: Double, data: Data)] = []

        /// After the last write (a test's stop): how long bytes kept arriving, how many, and how
        /// far the host was behind; for a report on how a test ended.
        func afterLastWrite() -> String {
            guard let last = writes.last else { return "no write" }
            let after = chunks.filter { $0.at > last.at }
            let waited = chunks.map(\.waited).max() ?? 0
            let span = (after.last?.at ?? last.at) - last.at
            return String(
                format: "after the stop (%@): %d bytes in %d chunks over %.0f ms; the host at most %.0f ms behind",
                last.data.map { String(format: "%02x", $0) }.joined(), after.reduce(0) { $0 + $1.bytes },
                after.count, span * 1000, waited * 1000)
        }
    }

    private var timeline: Timeline?

    /// The result's seven figures and its message.
    func dataRateTest(durationMs: UInt32) async throws -> (DataRate, String) {
        timeline = Timeline()
        defer {
            say(timeline!.afterLastWrite())
            timeline = nil
        }
        let before = events.count
        try apply(p.startDataRateTest(durationMs: durationMs))
        let result = { self.events[before...].last { $0.type == .dataRateResult } }
        do {
            guard try await run(seconds: Double(durationMs) / 1000 + 10, until: { try result() != nil && self.p.state == .ready }),
                let e = result(), let rate = e.dataRate
            else {
                throw HostError("no data-rate result")
            }
            return (rate, e.message ?? "")
        } catch {
            await listenUntilQuiet()
            throw error
        }
    }

    /// After a test that failed, what the link still carries: until it has been quiet for 500 ms,
    /// or for 10 s, so that the report says when the unit did stop, if it did.
    private func listenUntilQuiet() async {
        let end = monotonicSeconds() + 10
        var last = timeline?.chunks.last?.at ?? monotonicSeconds()
        while monotonicSeconds() < end && monotonicSeconds() - last < 0.5 {
            for (data, at) in backlog + inbox.take() {
                timeline?.chunks.append((at, data.count, 0))
                last = at
            }
            backlog = []
            try? await Task.sleep(nanoseconds: 5_000_000)
        }
    }
}
