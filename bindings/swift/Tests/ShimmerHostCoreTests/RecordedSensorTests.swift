// The recorded sensor (the core's, C ABI 25) through the Swift binding: its test hooks (bindings/HOST.md)
// on a Verisense, a hold kept across links, and a NACK on the recorded Shimmer3R; what a replay
// cannot give, which the device keeps across the links a host opens to it (the link's checksum mode,
// its red LED, the Bluetooth module's version after an update); and the module update channel. As
// the TypeScript binding's traceSensor tests check it, at the bytes, since this package has no
// session.

import Foundation
import ShimmerHostCore
import ShimmerIf820
import Testing

/// A trace's text, from conformance/traces or another folder of conformance/.
private func recordedTrace(_ name: String, _ folder: String = "traces") throws -> String {
    let file = folder == "traces"
        ? traces.appendingPathComponent(tracePath(name))
        : repository.appendingPathComponent("conformance/\(folder)/\(name).trace")
    return try String(contentsOf: file, encoding: .utf8)
}

/// What the recorded Verisense answers a host from: what a host does on connecting first, then the
/// bootstrap, the calibration read and the stream.
private func recordedVerisense() throws -> RecordedSensor {
    try RecordedSensor(traces: [
        recordedTrace("verisense_session_host_view", "library-traces"),
        recordedTrace("verisense_session_bootstrap"),
        recordedTrace("verisense_session_calibration_read"),
        recordedTrace("verisense_session_streaming"),
    ])
}

/// Every chunk a link delivered and every loss it reported, from the sensor's queue.
private final class Delivered: @unchecked Sendable {
    private let lock = NSLock()
    private var _chunks: [Data] = []
    private var _lost: [String] = []

    func add(_ chunk: Data) {
        lock.lock()
        _chunks.append(chunk)
        lock.unlock()
    }

    func lose(_ why: String) {
        lock.lock()
        _lost.append(why)
        lock.unlock()
    }

    func clear() {
        lock.lock()
        _chunks = []
        lock.unlock()
    }

    var chunks: [Data] {
        lock.lock()
        defer { lock.unlock() }
        return _chunks
    }

    var lost: [String] {
        lock.lock()
        defer { lock.unlock() }
        return _lost
    }

    /// Every byte, in order.
    var bytes: [UInt8] { chunks.flatMap { [UInt8]($0) } }
}

/// The link opened, and what it delivers.
private func delivered(by link: TraceSensor) async throws -> Delivered {
    let d = Delivered()
    try await link.open(onBytes: { d.add($0) }, onLost: { d.lose($0) })
    return d
}

/// Waits for `done`, at most `seconds`; whether it came.
private func soon(_ seconds: Double = 2, _ done: () -> Bool) async -> Bool {
    let end = Date().addingTimeInterval(seconds)
    while !done() && Date() < end {
        try? await Task.sleep(nanoseconds: 10_000_000)
    }
    return done()
}

private func pause(ms: UInt64) async {
    try? await Task.sleep(nanoseconds: ms * 1_000_000)
}

/// Waits until `done` holds, or 2 s have passed: an answer's arrival, which a slow machine (a CI
/// runner) can take far longer than usual to deliver. A check that nothing arrives still pauses.
private func settle(until done: () -> Bool) async {
    for _ in 0..<400 where !done() {
        await pause(ms: 5)
    }
}

