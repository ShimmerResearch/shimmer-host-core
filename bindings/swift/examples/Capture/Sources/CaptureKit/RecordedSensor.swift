// A Shimmer that answers from conformance traces, for trying the app with nothing on the desk: the
// TypeScript binding's TraceSensor (bindings/typescript/src/traceSensor.ts), in Swift.
//
// A trace records a real device's side of a session: after each write the protocol made, the bytes
// the device sent back, with their times. The recorded sensor does the same: when the host writes,
// it finds that write in the traces and sends back what the device sent after it, at the pace it
// was sent. A write made more than once is answered as the first trace that recorded it answered it
// each time, in turn, the last answer again after that. A write it has no record of goes unanswered, as a real device would leave a command it
// did not understand. It is not a simulation: it answers what was recorded, nothing more. A stream
// is sent cut to whole packets, so that a STOP after all of it is acknowledged too.

import Foundation
import ShimmerLogAndStreamBLE

private struct Reply {
    var bytes: Data
    /// After the write, on the trace's clock.
    var afterMs: Double
}

private struct Exchange {
    var write: String
    var replies: [Reply]
}

private let startStreaming: UInt8 = 0x07
private let stopStreaming: UInt8 = 0x20
private let ack: UInt8 = 0xFF
private let dataPacket: UInt8 = 0x00
/// ACK, then the low byte of its CRC-16: the Shimmer3R's reply to a STOP under a 1-byte link CRC.
private let stopReply = Data([0xFF, 0xF4])

/// Every write in a trace, with what the device sent after it until the next write.
private func exchanges(of trace: String) -> [Exchange] {
    var out: [Exchange] = []
    var atMs = 0.0
    var callMs = 0.0
    for line in trace.split(separator: "\n") {
        let fields = line.split(separator: "\t", omittingEmptySubsequences: false)
        if fields[0] == "call", fields.count > 2 {
            callMs = Double(fields[2]) ?? callMs
            if fields[1] == "receive", fields.count > 4, !out.isEmpty {
                out[out.count - 1].replies.append(Reply(bytes: unhex(fields[4]), afterMs: callMs - atMs))
            }
        } else if fields[0] == "write", fields.count > 1 {
            out.append(Exchange(write: String(fields[1]), replies: []))
            atMs = callMs
        }
    }
    return out
}

private func unhex<S: StringProtocol>(_ text: S) -> Data {
    var data = Data(capacity: text.count / 2)
    var index = text.startIndex
    while index < text.endIndex, let next = text.index(index, offsetBy: 2, limitedBy: text.endIndex) {
        data.append(UInt8(text[index..<next], radix: 16) ?? 0)
        index = next
    }
    return data
}

private func hex(_ data: Data) -> String {
    data.map { String(format: "%02x", $0) }.joined()
}

/// The length on the wire of the data packets that follow a start: the period at which they begin
/// with DATA_PACKET. The recording's chunks are the link's, and do not line up with packets.
private func packetLength(_ replies: [Reply]) -> Int? {
    let lead = replies.first?.bytes.first == ack ? 1 : 0
    let data = replies.dropFirst(lead).reduce(into: Data()) { $0.append($1.bytes) }
    let bytes = [UInt8](data)
    for length in 4...256 {
        let packets = bytes.count / length
        if packets < 20 { break }
        if (0..<min(packets, 200)).allSatisfy({ bytes[$0 * length] == dataPacket }) {
            return length
        }
    }
    return nil
}

/// A stream's replies cut to a whole number of packets. A recording ends where it was cut, usually
/// inside a packet; a STOP sent once all of it has gone would have its ACK taken for the rest of
/// that packet, and the stop would never be acknowledged.
private func wholePackets(_ replies: [Reply], lead: Int, packetBytes: Int?) -> [Reply] {
    guard let packetBytes else { return replies }
    var excess = replies.dropFirst(lead).reduce(0) { $0 + $1.bytes.count } % packetBytes
    var out = replies
    while excess > 0, out.count > lead {
        var last = out.removeLast()
        let count = last.bytes.count
        if count > excess {
            last.bytes = last.bytes.prefix(count - excess)
            out.append(last)
        }
        excess -= min(excess, count)
    }
    return out
}

