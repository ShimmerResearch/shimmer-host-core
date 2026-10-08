import Dispatch
import Foundation
import ShimmerLogAndStream
import XCTest

/// `LogAndStreamSession` with real queues and clocks, over a transport that answers from the
/// recorded Shimmer3R session (its conformance trace): what a new radio gets for free.
final class LogAndStreamSessionTests: XCTestCase {

    private static let waitSeconds = 10.0

    private static var trace: URL {
        Traces.directory.appendingPathComponent("shimmer3r_session.trace")
    }

    /// The label of the queue the caller runs on.
    private static func currentQueue() -> String {
        String(cString: __dispatch_queue_get_label(nil))
    }

    /// Answers each write with the bytes recorded after the same write, on a radio queue.
    final class RecordedDevice: LogAndStreamTransport {
        private struct Entry {
            let tx: Bool
            let bytes: [UInt8]
        }

        private var entries: [Entry] = []
        private var cursor = 0
        private let lock = NSLock()
        private var writeQueues: [String] = []
        private var unansweredWrites: [String] = []
        let radio = DispatchQueue(label: "radio")
        weak var session: LogAndStreamSession?

        init(trace: [String]) {
            for line in trace {
                let f = Traces.fields(line)
                if f[0] == "write" {
                    entries.append(Entry(tx: true, bytes: Traces.unhex(f[1])))
                } else if f[0] == "call" && f[1] == "receive" {
                    entries.append(Entry(tx: false, bytes: Traces.unhex(f[4])))
                }
            }
        }

        var writes: Int {
            lock.lock()
            defer { lock.unlock() }
            return writeQueues.count
        }

        var queues: Set<String> {
            lock.lock()
            defer { lock.unlock() }
            return Set(writeQueues)
        }

        var unanswered: [String] {
            lock.lock()
            defer { lock.unlock() }
            return unansweredWrites
        }

        /// The clock in SET_RWC always differs, so it matches on its command byte.
        private static func same(_ recorded: [UInt8], _ written: [UInt8]) -> Bool {
            recorded.first == written.first && (written.first == 0x8F || recorded == written)
        }

        func write(_ bytes: [UInt8]) {
            lock.lock()
            defer { lock.unlock() }
            writeQueues.append(LogAndStreamSessionTests.currentQueue())
            guard let next = entries[cursor...].firstIndex(where: { $0.tx }),
                  Self.same(entries[next].bytes, bytes) else {
                unansweredWrites.append(Traces.hex(bytes))
                return
            }
            var i = next + 1
            while i < entries.count && !entries[i].tx {
                let rx = entries[i].bytes
                radio.async { [weak self] in
                    self?.session?.onBytes(rx)
                }
                i += 1
            }
            cursor = i
        }
    }

    /// The recorded device, which also runs the data-rate test: it answers the start with its ACK
    /// and 200 test packets, and the stop with its ACK (the session has one checksum byte, so
    /// 0xFF 0xF4).
    final class RateTestDevice: LogAndStreamTransport {
        let recorded: RecordedDevice

        init(_ recorded: RecordedDevice) {
            self.recorded = recorded
        }

        func write(_ bytes: [UInt8]) {
            guard bytes.first == 0xA4 else {
                recorded.write(bytes)
                return
            }
            var reply: [UInt8] = [0xFF, 0xF4]
            if bytes.count > 1 && bytes[1] == 1 {
                for i in 0..<200 {
                    reply += [0xA5, UInt8(i), 0, 0, 0] // counters 0 to 199: only the low byte is not 0
                }
            }
            let device = recorded
            device.radio.async {
                device.session?.onBytes(reply)
            }
        }
    }

    /// The session's events, and the queues they arrived on.
    final class Recorder {
        private let lock = NSLock()
        private var recorded: [Event] = []
        private var recordedQueues: [String] = []

        func record(_ event: Event) {
            lock.lock()
            recorded.append(event)
            recordedQueues.append(LogAndStreamSessionTests.currentQueue())
            lock.unlock()
        }

        var events: [Event] {
            lock.lock()
            defer { lock.unlock() }
            return recorded
        }

        var queues: Set<String> {
            lock.lock()
            defer { lock.unlock() }
            return Set(recordedQueues)
        }

        var samples: [(values: [Double], packet: [UInt8])] {
            events.compactMap { event -> (values: [Double], packet: [UInt8])? in
                if case .sample(let values, let packet) = event {
                    return (values: values, packet: packet)
                }
                return nil
            }
        }

        var initialised: Bool {
            events.contains { event -> Bool in
                if case .initialised = event {
                    return true
                }
                return false
            }
        }

        var errors: [String] {
            events.compactMap { event -> String? in
                if case .error(let text) = event {
                    return text
                }
                return nil
            }
        }
    }

    private var device: RecordedDevice!
    private var session: LogAndStreamSession?

