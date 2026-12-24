// C ABI 51 through the Swift binding: a Verisense session's queries, as a host uses them: their
// codes and names, the reply read as fields, the clock set, and what each refuses. Every query is
// replayed by TraceReplayTests.

import Foundation
import ShimmerHostCore
import ShimmerVerisense
import Testing

/// A session through its bootstrap, READY, with the clock trace's unit.
private func readySession() throws -> VerisenseSession {
    let s = VerisenseSession()
    _ = try s.connect(monotonicMs: 1000)
    let text = try String(
        contentsOf: traces.appendingPathComponent(tracePath("verisense_session_clock_read_and_set")), encoding: .utf8)
    let received = text.split(whereSeparator: \.isNewline).map { $0.split(separator: "\t").map(String.init) }
        .filter { $0.count > 3 && $0[0] == "call" && $0[1] == "receive" }
    for call in received.prefix(2) {
        _ = try s.receive(bytes(hex: call[3]), monotonicMs: UInt64(call[2])!)
    }
    #expect(try s.state == .ready)
    return s
}

@Suite struct Abi51Tests {
    @Test func theQueriesCodesAndNamesAreTheLibrarys() throws {
        #expect(libraryAbiVersion() == 53)
        let text = try String(
            contentsOf: repository.appendingPathComponent("include/shimmer_host_core.h"), encoding: .utf8)
        func defined(_ name: String) -> Int32? {
            for line in text.split(whereSeparator: \.isNewline) where line.hasPrefix("#define \(name) ") {
                return Int32(line.split(separator: " ")[2])
            }
            return nil
        }
        #expect(EventType.verisenseQueryResult.rawValue == defined("SHIMMER_EVENT_VERISENSE_QUERY_RESULT"))
        #expect(VerisenseQuery.allCases.map(\.name) == [
            "status", "status2", "time", "set_time", "ble_link_parameters", "ble_link_optimisation",
            "pending_events", "event_log", "record_buffer_details", "rwc_schedule", "flash_lookup_table",  // C ABI 53
            "production_config", "operational_config",
        ])
        for query in VerisenseQuery.allCases {
            #expect(query.rawValue == defined("SHIMMER_VERISENSE_QUERY_\(query.name.uppercased())"))
        }
    }

    @Test func aQuerysReplyIsReadAsFields() throws {
        let s = try readySession()
        #expect(try s.query(.time, monotonicMs: 1040).writes.map(\.bytes) == [bytes(hex: "150000")])
        let events = try s.receive(bytes(hex: "350700f888c801ae0700"), monotonicMs: 1060).events
        #expect(events.map(\.type) == [.verisenseQueryResult])
        let result = try #require(events.first?.verisenseQueryResult)
        #expect(result.query == .time && result.complete)
        let clock = try VerisenseMessages().parsePayload(.time, try #require(result.payload))
        #expect(clock.fields.number("minutes") == 29_919_480)
        #expect(clock.fields.number("ticks") == 1966)
        #expect(try s.state == .ready)
    }

    @Test func theClockIsSetAndATimeBefore1970IsNotSent() throws {
        let s = try readySession()
        #expect(try s.setTime(1_795_172_400_000, monotonicMs: 1040).writes.map(\.bytes) == [bytes(hex: "2507003489c801000000")])
        let set = try #require(try s.receive(bytes(hex: "450000"), monotonicMs: 1060).events.first?.verisenseQueryResult)
        #expect(set.query == .setTime && set.complete && set.payload == nil && set.message == "the clock set")
        let out = try s.setTime(-1, monotonicMs: 1080)
        #expect(out.writes.isEmpty)
        let refused = try #require(out.events.first?.verisenseQueryResult)
        #expect(refused.query == .setTime && !refused.complete && refused.payload == nil)
        #expect(try s.state == .ready)
    }

    @Test func whatAQueryRefusesLeavesTheSessionAsItWas() throws {
        let s = VerisenseSession()
        #expect(throws: ShimmerLibraryError.invalidArgument("a clock is set with setTime, which takes the time")) {
            _ = try s.query(.setTime)
        }
        #expect(try s.state == .disconnected)
        // Before the bootstrap a query is out of place: the session fails, as for any call.
        let error = try #require(try s.query(.status2, monotonicMs: 0).events.first { $0.type == .error })
        #expect(error.verisenseCause == .refused)
        #expect(try s.state == .failed)
    }
}
