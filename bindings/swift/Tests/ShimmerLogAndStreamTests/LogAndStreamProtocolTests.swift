import ShimmerLogAndStream
import XCTest

final class LogAndStreamProtocolTests: XCTestCase {

    private let mono: UInt64 = 1000
    private let wall: UInt64 = 1_790_960_000_000

    func testTheLibraryIsTheVersionThisBindingWasBuiltFor() {
        XCTAssertEqual(LogAndStreamProtocol.libraryAbiVersion, LogAndStreamProtocol.abiVersion)
        XCTAssertEqual(LogAndStreamProtocol.libraryVersion, "0.1.0")
    }

    func testANewProtocolIsDisconnectedWithNothingPending() {
        let p = LogAndStreamProtocol()
        XCTAssertEqual(p.state, .disconnected)
        XCTAssertNil(p.nextDeadline)
        XCTAssertTrue(p.samplingRate.isNaN)
        XCTAssertTrue(p.channels.isEmpty)
    }

    func testTheHandshakeStartsOnTheMonotonicClock() throws {
        let p = LogAndStreamProtocol()
        var out = try p.connect(monotonicMs: mono, wallMs: wall)
        XCTAssertTrue(out.writes.isEmpty)
        XCTAssertEqual(p.nextDeadline, mono + 300)
        // The wall clock jumping a day ahead does not start it early.
        XCTAssertTrue(try p.tick(monotonicMs: mono + 299, wallMs: wall + 86_400_000).isEmpty)
        out = try p.tick(monotonicMs: mono + 300, wallMs: wall)
        XCTAssertEqual(out.writes, [[0x3F]])
    }

    func testALinkLostReasonComesBackAsGiven() throws {
        let p = LogAndStreamProtocol()
        try p.connect(monotonicMs: mono, wallMs: wall)
        let reason = "déconnecté: 设备已关闭"
        let out = try p.linkLost(reason, monotonicMs: mono + 10, wallMs: wall + 10)
        XCTAssertEqual(out.events.first, .linkLost(reason))
        XCTAssertEqual(p.state, .disconnected)
    }

    /// An empty array has no base address; the C interface takes NULL with a length of 0.
    func testAnEmptyReceiveIsAccepted() throws {
        let p = LogAndStreamProtocol()
        try p.connect(monotonicMs: mono, wallMs: wall)
        XCTAssertNoThrow(try p.receive([], monotonicMs: mono + 1, wallMs: wall + 1))
        XCTAssertEqual(p.state, .connecting)
    }
}
