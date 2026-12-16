// The NeuroLynQ Span (C ABI 41) through SpanProtocol, with bytes captured from a Span and its nodes:
// the typed fields of its events (the staged traces check them line by line; here each is checked by
// name), its queries, a call refused unsent, and a value that does not fit; and each of the Span's
// codes and functions as the header defines them, which the traces cannot see.

import Foundation
import ShimmerHostCore
import ShimmerNeuroLynq
import Testing

private func unhex(_ text: String) -> Data { bytes(hex: text.replacingOccurrences(of: " ", with: "")) }

// Captured from a Span (firmware 2.1.0) and two nodes.
private let rxVer = unhex("24 02 09 01 03 07 0B 00 02 00 01 00 33 FD")
private let rxSettingsTrial = unhex("24 02 09 09 00 13 9B C8 00 00 03 34 E8 E8")
private let rxAck = unhex("24 FF D9 B2")
private let rxSettingsChannel20 = unhex("24 02 09 09 00 14 9B C8 00 00 03 34 AC F1")
private let rxStatusNode1 = unhex("24 02 10 09 06 00 00 00 01 9D 00 FB 09 C0 C0 08 00 00 E9 CA 6C")
private let rxDataNode1 = unhex("24 02 0B 09 06 00 00 00 01 9B A8 02 FF E9 B1 7E")
private let rxSpectrum = unhex(
    "2402580907d4d3d3d2d2d2d2d2d2d2d1d1d0d0d0d2d1d1cecfcfcfcfd1cfcfcfcfcecfd1d0d0d0e0d0d2d3d0cfd0d0d0d1d0cfcfd1d0"
        + "d0cfcfcfcfcfd3d0d0cfd4cfcfcfcff3f1cececfcfcfcfcfcfcfcfd3d2cfcfd0cfcfcfcfcfc110")

private let t: UInt64 = 1_790_960_000_000

private func only(_ output: Output, _ type: EventType) throws -> Event {
    let matching = output.events.filter { $0.type == type }
    try #require(matching.count == 1, "one \(type) event, not \(matching.count)")
    return matching[0]
}

private func ready() throws -> SpanProtocol {
    let span = SpanProtocol()
    #expect(hex(try span.connect(monotonicMs: 1000, wallMs: t).writes[0]) == "2403020103cadc")
    _ = try span.receive(rxVer, monotonicMs: 1005, wallMs: t + 5)
    let output = try span.receive(rxSettingsTrial, monotonicMs: 1010, wallMs: t + 10)
    #expect(
        try only(output, .spanSettings).spanSettings
            == SpanSettings(channel: 19, group: 0x9BC8, address: 0, windowTicks: 820))
    #expect(try only(output, .initialised).message?.hasPrefix("Span, firmware 2.1.0, channel 19") == true)
    #expect(try span.state == .ready)
    return span
}

/// The header, and its `#define`s.
private let cHeader = (try? String(
    contentsOf: repository.appendingPathComponent("include/shimmer_host_core.h"), encoding: .utf8)) ?? ""

private func defined(_ name: String) -> Int? {
    let regex = try! NSRegularExpression(pattern: "^#define \(name) (\\d+)", options: .anchorsMatchLines)
    let range = NSRange(cHeader.startIndex..., in: cHeader)
    guard let m = regex.firstMatch(in: cHeader, range: range), let r = Range(m.range(at: 1), in: cHeader) else {
        return nil
    }
    return Int(cHeader[r])
}

/// The names a pattern's first group matches in a text, once each.
private func matches(_ pattern: String, in text: String) -> Set<String> {
    let regex = try! NSRegularExpression(pattern: pattern)
    return Set(
        regex.matches(in: text, range: NSRange(text.startIndex..., in: text)).compactMap {
            Range($0.range(at: 1), in: text).map { String(text[$0]) }
        })
}

/// A Swift name in the header's form: requestData as REQUEST_DATA.
private func snake(_ name: String) -> String {
    name.reduce(into: "") { out, c in
        if c.isUppercase && !out.isEmpty { out += "_" }
        out += c.uppercased()
    }
}