    private func start(_ recorder: Recorder, transport: (RecordedDevice) -> LogAndStreamTransport = { $0 }) throws
        -> LogAndStreamSession {
        device = RecordedDevice(trace: try Traces.lines(Self.trace))
        let session = LogAndStreamSession(transport: transport(device), onEvent: { recorder.record($0) })
        device.session = session
        self.session = session
        session.connect()
        return session
    }

    override func tearDown() {
        session?.close()
        session = nil
        super.tearDown()
    }

    private func waitUntil(_ what: String, _ condition: () -> Bool) {
        let deadline = Date().addingTimeInterval(Self.waitSeconds)
        while !condition() {
            if Date() > deadline {
                XCTFail("timed out after \(Self.waitSeconds) s waiting for \(what)")
                return
            }
            Thread.sleep(forTimeInterval: 0.01)
        }
    }

    func testTheSessionStreamsTheSameSamplesAsTheTrace() throws {
        let expected = try Traces.lines(Self.trace).compactMap { line -> (packet: String, bits: [String])? in
            let f = Traces.fields(line)
            guard f.count >= 4, f[0] == "event", f[1] == "sample" else {
                return nil
            }
            return (packet: f[2], bits: f[3].split(separator: " ").map(String.init))
        }
        let recorder = Recorder()
        let session = try start(recorder)

        waitUntil("INITIALISED") { recorder.initialised }
        XCTAssertEqual(session.state, .ready)
        XCTAssertEqual(session.samplingRate, 51.2, accuracy: 1e-9)
        session.startStreaming()
        waitUntil("every sample") { recorder.samples.count >= expected.count }

        XCTAssertEqual(recorder.errors, [])
        XCTAssertEqual(session.state, .streaming)
        XCTAssertEqual(device.unanswered, [])
        let samples = recorder.samples
        XCTAssertEqual(samples.count, expected.count)
        let channels = session.channels
        for (i, sample) in zip(expected, samples).enumerated() {
            XCTAssertEqual(Traces.hex(sample.1.packet), sample.0.packet, "sample \(i) packet")
            for (c, channel) in channels.enumerated() where !channel.name.hasPrefix("System_Timestamp") {
                // The PC-clock channels come from this run's clock, not the trace's.
                XCTAssertEqual(Traces.bits(sample.1.values[c]), sample.0.bits[c], "sample \(i), \(channel)")
            }
        }
        // One queue talks to the device and another delivers events.
        XCTAssertEqual(device.queues, [LogAndStreamSession.protocolQueueLabel])
        XCTAssertEqual(recorder.queues, [LogAndStreamSession.eventQueueLabel])
    }

    func testTheSessionRunsADataRateTestOnItsOwnClockAndHandsTheLinkBack() throws {
        let recorder = Recorder()
        let session = try start(recorder) { RateTestDevice($0) }
        waitUntil("INITIALISED") { recorder.initialised }

        session.startDataRateTest(durationMs: 300)
        var result: (DataRate, String)?
        waitUntil("the data-rate result") {
            for case .dataRateResult(let rate, let message) in recorder.events {
                result = (rate, message)
            }
            return result != nil
        }

        guard let found = result else {
            return
        }
        let (rate, message) = found
        XCTAssertTrue(rate.complete, message)
        XCTAssertEqual(rate.bytes, 1000)
        XCTAssertEqual(rate.packets, 200)
        XCTAssertEqual(rate.missingPackets, 0)
        XCTAssertGreaterThanOrEqual(rate.elapsedMs, 300, "measured for the test's duration")
        waitUntil("READY") { session.state == .ready }
        XCTAssertEqual(device.unanswered, [])
    }

    func testALostLinkIsDeliveredAndEndsTheSession() throws {
        let recorder = Recorder()
        let session = try start(recorder)
        waitUntil("INITIALISED") { recorder.initialised }
        let writesBefore = device.writes

        session.onLinkLost("device switched off")
        waitUntil("DISCONNECTED") {
            session.state == .disconnected && recorder.events.contains(.linkLost("device switched off"))
        }
        session.startStreaming()
        Thread.sleep(forTimeInterval: 0.2)

        let events = recorder.events
        XCTAssertEqual(events.suffix(2), [.linkLost("device switched off"), .stateChanged(.disconnected)])
        XCTAssertEqual(device.writes, writesBefore, "nothing is written after the link is lost")
    }

    func testAClosedSessionIgnoresLaterCalls() throws {
        let recorder = Recorder()
        let session = try start(recorder)
        waitUntil("INITIALISED") { recorder.initialised }

        session.close()
        session.close() // a second close does nothing
        session.onBytes([0x00])
        session.startStreaming()
        Thread.sleep(forTimeInterval: 0.1)

        XCTAssertEqual(recorder.errors, [])
        XCTAssertTrue(recorder.samples.isEmpty)
    }
}
