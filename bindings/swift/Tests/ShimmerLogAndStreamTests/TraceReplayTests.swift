import ShimmerLogAndStream
import XCTest

/// Every conformance trace of the protocol (conformance/traces, see conformance/README.md) replayed
/// through the Swift binding: each call made through `LogAndStreamProtocol`, and what it produced
/// written back in the trace's form, must be the trace's lines exactly. Values are compared as their
/// IEEE bits. The SD data file traces, which share the folder, are not the protocol's: this binding
/// does not read SD data files yet.
final class TraceReplayTests: XCTestCase {

    /// The first line of an SD data file trace.
    static let sdHeader = "shimmer-logandstream-sd-trace\t1"

    func testThereAreTraces() throws {
        let protocolTraces = try Traces.files().filter { try Traces.lines($0).first != Self.sdHeader }
        XCTAssertFalse(protocolTraces.isEmpty, "no protocol traces in \(Traces.directory.path)")
    }

    func testEveryTraceReplaysIdentically() throws {
        var replayed = 0
        var failures: [String] = []
        for file in try Traces.files() {
            let lines = try Traces.lines(file)
            if lines.first == Self.sdHeader {
                continue
            }
            replayed += 1
            if let failure = try replay(file.lastPathComponent, lines) {
                failures.append(failure)
            }
        }
        XCTAssertEqual(failures, [], "\(failures.count) of \(replayed) traces differ")
    }

    /// Replays one trace; nil if it reproduces exactly, else where it first differs.
    private func replay(_ name: String, _ lines: [String]) throws -> String? {
        guard lines.first == Traces.header else {
            return "\(name): not a version 1 trace"
        }
        let p = LogAndStreamProtocol()
        var i = 1
        while i < lines.count {
            let call = Traces.fields(lines[i])
            guard call.count >= 4, call[0] == "call", let mono = UInt64(call[2]), let wall = UInt64(call[3]) else {
                return "\(name) line \(i + 1): not a call"
            }
            let out: Output
            switch call[1] {
            case "connect":
                out = try p.connect(monotonicMs: mono, wallMs: wall)
            case "receive":
                out = try p.receive(Traces.unhex(call[4]), monotonicMs: mono, wallMs: wall)
            case "tick":
                out = try p.tick(monotonicMs: mono, wallMs: wall)
            case "start":
                out = try p.startStreaming(monotonicMs: mono, wallMs: wall)
            case "stop":
                out = try p.stopStreaming(monotonicMs: mono, wallMs: wall)
            case "ratetest":
                out = try p.startDataRateTest(durationMs: UInt32(call[4])!, monotonicMs: mono, wallMs: wall)
            case "linklost":
                out = try p.linkLost(call[4], monotonicMs: mono, wallMs: wall)
            default:
                return "\(name) line \(i + 1): unknown call \(call[1])"
            }
            var end = i + 1
            while end < lines.count && !lines[end].hasPrefix("call\t") {
                end += 1
            }
            let expected = Array(lines[(i + 1)..<end])
            let actual = Traces.lines(out, p)
            if actual != expected {
                let common = min(expected.count, actual.count)
                let at = (0..<common).first { expected[$0] != actual[$0] } ?? common
                let want = at < expected.count ? expected[at] : "(nothing)"
                let got = at < actual.count ? actual[at] : "(nothing)"
                return "\(name): the output of the call on line \(i + 1), at line \(i + 2 + at): expected \(want), got \(got)"
            }
            i = end
        }
        return nil
    }
}