public final class RecordedSensor: Link, @unchecked Sendable {
    /// The traces the spec names, in order, the first that recorded a write answering it. The factory
    /// test's are one suite each; the LED operating states are answered by the first, the LEDs'.
    /// First, the event markers and audio view's, whose handshake is the recorded Shimmer3R's with
    /// its firmware version set to v1.01.026, the first that records the event markers and audio: so
    /// the recorded sensor answers as v1.01.026. Then the handshake set to v1.01.022, the first the
    /// module's update is offered on, and the unit as it was recorded.
    ///
    /// The view's trace holds the configuration read twice, as the handshake read it and as it read
    /// back after the view's write, so every configuration read after the handshake's is answered
    /// with bytes 232 and 233 as the view writes them (0x25 and 0x01).
    ///
    /// After the SD card's, the same card with the files the firmware writes beside a data file
    /// (`sd_card_companions`): the companion folders of its session listed, and a second session
    /// downloaded with its event files, WAVs and fingerprint files, then deleted.
    public static let traces = [
        "events_and_audio_view",
        "if820_shimmer3r_v1_01_022", "shimmer3r_session", "status_read_on_demand_while_ready", "config_sampling_rate_written", "data_rate_test",
        "factory_test_leds", "factory_test_chips_pass", "factory_test_everything_fail", "clock_read_and_set",
        "bt_version_read", "red_led_toggled", "logging_started", "logging_stopped", "sd_log_config_updated",
        "calibration_written", "sd_card_browsed", "sd_card_companions", "names_view",
    ]

    /// The recorded sensor every Capture app offers (bindings/CAPTURE.md).
    public static func standard() throws -> RecordedSensor {
        let texts = try traces.map { name -> String in
            guard let url = Bundle.module.url(forResource: name, withExtension: "trace", subdirectory: "Traces") else {
                throw LinkError("the recorded sensor's trace \(name) is missing from the app")
            }
            return try String(contentsOf: url, encoding: .utf8)
        }
        return RecordedSensor(traces: texts)
    }

    private let queue = DispatchQueue(label: "com.shimmerresearch.capture.recorded")
    // On `queue`.
    private var byWrite: [String: [Exchange]] = [:]
    private var byOpcode: [UInt8: [Exchange]] = [:]
    /// How many times each write (by its hex, or by its opcode) has been answered.
    private var answered: [String: Int] = [:]
    private var onBytes: (@Sendable (Data) -> Void)?
    private var onLost: (@Sendable (String) -> Void)?
    private var generation = 0
    private var stream: (replies: [Reply], lead: Int, packetBytes: Int?, next: Int, sent: Int)?
    private var closed = false
    /// Every write the host made, in order.
    public private(set) var writes: [Data] = []

    public init(traces: [String]) {
        for trace in traces {
            var own: [String: [Exchange]] = [:]
            var ownByOpcode: [UInt8: [Exchange]] = [:]
            for e in exchanges(of: trace) {
                own[e.write, default: []].append(e)
                if let opcode = UInt8(e.write.prefix(2), radix: 16) { ownByOpcode[opcode, default: []].append(e) }
            }
            byWrite.merge(own) { first, _ in first }
            byOpcode.merge(ownByOpcode) { first, _ in first }
        }
        if byOpcode[stopStreaming] == nil {
            byOpcode[stopStreaming] = [Exchange(write: "20", replies: [Reply(bytes: stopReply, afterMs: 10)])]
        }
    }

    public var summary: String { "Recorded" }

    public func open(onBytes: @escaping @Sendable (Data) -> Void, onLost: @escaping @Sendable (String) -> Void) async throws {
        queue.sync {
            self.onBytes = onBytes
            self.onLost = onLost
            closed = false
        }
    }

    public func write(_ data: Data) {
        queue.async { self.take(data) }
    }

    private func take(_ data: Data) {
        guard !closed, let opcode = data.first else { return }
        writes.append(data)
        // A write with the time in it (SET_RWC) never matches a recording exactly: then its opcode does.
        let exchange = next(byWrite[hex(data)], key: hex(data)) ?? next(byOpcode[opcode], key: "op\(opcode)")
        // A STOP ends the stream being sent, after the packet in flight, as the firmware does: a packet
        // cut short would swallow the STOP's ACK.
        let tail = opcode == stopStreaming ? endStream() : nil
        if let tail { send(tail, afterMs: 0) }
        guard let exchange else { return }
        let isStream = opcode == startStreaming
        var replies = exchange.replies
        if isStream {
            let lead = replies.first?.bytes.first == ack ? 1 : 0
            let packetBytes = packetLength(replies)
            replies = wholePackets(replies, lead: lead, packetBytes: packetBytes)
            stream = (replies, lead, packetBytes, 0, 0)
        }
        let streamGeneration = generation
        for (i, reply) in replies.enumerated() {
            send(reply.bytes, afterMs: reply.afterMs + (tail == nil ? 0 : 1)) {
                guard isStream, self.generation == streamGeneration, self.stream != nil else { return }
                self.stream!.next = i + 1
                if i >= self.stream!.lead { self.stream!.sent += reply.bytes.count }
            }
        }
    }