@Suite struct SpanTests {
    @Test func connectIdentifiesTheSpanAndReadsItsSettings() throws {
        let fresh = SpanProtocol()
        #expect(try fresh.state == .disconnected)
        #expect(fresh.spanVersion == nil)
        #expect(fresh.settings == nil)
        let span = try ready()
        let version = SpanVersion(hardware: 7, firmwareIdentifier: 11, major: 2, minor: 1, internalVersion: 0)
        #expect(span.spanVersion == version)
        #expect(span.spanVersion?.firmwareText == "2.1.0")
        #expect(span.settings == SpanSettings(channel: 19, group: 0x9BC8, address: 0, windowTicks: 820))
        #expect(span.nextDeadline == nil)
    }

    @Test func aSettingsWriteEndsWithTheSettingsReadBackAndItsResult() throws {
        let span = try ready()
        _ = try span.writeSettings(
            SpanSettings(channel: 20, group: 0x9BC8, address: 0, windowTicks: 820), monotonicMs: 1100, wallMs: t + 100)
        _ = try span.receive(rxAck, monotonicMs: 1110, wallMs: t + 110)
        let output = try span.receive(rxSettingsChannel20, monotonicMs: 1120, wallMs: t + 120)
        #expect(try only(output, .spanSettings).spanSettings?.channel == 20)
        let result = try #require(try only(output, .spanResult).span)
        #expect(result.request == .writeSettings)
        #expect(result.outcome == .complete)
        #expect(result.complete)
        #expect(span.settings?.channel == 20)
    }

    @Test func aNodesStatusAndReadingArriveAsTypedEventsEachWithItsFrame() throws {
        let span = try ready()
        try span.setSweep(windowTicks: SpanProtocol.defaultWindowTicks, highestAddress: 1)
        let sent = try span.requestStatus(SpanProtocol.broadcast, monotonicMs: 1100, wallMs: t + 100)
        #expect(hex(sent.writes[0]) == "2401060905ffff9c0015cd")
        let status = try only(try span.receive(rxStatusNode1, monotonicMs: 1105, wallMs: t + 105), .nodeStatus)
        #expect(status.nodeStatus == NodeStatus(status: 0, batteryAdc: 0x09FB, charger: 0xC0, usedKib: 2240))
        let frame = try #require(status.frame)
        #expect(frame.source == 1)
        #expect(frame.destination == 0)
        #expect(frame.am == 0x9D)
        #expect(frame.rssiRaw == -23)
        #expect(frame.rssiDbm == -68)
        #expect(frame.monotonicMs == 1105)
        #expect(frame.wallMs == t + 105)
        #expect(hex(frame.payload) == "00fb09c0c0080000")
        // The highest node 0x0001: one slot of 131 ticks, a 4 ms sweep.
        let swept = try #require(try only(try span.tick(monotonicMs: 1104, wallMs: t + 104), .spanResult).span)
        #expect(swept.request == .requestStatus)
        #expect(swept.message == "GET_STATUS: to every node; 1 node(s) answered within the 4 ms sweep")

        _ = try span.requestData(1, monotonicMs: 1200, wallMs: t + 200)
        let output = try span.receive(rxDataNode1, monotonicMs: 1205, wallMs: t + 205)
        #expect(try only(output, .nodeData).nodeData == NodeData(gsrRange: 0, gsrAdc: 0x02A8))
        let answered = try #require(try only(output, .spanResult).span)
        #expect(answered.request == .requestData)
        #expect(answered.message == "GET_DATA: node 0x0001 answered RSP_DATA")
    }

