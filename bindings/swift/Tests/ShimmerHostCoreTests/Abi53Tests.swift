// C ABI 53 through the Swift binding: a Verisense session's operations for production and service, as
// a host uses them: their codes and names, a production configuration built and written, a hardware
// test's result, an algorithm hub's firmware sent, and what each refuses. Every call is replayed by
// TraceReplayTests.

import Foundation
import ShimmerHostCore
import ShimmerVerisense
import Testing

/// The algorithm hub trace's calls of one name, each its line's fields.
private func hubCalls(_ name: String) throws -> [[String]] {
    let text = try String(
        contentsOf: traces.appendingPathComponent(tracePath("verisense_session_hub_firmware")), encoding: .utf8)
    return text.split(whereSeparator: \.isNewline).map { $0.split(separator: "\t").map(String.init) }
        .filter { $0.count > 3 && $0[0] == "call" && $0[1] == name }
}

/// A session through its bootstrap, READY, with that trace's unit, a Pulse+ on firmware v2.02.001.
private func readySession() throws -> VerisenseSession {
    let s = VerisenseSession()
    _ = try s.connect(monotonicMs: 1000)
    for call in try hubCalls("receive").prefix(2) {
        _ = try s.receive(bytes(hex: call[3]), monotonicMs: UInt64(call[2])!)
    }
    #expect(try s.state == .ready)
    return s
}