    /// The next of a write's recorded answers, in turn, the last again after that.
    private func next(_ answers: [Exchange]?, key: String) -> Exchange? {
        guard let answers, !answers.isEmpty else { return nil }
        let n = answered[key, default: 0]
        answered[key] = n + 1
        return answers[min(n, answers.count - 1)]
    }

    private func send(_ bytes: Data, afterMs: Double, then: (() -> Void)? = nil) {
        let generation = generation
        queue.asyncAfter(deadline: .now() + max(2, afterMs) / 1000) {
            guard !self.closed, self.generation == generation else { return }
            then?()
            self.onBytes?(bytes)
        }
    }

    /// Stops the stream being sent; what is left of the packet in flight.
    private func endStream() -> Data? {
        let s = stream
        stream = nil
        generation += 1  // every reply still to come is dropped
        guard let s, let packetBytes = s.packetBytes else { return nil }
        var remaining = (packetBytes - s.sent % packetBytes) % packetBytes
        var tail = Data()
        var i = s.next
        while i < s.replies.count && remaining > 0 {
            let piece = s.replies[i].bytes.prefix(remaining)
            tail.append(piece)
            remaining -= piece.count
            i += 1
        }
        return tail.isEmpty ? nil : tail
    }

    public func close() async {
        queue.sync {
            closed = true
            generation += 1
        }
    }

    /// A Bluetooth module update channel answering as a healthy IF820 would (bindings/CAPTURE.md):
    /// any image taken, checked against VERIFY's CRC-32, and after a good VERIFY the module
    /// restarts, which drops the link.
    public func moduleUpdate() -> ModuleUpdateChannel? {
        RecordedUpdateChannel(sensor: self)
    }

    /// The link drops, as a device going out of range would.
    public func drop(_ reason: String = "the link dropped") {
        queue.async {
            guard !self.closed else { return }
            self.closed = true
            self.generation += 1
            self.onLost?(reason)
        }
    }
}

/// CRC-32/IEEE, which VERIFY carries.
private func crc32(_ bytes: Data) -> UInt32 {
    var crc: UInt32 = 0xFFFF_FFFF
    for b in bytes {
        crc ^= UInt32(b)
        for _ in 0..<8 { crc = crc & 1 != 0 ? (crc >> 1) ^ 0xEDB8_8320 : crc >> 1 }
    }
    return ~crc
}

/// The recorded sensor's update channel: a healthy module, answering after a few milliseconds.
private final class RecordedUpdateChannel: ModuleUpdateChannel, @unchecked Sendable {
    private let sensor: RecordedSensor
    private let queue = DispatchQueue(label: "com.shimmerresearch.capture.recorded.update")
    // On `queue`.
    private var onStatus: (@Sendable (UInt8) -> Void)?
    private var received = Data()
    private var size = 0
    private var closed = false

    init(sensor: RecordedSensor) {
        self.sensor = sensor
    }

    private func after(_ ms: Int) async {
        try? await Task.sleep(nanoseconds: UInt64(ms) * 1_000_000)
    }

    func open(onStatus: @escaping @Sendable (UInt8) -> Void, onLost: @escaping @Sendable () -> Void) async throws
        -> UpdateService
    {
        queue.sync { self.onStatus = onStatus }
        await after(30)
        return .plain
    }

    func reconnect() async throws -> UpdateService {
        await after(30)
        return .plain
    }

    func write(toData: Bool, _ bytes: Data) async throws {
        await after(5)
        queue.sync {
            if toData {
                received.append(bytes)
                return
            }
            let command = bytes.first ?? 0
            let parameter = bytes.count >= 5 ? bytes.subdata(in: bytes.startIndex + 1..<bytes.startIndex + 5) : Data()
            let value = parameter.enumerated().reduce(UInt32(0)) { $0 | UInt32($1.element) << (8 * UInt32($1.offset)) }
            var status: UInt8? = 0
            if command == 2 {
                size = Int(value)
                received = Data()
            } else if command == 3 {
                status = received.count == size && crc32(received) == value ? 0 : 3
            } else if command == 7 {
                status = nil
            }
            guard let status else { return }
            queue.asyncAfter(deadline: .now() + 0.01) {
                guard !self.closed || command == 3 else { return }
                self.onStatus?(status)
                // The module restarts on its new image, dropping the link.
                if command == 3 && status == 0 {
                    self.queue.asyncAfter(deadline: .now() + 0.05) {
                        self.sensor.drop("the Bluetooth module restarted on its new firmware")
                    }
                }
            }
        }
    }

    func drop() {
        sensor.drop("the link was dropped for the Bluetooth module's update")
    }

    func close() async {
        queue.sync { closed = true }
    }
}
