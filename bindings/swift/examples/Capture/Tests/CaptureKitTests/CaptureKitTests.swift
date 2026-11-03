// Shimmer Capture's check with no hardware (bindings/CAPTURE.md): every command driven against the
// recorded sensor, failing on any error; and the figures, files and panels as the spec defines them.

import Foundation
import ShimmerLogAndStream
import Testing

@testable import CaptureKit

/// This package: Tests/CaptureKitTests/CaptureKitTests.swift is three folders down.
let package = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
    .deletingLastPathComponent()
let repository = package.appendingPathComponent("../../../..").standardized

@Suite(.serialized) struct RecordedSensorTests {
    @Test func everyCommandWorksAgainstTheRecordedSensor() async throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("capture-\(UUID())")
        let problems = await CaptureCheck.run(.recorded, folder: folder) { print($0) }
        #expect(problems.isEmpty, "\(problems)")
        let files = try FileManager.default.contentsOfDirectory(atPath: folder.path).sorted()
        #expect(files.count == 4)
        #expect(files.contains("sd"), "the SD card's downloads")
        #expect(files.contains { $0.hasPrefix("Shimmer3R_2F31_") && $0.hasSuffix(".csv") })
        #expect(files.contains { $0.hasPrefix("shimmer-factory-test-Shimmer3R__recorded_-") && $0.hasSuffix(".txt") })
        #expect(files.contains { $0.hasPrefix("shimmer-clock-drift-Shimmer3R__recorded_-") && $0.hasSuffix(".csv") })
    }

    @Test func theRecordingReadsBackItsOwnRate() async throws {
        // The recording answers what was recorded: a write completes and reads back 51.2 Hz.
        let session = DeviceSession(target: .recorded)
        try await session.connect()
        session.setSamplingRate(256)
        #expect(await session.wait(seconds: 10) { $0.ready && $0.configurationResult?.hasPrefix("writing") == false })
        #expect(session.figures().rateHz == 51.2)
        await session.disconnect()
    }

    @MainActor @Test func aDeviceIsConnectedOnceAndConnectsAgainInItsRow() async throws {
        // A second Connect on a device connected only chooses it: a second link to it would put two
        // protocols on one device. Once its session has ended, Connect makes a new one in its place.
        let model = CaptureModel(recordingFolder: FileManager.default.temporaryDirectory)
        let first = model.connect(.recorded)
        #expect(model.connect(.recorded) === first)
        #expect(model.sessions.count == 1)
        #expect(await first.wait(seconds: 30) { $0.ready })
        #expect(model.connect(.recorded) === first)
        await first.disconnect()
        let again = model.connect(.recorded)
        #expect(again !== first)
        #expect(model.sessions.map(\.id) == [again.id])
        #expect(model.chosen == Target.recorded.id)
        #expect(model.selected === again)
        #expect(await again.wait(seconds: 30) { $0.ready })
        await again.disconnect()
    }

    @MainActor @Test func aDeviceChosenIsShownConnectedOrNot() async throws {
        // Choosing a device, in the list or by its row, is one choice: a device not connected is
        // chosen with no session, and stays chosen once connected, ended and removed.
        let model = CaptureModel(recordingFolder: FileManager.default.temporaryDirectory)
        model.chosen = Target.recorded.id
        #expect(model.chosenTarget == .recorded)
        #expect(model.selected == nil)
        let session = model.connect(.recorded)
        #expect(model.selected === session)
        #expect(await session.wait(seconds: 30) { $0.ready })
        await session.disconnect()
        model.refresh()
        model.removeEnded()
        #expect(model.sessions.isEmpty)
        #expect(model.chosen == Target.recorded.id)
        #expect(model.selected == nil)
    }

    @Test func aStreamIsSentInWholePacketsSoAStopAfterItIsAcknowledged() async throws {
        // A start answered with an ACK and 20 five-byte packets, then 3 bytes of a 21st, as a
        // recording cut inside a packet ends.
        let stream = (0..<20).map { String(format: "00%02xaabbcc", $0) }.joined() + "00ffaa"
        let sensor = RecordedSensor(traces: ["write\t07\ncall\treceive\t10\t0\tff\ncall\treceive\t20\t0\t\(stream)"])
        let received = Received()
        try await sensor.open(onBytes: { received.add($0) }, onLost: { _ in })
        sensor.write(Data([0x07]))
        // Waited for, not slept on: the sensor sends on its own clock, which a loaded runner delays.
        let streamed = await eventually(5) { received.count >= 1 + 20 * 5 }
        try await Task.sleep(nanoseconds: 100_000_000)  // time for anything more to come
        #expect(streamed && received.count == 1 + 20 * 5, "the ACK and 20 whole packets")
        let before = received.count
        sensor.write(Data([0x20]))
        let answered = await eventually(5) { received.count >= before + 2 }
        #expect(answered && received.last2 == [0xFF, 0xF4], "the STOP's ACK, not the rest of a packet")
        await sensor.close()
    }

    @Test func aLinkThatDropsIsCountedAndEndsTheDevice() async throws {
        let sensor = try RecordedSensor.standard()
        let session = DeviceSession(target: .recorded)
        session.testLink = sensor  // the standard sensor, but one this test can drop
        try await session.connect()
        sensor.drop("out of range")
        #expect(await session.wait(seconds: 5) { $0.ended })
        let f = session.figures()
        #expect(f.linkLost == 1)
        #expect(f.state == .disconnected)
    }

    @Test func theModuleUpdateIsRefusedWhereItCannotRunAndHoldsEveryOtherCommand() async throws {
        let image = Data(repeating: 0x5A, count: 3000)
        // The recorded unit as it was recorded, on v1.01.016: refused before anything is sent.
        let old = DeviceSession(target: .recorded)
        old.testLink = RecordedSensor(traces: [try String(contentsOf: repository.appendingPathComponent("conformance/traces/shimmer3r_session.trace"), encoding: .utf8)])
        try await old.connect()
        await #expect(throws: LinkError.self) { try await old.updateModule(image: image) }
        #expect(old.moduleUpdateBlocked() == "the module update needs LogAndStream v1.01.022 or later on the sensor")
        await old.disconnect()

        // On v1.01.022: while it runs, a second update and a stream are refused; a cancel before
        // VERIFY ends it, and the session goes on, READY.
        let session = DeviceSession(target: .recorded)
        session.testLink = try RecordedSensor.standard()
        try await session.connect()
        #expect(session.moduleUpdateBlocked() == nil)
        async let running = session.updateModule(image: image)
        #expect(await session.wait(seconds: 5) { $0.moduleSent > 0 })
        await #expect(throws: LinkError.self) { try await session.updateModule(image: image) }
        session.startStreaming()
        session.cancelModuleUpdate()
        let r = try await running
        #expect(r.cancelled && !r.complete, "\(r.message)")
        #expect(session.figures().state == .ready && !session.figures().streaming)
        await session.disconnect()
    }
}