@Suite struct Abi53Tests {
    @Test func theServiceCodesAndNamesAreTheLibrarys() throws {
        #expect(libraryAbiVersion() == 53)
        let text = try String(
            contentsOf: repository.appendingPathComponent("include/shimmer_host_core.h"), encoding: .utf8)
        func defined(_ name: String) -> Int32? {
            for line in text.split(whereSeparator: \.isNewline) where line.hasPrefix("#define \(name) ") {
                let value = line.split(separator: " ")[2]
                return value.hasPrefix("0x") ? Int32(value.dropFirst(2), radix: 16) : Int32(value)
            }
            return nil
        }
        #expect(EventType.verisenseThroughput.rawValue == defined("SHIMMER_EVENT_VERISENSE_THROUGHPUT"))
        #expect(
            EventType.verisenseHubFirmwareProgress.rawValue == defined("SHIMMER_EVENT_VERISENSE_HUB_FIRMWARE_PROGRESS"))
        #expect(
            EventType.verisenseHubFirmwareVersion.rawValue == defined("SHIMMER_EVENT_VERISENSE_HUB_FIRMWARE_VERSION"))
        #expect(VerisenseLink.ble.rawValue == defined("SHIMMER_VERISENSE_LINK_BLE"))
        #expect(VerisenseLink.usb.rawValue == defined("SHIMMER_VERISENSE_LINK_USB"))
        #expect(VerisenseHardwareTest.allCases.map(\.name) == [
            "short_term_flash_1", "short_term_flash_2", "long_term_flash", "eeprom", "accel1", "battery_voltage",
            "usb_power", "gyro_accel2", "ppg", "bioz", "all",
        ])
        for test in VerisenseHardwareTest.allCases {
            #expect(test.rawValue == defined("SHIMMER_VERISENSE_HARDWARE_TEST_\(test.name.uppercased())"))
        }
        for operation in VerisenseOperation.allCases {
            #expect(operation.rawValue == defined("SHIMMER_VERISENSE_OPERATION_\(operation.name.uppercased())"))
        }
        for command in VerisenseDebugCommand.allCases {
            #expect(command.rawValue == defined("SHIMMER_VERISENSE_DEBUG_\(command.name.uppercased())"))
        }
        #expect(VerisenseSession.throughputMaxDurationMs == 60_000)
        // The firmware answers a test it has no code for as passed, so the binding has none of them.
        for id: Int32 in [0x00, 0x0A, 0x0C, 0x0D] {
            #expect(VerisenseHardwareTest(rawValue: id) == nil)
        }
    }

    @Test func aProductionConfigurationIsBuiltAndWritten() throws {
        let m = VerisenseMessages()
        let config = try m.buildProductionConfig(
            verisenseId: "E12345672F31", hardwareMajor: 68, hardwareMinor: 10, hardwareInternal: 1,
            firmwareMajor: 2, firmwareMinor: 2, firmwareInternal: 1, passkeyId: "01", passkey: "123456",
            advertisingNamePrefix: "Trial", dfuEnabled: false)
        try #require(config.count == 56)
        #expect(Data(config[15..<28]) == Data("01123456Trial".utf8))
        #expect(config[55] == 0)
        let fields = try m.parsePayload(.productionConfig, config).fields
        #expect(fields.text("verisense_id") == "E12345672F31")
        #expect(fields.number("hardware_major") == 68)
        #expect(fields.number("hardware_minor") == 10)
        // The text fields not set, nil as well as empty, and DFU on.
        let plain = try m.buildProductionConfig(
            verisenseId: "E12345672F31", hardwareMajor: 68, hardwareMinor: 10, hardwareInternal: 1,
            firmwareMajor: 2, firmwareMinor: 2, firmwareInternal: 1)
        try #require(plain.count == 56)
        #expect(Data(plain[15..<55]) == Data(repeating: 0xFF, count: 40))
        #expect(plain[55] == 1)
        let empty = try m.buildProductionConfig(
            verisenseId: "E12345672F31", hardwareMajor: 68, hardwareMinor: 10, hardwareInternal: 1,
            firmwareMajor: 2, firmwareMinor: 2, firmwareInternal: 1, passkeyId: "", passkey: "",
            advertisingNamePrefix: "")
        #expect(empty == plain)

        let s = try readySession()
        let sent = try s.writeProductionConfig(config, monotonicMs: 1040)
        #expect(sent.writes.map(\.bytes) == [bytes(hex: "233800") + config])
        let acked = try s.receive(bytes(hex: "430000"), monotonicMs: 1060)
        let written = try #require(acked.events.first?.verisenseOperationResult)
        #expect(written.operation == .writeProductionConfig && written.complete)
        #expect(written.command == nil && written.test == nil)
        // One read back, its passkey six zero bytes, is not sent: nobody could pair with the unit.
        var readBack = config
        readBack.replaceSubrange(17..<23, with: Data(count: 6))
        let out = try s.writeProductionConfig(readBack, monotonicMs: 1080)
        #expect(out.writes.isEmpty)
        let refused = try #require(out.events.first?.verisenseOperationResult)
        #expect(refused.operation == .writeProductionConfig && !refused.complete)
        #expect(try s.state == .ready)
    }

    @Test func aProductionConfigurationRefusesWhatItCannotTake() throws {
        let m = VerisenseMessages()
        func build(
            _ id: String, _ v: [Int], passkeyId: String? = nil, passkey: String? = nil, prefix: String? = nil
        ) throws -> Data {
            try m.buildProductionConfig(
                verisenseId: id, hardwareMajor: v[0], hardwareMinor: v[1], hardwareInternal: v[2],
                firmwareMajor: v[3], firmwareMinor: v[4], firmwareInternal: v[5], passkeyId: passkeyId,
                passkey: passkey, advertisingNamePrefix: prefix)
        }
        let id = "E12345672F31"
        let good = [68, 10, 1, 2, 2, 1]
        #expect(throws: ShimmerLibraryError.refused("the passkey is not six digits")) {
            _ = try build(id, good, passkeyId: "01", passkey: "12345")
        }
        #expect(throws: ShimmerLibraryError.self) { _ = try build("E12345672F3", good) }
        #expect(throws: ShimmerLibraryError.self) { _ = try build(id, good, passkeyId: "001") }
        #expect(throws: ShimmerLibraryError.self) { _ = try build(id, good, prefix: String(repeating: "T", count: 33)) }
        #expect(throws: ShimmerLibraryError.invalidArgument("a production configuration's text cannot hold a NUL")) {
            _ = try build(id, good, prefix: "Trial\0")
        }
        for bad in [
            [256, 10, 1, 2, 2, 1], [68, 256, 1, 2, 2, 1], [68, 10, 65536, 2, 2, 1], [68, 10, 1, 256, 2, 1],
            [68, 10, 1, 2, 256, 1], [68, 10, 1, 2, 2, 65536], [68, -1, 1, 2, 2, 1],
        ] {
            let why = "a production configuration's hardware or firmware version is out of its range: \(bad)"
            #expect(throws: ShimmerLibraryError.invalidArgument(why)) { _ = try build(id, bad) }
        }
    }

    @Test func aHardwareTestsResultSaysWhichTest() throws {
        let s = try readySession()
        let sent = try s.runHardwareTest(
            .usbPower, hardwareMajor: 68, hardwareMinor: 10, hardwareInternal: 1, monotonicMs: 1040)
        #expect(sent.writes.map(\.bytes) == [bytes(hex: "28050007440a0100")])
        let nacked = try s.receive(bytes(hex: "780000"), monotonicMs: 2540)
        let failed = try #require(nacked.events.first?.verisenseOperationResult)
        #expect(failed.operation == .hardwareTest && !failed.complete)
        #expect(failed.test == .usbPower && failed.command == nil)
        // A debug command's result has no test.
        _ = try s.debugCommand(.clearPendingEvents, monotonicMs: 2560)
        let acked = try s.receive(bytes(hex: "490000"), monotonicMs: 2580)
        let cleared = try #require(acked.events.first?.verisenseOperationResult)
        #expect(cleared.command == .clearPendingEvents && cleared.test == nil && cleared.complete)
        #expect(try s.state == .ready)
    }

    @Test func anAlgorithmHubsFirmwareIsSentPageByPage() throws {
        let upload = try #require(try hubCalls("uploadhubfirmware").first)
        let image = bytes(hex: upload[4])
        let s = try readySession()
        let begin = try s.uploadHubFirmware(image, link: .usb, monotonicMs: 1040)
        #expect(begin.writes.map(\.withResponse) == [true])
        var writes: [VerisenseWrite] = []
        var events: [Event] = []
        for (t, reply) in [(3440, "490000"), (4140, "890000"), (4840, "890000"), (4860, "49070035302e342e3400")] {
            let out = try s.receive(bytes(hex: reply), monotonicMs: UInt64(t))
            writes += out.writes
            events += out.events
        }
        // Two pages, then the end, every write with response.
        #expect(writes.count == 2 * 129 + 1)
        #expect(writes.allSatisfy { $0.withResponse })
        #expect(events.map(\.type) == [
            .verisenseHubFirmwareProgress, .verisenseHubFirmwareProgress, .verisenseHubFirmwareVersion,
            .verisenseOperationResult,
        ])
        let progress = events.compactMap(\.verisenseHubFirmwareProgress)
        #expect(progress.map(\.page) == [1, 2])
        #expect(progress.map(\.pages) == [2, 2])
        #expect(events.compactMap(\.verisenseHubFirmwareVersion) == ["50.4.4"])
        let result = try #require(events.last?.verisenseOperationResult)
        #expect(result.operation == .uploadHubFirmware && result.complete)
    }

    @Test func whatAServiceCallRefusesLeavesTheSessionAsItWas() throws {
        let s = VerisenseSession()
        #expect(throws: ShimmerLibraryError.invalidArgument("a hardware test's hardware 256.10.1 is out of its range")) {
            _ = try s.runHardwareTest(.eeprom, hardwareMajor: 256, hardwareMinor: 10, hardwareInternal: 1)
        }
        for (major, minor, version) in [(68, 256, 1), (68, 10, 65536), (-1, 10, 1)] {
            #expect(throws: ShimmerLibraryError.self) {
                _ = try s.runHardwareTest(
                    .eeprom, hardwareMajor: major, hardwareMinor: minor, hardwareInternal: version)
            }
        }
        for duration in [65536, -1] {
            #expect(throws: ShimmerLibraryError.invalidArgument("a throughput test's \(duration) ms is out of its range")) {
                _ = try s.runThroughputTest(durationMs: duration)
            }
        }
        // No report under way: nothing done.
        #expect(try s.stopFactoryTestReport(monotonicMs: 0).isEmpty)
        #expect(try s.state == .disconnected)
        #expect(s.nextDeadline == nil)
        // A duration the test does not take is not sent, the result saying why.
        let ready = try readySession()
        for duration in [0, VerisenseSession.throughputMaxDurationMs + 1] {
            let out = try ready.runThroughputTest(durationMs: duration, monotonicMs: 1040)
            #expect(out.writes.isEmpty)
            let refused = try #require(out.events.first?.verisenseOperationResult)
            #expect(refused.operation == .throughputTest && !refused.complete)
        }
        #expect(try ready.state == .ready)
    }
}