    @Test func aSpectrumScanGivesEachMhzFrom2400() throws {
        let span = try ready()
        #expect(hex(try span.spectrumScan(monotonicMs: 1100, wallMs: t + 100).writes[0]) == "2403020907afb9")
        let output = try span.receive(rxSpectrum, monotonicMs: 1500, wallMs: t + 500)
        let event = try only(output, .spectrum)
        let spectrum = try #require(event.spectrum)
        #expect(spectrum.count == 86)
        #expect(spectrum.allSatisfy { $0 != nil })  // every point measured
        #expect(spectrum[0] == -89.0)
        #expect(event.values == spectrum.map { $0! })
        #expect(
            try only(output, .spanResult).span
                == SpanResult(
                    request: .spectrumScan, outcome: .complete, message: "spectrum scan: 86 points from 2400 MHz"))
    }

    @Test func aCallTheNodesDoNotTakeEndsAtOnceSendsNothingAndTheSessionGoesOn() throws {
        let span = try ready()
        let output = try span.testCommand(
            SpanProtocol.broadcast, .sdAndLed, subCode: 6, monotonicMs: 1100, wallMs: t + 100)
        #expect(output.writes.isEmpty)
        let result = try #require(try only(output, .spanResult).span)
        #expect(result.outcome == .notSent)
        #expect(!result.complete)
        #expect(try span.state == .ready)
        let led = try span.testCommand(SpanProtocol.broadcast, .setLed, led: 3, monotonicMs: 1101, wallMs: t + 101)
        #expect(led.writes.count == 1)
    }

    @Test func aValueThatDoesNotFitItsFieldThrows() throws {
        let span = try ready()
        #expect(throws: ShimmerLibraryError.self) { try span.requestData(0x10000, monotonicMs: 1100, wallMs: t + 100) }
        #expect(throws: ShimmerLibraryError.self) {
            try span.setSweep(windowTicks: 0x10000, highestAddress: SpanProtocol.defaultHighestAddress)
        }
        #expect(throws: ShimmerLibraryError.self) {
            try span.writeSettings(
                SpanSettings(channel: 256, group: 0, address: 0, windowTicks: 820), monotonicMs: 1100, wallMs: t + 100)
        }
        #expect(throws: ShimmerLibraryError.self) {
            try span.writeSettings(
                SpanSettings(channel: 20, group: -1, address: 0, windowTicks: 820), monotonicMs: 1100, wallMs: t + 100)
        }
        #expect(throws: ShimmerLibraryError.self) {
            try span.testCommand(1, .setLed, led: 256, monotonicMs: 1100, wallMs: t + 100)
        }
        #expect(try span.state == .ready)
    }

    @Test func theSpansCodesAreTheHeaders() {
        let events: [(EventType, String)] = [
            (.spanSettings, "spanSettings"), (.spectrum, "spectrum"), (.nodeData, "nodeData"),
            (.nodeStatus, "nodeStatus"), (.radioFrame, "radioFrame"), (.powerOnReset, "powerOnReset"),
            (.spanResult, "spanResult"),
        ]
        for (e, name) in events {
            #expect(Int(e.rawValue) == defined("SHIMMER_EVENT_NEUROLYNQ_\(snake(name))"), "\(name)")
        }
        #expect(SpanRequest.allCases.count == 11)
        for r in SpanRequest.allCases {
            #expect(Int(r.rawValue) == defined("SHIMMER_NEUROLYNQ_SPAN_REQUEST_\(snake(String(describing: r)))"), "\(r)")
        }
        #expect(SpanOutcome.allCases.count == 10)
        for o in SpanOutcome.allCases {
            #expect(Int(o.rawValue) == defined("SHIMMER_NEUROLYNQ_SPAN_\(snake(String(describing: o)))"), "\(o)")
        }
    }

    @Test func eachOfTheHeadersSpanFunctionsIsCalledByTheBinding() throws {
        let inHeader = matches("\\b(shimmer_host_core_neurolynq_span_\\w+)\\(", in: cHeader)
        #expect(inHeader.count == 28)
        let source = try String(
            contentsOf: repository.appendingPathComponent("bindings/swift/Sources/ShimmerNeuroLynq/Span.swift"),
            encoding: .utf8)
        #expect(matches("\\b(shimmer_host_core_neurolynq_span_\\w+)\\b", in: source) == inHeader)
    }
}