/// Bytes a link delivered, from its queue.
final class Received: @unchecked Sendable {
    private let lock = NSLock()
    private var bytes: [UInt8] = []
    func add(_ data: Data) {
        lock.lock()
        bytes += data
        lock.unlock()
    }
    var count: Int { lock.withLock { bytes.count } }
    var last2: [UInt8] { lock.withLock { Array(bytes.suffix(2)) } }
}

@Suite struct FigureTests {
    @Test func missingSamplesAreTheGapsInTheDevicesTimestamps() {
        var stats = ReceptionStats(samplingRateHz: 100)
        for (device, arrival) in [(0.0, 1000.0), (10, 1012), (20, 1020), (50, 1055), (60, 1070)] {
            stats.sample(deviceMs: device, arrivalMs: arrival, now: 0)
        }
        #expect(stats.samples == 5)
        #expect(stats.missing == 2)
        #expect(stats.reception == 100 * 5.0 / 7)
        // Arrival less device time: 1000, 1002, 1000, 1005, 1010; less the least, 1000.
        #expect(stats.delayMs == 10)
        #expect(stats.worstDelayMs == 10)
    }

    @Test func valuesAreWrittenAsJavaScriptWritesThem() {
        #expect(csvNumber(1_420_786) == "1420786")
        #expect(csvNumber(-0.0) == "0")
        #expect(csvNumber(9.62) == "9.62")
        #expect(csvNumber(0.1 + 0.2) == "0.30000000000000004")
        #expect(csvNumber(.nan) == "NaN")
        #expect(csvNumber(-.infinity) == "-Infinity")
        #expect(csvNumber(0.000015) == "0.000015")
        #expect(csvNumber(-1.5e-7) == "-1.5e-7")
        #expect(csvNumber(5e-324) == "5e-324")
        #expect(csvNumber(1e16) == "10000000000000000")
        #expect(csvNumber(1.5e21) == "1.5e+21")
        #expect(csvNumber(123_456.789) == "123456.789")
    }

