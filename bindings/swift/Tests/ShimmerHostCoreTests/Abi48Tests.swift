// C ABI 48 through the Swift binding: the docked calibration, the unit's flag and the image in its
// RAM, read and cleared over the dock. On the Shimmer3R the dock_calibration_dump_shimmer3r trace
// connects, with the frames the dock protocol's document gives.

import Foundation
import ShimmerHostCore
import ShimmerLogAndStream
import Testing

private let calibrationTrace = "logandstream/dock_calibration_dump_shimmer3r.trace"

/// One of a trace's calls: its name, its clocks and its argument.
private typealias TraceCall = (op: String, m: UInt64, w: UInt64, arg: String)

/// The trace's calls, in order.
private func calls(_ trace: String) throws -> [TraceCall] {
    try lines(of: trace).compactMap { line -> TraceCall? in
        let call = line.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        guard call[0] == "call" else { return nil }
        return (op: call[1], m: UInt64(call[2])!, w: UInt64(call[3])!, arg: call.count > 4 ? call[4] : "")
    }
}

/// A dock connected to the Shimmer3R the trace records: its connect and the replies it read, up to
/// its first other call.
private func docked() throws -> DockProtocol {
    let d = DockProtocol()
    for c in try calls(calibrationTrace) {
        if c.op == "connect" {
            _ = try d.connect(monotonicMs: c.m, wallMs: c.w)
        } else if c.op == "receive" {
            _ = try d.receive(bytes(hex: c.arg), monotonicMs: c.m, wallMs: c.w)
        } else {
            break
        }
    }
    try #require(try d.state == .ready)
    return d
}