/// A number as four bytes, LSB first.
private func le32(_ value: UInt32) -> Data {
    Data((0..<4).map { UInt8(truncatingIfNeeded: value >> (8 * $0)) })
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

@Suite(.serialized) struct RecordedSensorTests {
    @Test func whatItAnswersFromItsTraces() throws {
        let shimmer = try RecordedSensor(traces: [recordedTrace("shimmer3r_session")])
        #expect(shimmer.answers == .logAndStream && shimmer.name == "Shimmer3R (recorded)")
        let verisense = try recordedVerisense()
        #expect(verisense.answers == .verisense && verisense.verisense && verisense.name == "Verisense (recorded)")
        #expect(throws: ShimmerLibraryError.self) { try RecordedSensor(traces: ["hello"]) }
    }

    @Test func theHooksHoldARequestsAnswersFailTheNextOfAKindOnceAndDropTheLink() async throws {
        let device = try recordedVerisense()
        let link = device.link()
        let got = try await delivered(by: link)

        let hold = link.holdReplies(0x1C)
        link.write(bytes(hex: "1c0000"))
        await pause(ms: 60)
        #expect(hold.held == 1)
        #expect(got.chunks.isEmpty, "held")
        // Other requests are answered meanwhile.
        link.write(bytes(hex: "150000"))
        await settle { got.chunks.count >= 1 }
        #expect(got.chunks.map { $0.first } == [0x35])
        hold.release()
        #expect(hold.held == 0)
        await settle { got.chunks.count >= 2 }
        #expect(got.chunks.map { $0.first } == [0x35, 0x3C])

        // The next calibration read NACKed; the one after it answered as recorded.
        got.clear()
        try device.failNext(bytes(hex: "1d0000"), reply: bytes(hex: "7d0000"))
        link.write(bytes(hex: "1d0000"))
        await pause(ms: 30)
        link.write(bytes(hex: "1d0000"))
        await settle { got.chunks.count >= 2 }
        let chunks = got.chunks
        try #require(chunks.count >= 2)
        #expect(hex(chunks[0]) == "7d0000")
        #expect(chunks[1].first == 0x3D)

        #expect(device.drop("out of range"))
        #expect(got.lost == ["out of range"])
        link.write(bytes(hex: "1c0000"))
        await pause(ms: 30)
        #expect(device.writes.count == 4, "a write after the drop goes nowhere")
        #expect(!device.drop(), "none open")
    }

    @Test func aHoldSetBeforeAConnectionHoldsItsWritesAndAReleasedWriteOnALinkSinceClosedIsNotAnswered()
        async throws
    {
        let device = try recordedVerisense()
        let hold = device.holdReplies(0x13)
        let first = device.link()
        let firstGot = try await delivered(by: first)
        first.write(bytes(hex: "130000"))
        await first.close()
        let second = device.link()
        let secondGot = try await delivered(by: second)
        second.write(bytes(hex: "130000"))
        #expect(hold.held == 2)
        hold.release()
        await settle { !secondGot.chunks.isEmpty }
        await pause(ms: 60)
        #expect(firstGot.chunks.isEmpty, "the closed link's write unanswered")
        #expect(secondGot.chunks.first?.first == 0x33)
        await second.close()
    }

    @Test func eachLinkStartsWithNoChecksumAndTheRedLedStaysAsItWasLeft() async throws {
        let device = try RecordedSensor(traces: [recordedTrace("shimmer3r_session")])
        let first = device.link()
        let got = try await delivered(by: first)
        first.write(Data([0x3F]))
        #expect(await soon { got.bytes.count >= 3 })
        await pause(ms: 30)
        #expect(got.bytes == [0xFF, 0x25, 0x0A], "the version, with no checksum")
        // SET_CRC for two bytes: its ACK comes in the new mode, with the CRC-16 of the ACK.
        got.clear()
        first.write(Data([0x8B, 0x02]))
        #expect(await soon { got.bytes.count >= 3 })
        await pause(ms: 30)
        #expect(got.bytes == [0xFF, 0xF4, 0x65])
        // The red LED toggled, which no recording here makes: acknowledged, and kept.
        got.clear()
        first.write(Data([0x06]))
        #expect(await soon { got.bytes.count >= 3 })
        #expect(got.bytes == [0xFF, 0xF4, 0x65])
        // A NACK given for the next status read, framed for the link.
        got.clear()
        try device.failNext(0x72, reply: Data([0xFE]))
        first.write(Data([0x72]))
        #expect(await soon { got.bytes.count >= 3 })
        #expect(got.bytes.first == 0xFE && got.bytes.count == 3, "a NACK and a two-byte checksum")
        await first.close()

        let second = device.link()
        let again = try await delivered(by: second)
        second.write(Data([0x3F]))
        #expect(await soon { again.bytes.count >= 3 })
        await pause(ms: 30)
        #expect(again.bytes == [0xFF, 0x25, 0x0A], "a new link has no checksum")
        // The status, with the red LED the first link left on: bit 7 of its first byte.
        again.clear()
        second.write(Data([0x72]))
        #expect(await soon { again.bytes.count >= 4 })
        let status = again.bytes
        #expect(Array(status.prefix(3)) == [0xFF, 0x8A, 0x71])
        #expect(status.count >= 4 && status[3] & 0x80 != 0, "the red LED on")
        // A status pushed, framed for this link: no checksum.
        again.clear()
        try device.push(Data([0x8A, 0x71, 0x25, 0x00]))
        #expect(await soon { again.bytes.count >= 4 })
        await pause(ms: 30)
        #expect(again.bytes == [0x8A, 0x71, 0x25, 0x00])
        await second.close()
        #expect(device.writes.count == 6, "every write either link made")
    }

    @Test func theUpdateChannelTakesAnImageAndTheModuleRestartsOnItsNewVersion() async throws {
        let device = try RecordedSensor(traces: [recordedTrace("shimmer3r_session")])
        let version = "CYW20820 app=v01.04.18.18"
        try device.setVersionAfterUpdate(version)
        let link = device.link()
        let got = try await delivered(by: link)
        let statuses = Delivered()
        let channel = link.moduleUpdate()
        #expect(try await channel.open(onStatus: { statuses.add(Data([$0])) }) == .plain)
        let image = Data((0..<100).map { UInt8($0) })
        try await channel.write(toData: false, Data([2]) + le32(UInt32(image.count)))  // PREPARE_DOWNLOAD
        try await channel.write(toData: true, image)
        try await channel.write(toData: false, Data([3]) + le32(crc32(image)))  // VERIFY
        // The module restarts on its new image, which drops the link.
        #expect(await soon { !got.lost.isEmpty })
        #expect(statuses.bytes == [0, 0])
        #expect(got.lost == ["the Bluetooth module restarted on its new firmware"])
        await channel.close()

        // The next connection: GET_BT_VERSION_STR answered with the new version.
        let next = device.link()
        let again = try await delivered(by: next)
        next.write(Data([0xA1]))
        #expect(await soon { again.bytes.count >= 3 + version.utf8.count })
        #expect(again.bytes == [0xFF, 0xA2, UInt8(version.utf8.count)] + Array(version.utf8))
        await next.close()
    }

    @Test func aModuleThatRefusesVerifySaysSoAndKeepsTheLink() async throws {
        let device = try RecordedSensor(traces: [recordedTrace("shimmer3r_session")])
        try device.setUpdateOptions(RecordedUpdateOptions(refuseVerify: true))
        let link = device.link()
        let got = try await delivered(by: link)
        let statuses = Delivered()
        let channel = link.moduleUpdate()
        _ = try await channel.open(onStatus: { statuses.add(Data([$0])) })
        let image = Data(repeating: 0x5A, count: 64)
        try await channel.write(toData: false, Data([2]) + le32(UInt32(image.count)))
        try await channel.write(toData: true, image)
        try await channel.write(toData: false, Data([3]) + le32(crc32(image)))
        #expect(await soon { statuses.bytes.count >= 2 })
        await pause(ms: 120)
        #expect(statuses.bytes == [0, 3], "VERIFY refused")
        #expect(got.lost.isEmpty, "no restart")
        await channel.close()
        await link.close()
    }
}