    @Test func theClockDriftIsTheSlopeOfTheOffsets() {
        // A device clock 20 ppm fast: 20 ms more every 1000 s, read every 100 s.
        var drift = ClockDrift()
        for i in 0..<10 {
            let host = 1_790_000_000_000.0 + Double(i) * 100_000
            let reading = ClockReading(deviceMs: host + 5_000 + Double(i) * 2, sentMs: host - 10, backMs: host + 10)
            #expect(drift.add(reading, wallMinusMonotonicMs: 1_000_000) == nil)
        }
        #expect(abs(drift.slope - 20e-6) < 1e-12)
        #expect(drift.samples.first?.reading.roundTripMs == 20)
        #expect(drift.seconds == 900)
        // This host's clock set by NTP: a new fit, and none until it has 3 samples.
        let step = drift.add(ClockReading(deviceMs: 2e12, sentMs: 2e12, backMs: 2e12), wallMinusMonotonicMs: 1_003_000)
        #expect(step == 3000)
        #expect(drift.fit == 1 && drift.current.count == 1 && drift.slope.isNaN)
        #expect(drift.csv().split(separator: "\n").count == 12)
    }

    @Test func clockDifferencesReadAsSecondsThenDays() {
        #expect(clockDifference(1234) == "+1.234 s")
        #expect(clockDifference(-2_729_774_931) == "-31 d 14:16:14.931")
    }

    @Test func theSensorsAreNamedAsTheSpecNamesThem() throws {
        // bindings/CAPTURE.md's table of sensors: | `key` | Name |
        let spec = try String(contentsOf: repository.appendingPathComponent("bindings/CAPTURE.md"), encoding: .utf8)
        var named: [String: String] = [:]
        for line in spec.split(separator: "\n") {
            let cells = line.split(separator: "|").map { $0.trimmingCharacters(in: .whitespaces) }
            if cells.count == 2, cells[0].hasPrefix("`"), cells[0].hasSuffix("`"), cells[0].count > 2 {
                named[String(cells[0].dropFirst().dropLast())] = cells[1]
            }
        }
        #expect(named == sensorNames)
        #expect(plainLabel("<html>SD Log Recording<br>Only</html>") == "SD Log Recording Only")
    }

    @Test func statesAreNamedAsTheLibraryNamesThem() {
        #expect(stateName(.factoryTesting) == "FACTORY_TESTING")
        #expect(stateName(.streaming) == "STREAMING")
    }

    @Test func aRecordingIsNamedAsShimmerCaptureWebNamesIt() {
        let started = Date(timeIntervalSince1970: 1_793_000_000)
        let utc = TimeZone(identifier: "UTC")!
        #expect(recordingFileName(platform: "Shimmer3R", macAddress: "E747AA7D2F31", started: started, timeZone: utc)
            == "Shimmer3R_2F31_20261026_073320.csv")
        #expect(recordingFileName(platform: "Shimmer3", macAddress: nil, started: started, timeZone: utc)
            == "Shimmer3_0000_20261026_073320.csv")
        #expect(deviceFileName("shimmer-clock-drift", device: "Shimmer3 (recorded)", started: started, extension: "csv")
            .hasPrefix("shimmer-clock-drift-Shimmer3__recorded_-"))
        #expect(csvCell("a, \"b\"") == "\"a, \"\"b\"\"\"")
        #expect(csvCell("Degrees Celsius") == "Degrees Celsius")
    }

    @Test func channelsGoToThePanelsTheSpecNames() {
        let cases: [(String, PlotPanel?)] = [
            ("Accel_LN_X", .lowNoiseAccel), ("Accel_WR_Z", .wideRangeAccel), ("Gyro_Y", .gyro), ("Mag_X", .mag),
            ("Battery", .battery), ("Pressure_BMP390", .pressure), ("Temperature_BMP390", .temperature),
            ("Skin_Temperature", .temperature), ("Int_Exp_A12", .adc), ("Ext_Exp_A7", .adc),
            ("ExG1_CH1_24BIT", .exg), ("ECG_LL-RA_24BIT", .exg), ("ExG1_Status2", .other), ("GSR_Skin_Conductance", .gsr),
            ("PPG_A13", .ppg), ("PPG1_A13", .ppg), ("Batt_Percentage", .other), ("Timestamp", nil),
            ("System_Timestamp_Plot", nil), ("Packet_Reception_Rate_Trial", nil),
        ]
        for (name, panel) in cases {
            #expect(plotPanel(for: name) == panel, "\(name)")
        }
    }

    @Test func theRecordedSensorsTracesAreTheConformanceTraces() throws {
        for name in RecordedSensor.traces {
            let bundled = try Data(contentsOf: package.appendingPathComponent("Sources/CaptureKit/Traces/\(name).trace"))
            let original = try Data(contentsOf: repository.appendingPathComponent("conformance/traces/\(name).trace"))
            #expect(bundled == original, "\(name).trace differs from conformance/traces: copy it again")
        }
    }
}