@Suite struct Abi48Tests {
    @Test func theBindingsCodesAreTheHeaders() throws {
        #expect(libraryAbiVersion() == 48)
        let text = try String(
            contentsOf: repository.appendingPathComponent("include/shimmer_host_core.h"), encoding: .utf8)
        func defined(_ name: String) -> Int32? {
            for line in text.split(whereSeparator: \.isNewline) where line.hasPrefix("#define \(name) ") {
                return Int32(line.split(separator: " ")[2])
            }
            return nil
        }
        #expect(defined("SHIMMER_HOST_CORE_ABI_VERSION") == 48)
        #expect(EventType.calibrationDump.rawValue == defined("SHIMMER_EVENT_LOGANDSTREAM_CALIBRATION_DUMP"))
        #expect([DockRequest.readCalibrationFlags, .readCalibrationDump, .clearCalibrationFlag].map(\.rawValue) == [
            defined("SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CALIBRATION_FLAGS"),
            defined("SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CALIBRATION_DUMP"),
            defined("SHIMMER_LOGANDSTREAM_DOCK_REQUEST_CLEAR_CALIBRATION_FLAG"),
        ])
        #expect(DockOutcome.changedDuringRead.rawValue == defined("SHIMMER_LOGANDSTREAM_DOCK_CHANGED_DURING_READ"))
        #expect(Int32(DockProtocol.calibrationRamNewer) == defined("SHIMMER_LOGANDSTREAM_DOCK_CALIBRATION_RAM_NEWER"))
        #expect(Int32(DockProtocol.calibrationRamSize) == defined("SHIMMER_LOGANDSTREAM_DOCK_CALIBRATION_RAM_SIZE"))
        #expect(DockProtocol.calibrationRamNewer == 1)
        #expect(DockProtocol.calibrationRamSize == 1024)

        let r = try #require(DockResult(values: [12, 8], message: "changed"))
        #expect(r.request == .readCalibrationDump)
        #expect(r.outcome == .changedDuringRead)
        #expect(r.values == [12, 8])
    }

    @Test func aCalibrationDumpReadsAsItsFlagsCountAndImageAndNoOtherEventDoes() throws {
        let flags = try #require(Event(type: .calibrationDump, values: [1, 255]).calibrationDump)
        #expect(flags == DockCalibrationDump(flags: 1, count: 255, image: Data()))
        #expect(flags.ramNewer)
        #expect(Event(type: .calibrationDump, values: [2, 0]).calibrationDump?.ramNewer == false)
        #expect(Event(type: .calibrationDump).calibrationDump == nil, "no values")
        #expect(Event(type: .dockResult, values: [11, 0]).calibrationDump == nil)
        #expect(Event(type: .expansionBoardMemory, values: [0], packet: Data([1, 2])).calibrationDump == nil)
        #expect(Event(type: .calibrationDump, values: [0, 7]).dock == nil)
    }

    // The three calls before connect, and the dock's other calls for the same answer. The dock has
    // no close of its own: it is freed with the object.
    @Test(arguments: ["read_calibration_flags", "read_calibration_dump", "clear_calibration_flag", "enter_bootloader"])
    func aCallBeforeConnectSendsNothingAndFailsTheDock(_ name: String) throws {
        let d = DockProtocol()
        let out: Output
        switch name {
        case "read_calibration_flags": out = try d.readCalibrationFlags(monotonicMs: mono, wallMs: wall)
        case "read_calibration_dump": out = try d.readCalibrationDump(monotonicMs: mono, wallMs: wall)
        case "clear_calibration_flag": out = try d.clearCalibrationFlag(monotonicMs: mono, wallMs: wall)
        default: out = try d.enterBootloader(seconds: 0, monotonicMs: mono, wallMs: wall)
        }
        #expect(out.writes.isEmpty)
        #expect(out.events.map(\.type) == [.error, .stateChanged])
        #expect(out.events.first?.message == "\(name)() called in state Disconnected")
        #expect(out.events.last?.state == .failed)
        #expect(try d.state == .failed)
    }

    @Test func theFlagsReadIsReadCalibDumpWithLengthZeroThenTheFlagsAndTheCount() throws {
        let d = try docked()
        var out = try d.readCalibrationFlags(monotonicMs: mono, wallMs: wall)
        #expect(out.writes.map { hex($0) } == ["240305010d0000005742"])
        #expect(out.events.isEmpty)
        #expect(d.nextDeadline == mono + 500)

        // The flag clear, the count 7.
        out = try d.receive(bytes(hex: "240204010d00070126"), monotonicMs: mono, wallMs: wall)
        #expect(out.writes.isEmpty)
        #expect(out.events.map(\.type) == [.calibrationDump, .dockResult])
        #expect(out.events.first?.packet == Data(), "no image: empty, not nil")
        let clear = try #require(out.events.first?.calibrationDump)
        #expect(clear == DockCalibrationDump(flags: 0, count: 7, image: Data()))
        #expect(!clear.ramNewer)
        let r = try #require(out.events.last?.dock)
        #expect(r.request == .readCalibrationFlags)
        #expect(r.outcome == .complete)
        #expect(r.message.contains("the flag is clear"))
        #expect(d.nextDeadline == nil)

        // The flag set, the count 9.
        out = try d.readCalibrationFlags(monotonicMs: mono, wallMs: wall)
        #expect(out.writes.map { hex($0) } == ["240305010d0000005742"])
        out = try d.receive(bytes(hex: "240204010d01093e32"), monotonicMs: mono, wallMs: wall)
        let raised = try #require(out.events.first?.calibrationDump)
        #expect(raised == DockCalibrationDump(flags: 1, count: 9, image: Data()))
        #expect(raised.ramNewer)
        #expect(out.events.last?.dock?.message.contains("the flag is set") == true)
        #expect(try d.state == .ready)
    }

    @Test func theImageIsReadWholeInPagesOf128AndAgainWhenItsCountMoves() throws {
        let d = try docked()
        let out = try d.readCalibrationDump(monotonicMs: mono, wallMs: wall)
        #expect(out.writes.map { hex($0) } == ["240305010d8000000d79"], "the first page, 128 bytes at 0")
        // The trace's replies to it: the count moves from 7 to 8 at the third page.
        let trace = try calls(calibrationTrace)
        let start = try #require(trace.firstIndex(where: { $0.op == "readcalibrationdump" })) + 1
        var events: [Event] = []
        for c in trace[start...].prefix(while: { $0.op == "receive" }) {
            events += try d.receive(bytes(hex: c.arg), monotonicMs: c.m, wallMs: c.w).events
        }
        #expect(events.map(\.type) == [.discarded, .calibrationDump, .dockResult])
        #expect(events.first?.message?.contains("from 7 to 8") == true)
        let dump = try #require(events.count == 3 ? events[1].calibrationDump : nil)
        #expect(dump.flags == 1)
        #expect(dump.count == 8)
        #expect(dump.ramNewer)
        #expect(dump.image.count == 505)
        let length = Int(dump.image[dump.image.startIndex]) | Int(dump.image[dump.image.startIndex + 1]) << 8
        #expect(length == 503, "its two length bytes, which do not count themselves")
        #expect(dump.image.count <= 2 + DockProtocol.calibrationRamSize)
        let r = try #require(events.last?.dock)
        #expect(r.request == .readCalibrationDump)
        #expect(r.outcome == .complete)
        #expect(r.message.hasPrefix("505 byte(s)"))

        // A calibration dump as the card's file holds one: the Shimmer3R's, LogAndStream v1.01.016.
        let parsed = try CalibrationCodecs.parseDump(dump.image)
        #expect(parsed.statedLength == 503)
        let version = CalibrationDumpVersion(
            hardwareVersion: 10, firmwareIdentifier: 3, firmwareMajor: 1, firmwareMinor: 1, firmwareInternal: 16)
        #expect(parsed.version == version)
        #expect(!parsed.records.isEmpty)
    }

    @Test func theFlagIsClearedWithWriteCalibDumpZeroCompleteOnTheAck() throws {
        let d = try docked()
        var out = try d.clearCalibrationFlag(monotonicMs: mono, wallMs: wall)
        #expect(out.writes.map { hex($0) } == ["240103010d00f2cd"])
        #expect(out.events.isEmpty)
        out = try d.receive(bytes(hex: "24ffd9b2"), monotonicMs: mono, wallMs: wall)
        #expect(out.events.map(\.type) == [.dockResult])
        let r = try #require(out.events.first?.dock)
        #expect(r.request == .clearCalibrationFlag)
        #expect(r.outcome == .complete)
        #expect(try d.state == .ready)
    }

    @Test func firmwareWithoutThePropertyAnswersBadCmdNotSupportedAndTheDockStaysReady() throws {
        let d = try docked()
        let asked = try d.readCalibrationFlags(monotonicMs: mono, wallMs: wall)
        #expect(asked.writes.map { hex($0) } == ["240305010d0000005742"])
        let out = try d.receive(bytes(hex: "24fcba82"), monotonicMs: mono, wallMs: wall)
        #expect(out.events.map(\.type) == [.dockResult])
        let r = try #require(out.events.first?.dock)
        #expect(r.request == .readCalibrationFlags)
        #expect(r.outcome == .badCommand)
        #expect(r.message.contains("not supported"))
        #expect(try d.state == .ready)
        #expect(d.nextDeadline == nil)
    }
}
