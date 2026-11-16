// Shimmer Capture's check with no hardware (bindings/CAPTURE.md): every command driven against the
// recorded sensor, failing on any error; the event markers and audio view and the editor's Write as
// the recorded sensor answers them; and the figures, files and panels as the spec defines them.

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

    @MainActor @Test func theEventMarkersAndAudioViewAsTheRecordedSensorHoldsIt() async throws {
        // A new session: the two probes at READY, both answered yes, on LogAndStream v1.01.026.
        let session = DeviceSession(target: .recorded)
        try await session.connect()
        var f = session.figures()
        #expect(f.hardware == "Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.026, 51.2 Hz, packet size 23")
        #expect(f.eventChannel == true && f.audio == true)
        #expect(audioFlagsText(f) == "Recording audio: no. Audio fault: no.")

        // The configuration taken after them has both bytes' settings, and the view's three edits
        // are the recorded write: checked (nothing to correct), not asked about, and written.
        let c = try #require(session.editConfiguration())
        let keys: [String] = c.settings.map(\.key)
        for key in ["button_mode", "log_triggers", "ttl_input", "audio_mode", "sound_level"] {
            #expect(keys.contains(key), "\(key)")
        }
        try c.set("button_mode", to: 5)
        try c.set("ttl_input", to: 1)
        try c.set("audio_mode", to: 1)
        #expect(changedBytes(c.bytes, from: session.deviceConfiguration()) == 2)
        var asked = false
        let outcome = session.writeEdit(c, confirmSpeech: {
            asked = true
            return true
        })
        #expect(outcome == .written(corrected: 0))
        #expect(!asked)
        #expect(await session.wait(seconds: 25) { $0.configurationWrites > 0 && $0.ready })
        f = session.figures()
        #expect(f.configurationResult == "configuration: 1 configuration chunk(s) written and read back")
        #expect(f.configurationComplete == true)
        let held = session.deviceConfiguration()
        #expect(held.count == 384 && held[232] == 0x25 && held[233] == 0x01)

        // The markers on: the inputs' state, then a press and its release, listed the newest first.
        let events = EventsCard(session: session)
        events.refresh()
        #expect(events.eventChannel == true && events.audio == true && events.ready && !events.markersOn)
        #expect(await events.setMarkers(true) == nil)
        #expect(events.streamResult?.complete == true && events.markersOn)
        #expect(await eventually(10) { session.eventMarkers().records.count >= 3 })
        events.refresh()
        #expect(events.markers.records.map(\.seq) == [2, 1, 0])
        #expect(events.markers.records.map(\.message) == ["Button released", "Button pressed", "Initial state"])
        #expect(events.markers.lost == 0)
        // On the device's clock: the press about 1.5 s after the state, the release 250 ms after it.
        let seconds: [Double] = events.markers.records.map { Double($0.ticks) / 32768 }
        try #require(seconds.count == 3)
        let pressAfter: Double = seconds[1] - seconds[2]
        let releaseAfter: Double = seconds[0] - seconds[1]
        #expect(abs(pressAfter - 1.48) < 0.01)
        #expect(abs(releaseAfter - 0.25) < 0.001)

        // Both statuses, in the library's words; then the markers off.
        #expect(await events.readEventStatus() == nil)
        #expect(events.eventStatus
            == "inputs 0x03, streaming, TTL armed, state 0x00, next seq 3, 0 dropped this session, 0 lost on the link")
        #expect(await events.readAudioStatus() == nil)
        #expect(events.audioStatus == "mode 1, Off, fault: None, 0 s, 0 silence samples, 0 escape drains, "
            + "0 write errors, 0 ADF errors (0 saturation), 0 chunks, 0 skipped")
        #expect(await events.setMarkers(false) == nil)
        #expect(events.streamResult?.message == "event stream off: acknowledged; the firmware has the event channel")
        #expect(events.streamResult?.complete == true && !events.markersOn)
        events.clear()
        #expect(events.markers.records.isEmpty && events.markers.lost == 0)
        f = session.figures()
        #expect(f.errors == 0 && f.ready)
        await session.disconnect()
        // Every command of the view is from READY: on a session that has ended, none is made.
        #expect(await events.setMarkers(true) == "the device is not READY")
        #expect(await events.readEventStatus() == "the device is not READY")
    }

    @Test func rawAudioIsAskedAboutAndNotWrittenWhenTheAnswerIsNo() async throws {
        let session = DeviceSession(target: .recorded)
        try await session.connect()
        // The fingerprint keeps no raw audio: Write does not ask.
        let fingerprint = try #require(session.editConfiguration())
        try fingerprint.set("audio_mode", to: 1)
        #expect(!recordsSpeech(fingerprint))
        #expect(session.checkEdit(fingerprint)?.asksSpeech == false)

        // The fingerprint and raw audio, which the device's own configuration does not keep: Write
        // asks, and with no for an answer nothing is written.
        let raw = try #require(session.editConfiguration())
        try raw.set("audio_mode", to: 2)
        #expect(recordsSpeech(raw))
        var asked = 0
        let declined = session.writeEdit(raw, confirmSpeech: {
            asked += 1
            return false
        })
        #expect(declined == .declined)
        #expect(asked == 1)
        try await Task.sleep(nanoseconds: 300_000_000)  // time for a write to show, had one been made
        var f = session.figures()
        #expect(f.configurationWrites == 0 && f.configurationResult == nil && f.ready)

        // With yes it is written.
        let written = session.writeEdit(raw, confirmSpeech: {
            asked += 1
            return true
        })
        #expect(written != .declined && written != .notConnected)
        #expect(asked == 2)
        #expect(await session.wait(seconds: 25) { $0.configurationWrites > 0 && $0.ready })
        f = session.figures()
        #expect(f.configurationComplete == true)
        await session.disconnect()
        // No device to write to.
        #expect(DeviceSession(target: .recorded).writeEdit(raw, confirmSpeech: { true }) == .notConnected)
    }

    @Test func theModuleUpdateIsRefusedWhereItCannotRunAndHoldsEveryOtherCommand() async throws {
        let image = Data(repeating: 0x5A, count: 3000)
        // The recorded unit as it was recorded, on v1.01.016: refused before anything is sent. The
        // event markers and audio view's trace after it answers the probe every connection makes,
        // which the unit's own recording does not hold.
        let old = DeviceSession(target: .recorded)
        let texts: [String] = try ["shimmer3r_session", "events_and_audio_view"].map { name -> String in
            try String(contentsOf: repository.appendingPathComponent("conformance/traces/\(name).trace"), encoding: .utf8)
        }
        old.testLink = RecordedSensor(traces: texts)
        try await old.connect()
        #expect(old.figures().audio == false, "v1.01.016 does not record audio")
        await #expect(throws: LinkError.self) { try await old.updateModule(image: image) }
        #expect(old.moduleUpdateBlocked() == "the module update needs LogAndStream v1.01.022 or later on the sensor")
        await old.disconnect()

        // The recorded sensor, on v1.01.026: while it runs, a second update and a stream are
        // refused; a cancel before VERIFY ends it, and the session goes on, READY.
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

    @Test func aGapInTheSequenceNumbersIsRecordsTheLinkLost() {
        func record(_ seq: Int) -> EventRecord {
            EventRecord(
                kind: 1, flags: 0, seq: seq, ticks: 32768 * seq, channel: 0, state: seq % 2, dropped: 0,
                message: "record \(seq)")
        }
        var list = EventMarkerList()
        list.optedIn()
        for seq in [0, 1, 4, 5, 9] { list.add(record(seq)) }
        #expect(list.records.map(\.seq) == [9, 5, 4, 1, 0], "the newest first")
        #expect(list.lost == 5, "2 and 3, then 6, 7 and 8")
        // The device numbers from 0 at each opt-in: a first record lost counts too.
        list.optedIn()
        list.add(record(2))
        #expect(list.lost == 7)
        // Clear empties the list and its count; the numbering goes on.
        list.clear()
        #expect(list.records.isEmpty && list.lost == 0)
        list.add(record(3))
        #expect(list.lost == 0)
        // At most the last 200.
        for seq in 4..<300 { list.add(record(seq)) }
        #expect(list.records.count == 200 && list.lost == 0)
        #expect(list.records.first?.seq == 299 && list.records.last?.seq == 100)

        // A sequence number is 16 bits: after 65535 comes 0, which loses none.
        var wrapped = EventMarkerList()
        for seq in [65534, 65535, 0, 1] { wrapped.add(record(seq)) }
        #expect(wrapped.lost == 0)
        #expect(wrapped.records.map(\.seq) == [1, 0, 65535, 65534])
        // A gap across it: 65535, 0 and 1 lost between 65534 and 2.
        var gap = EventMarkerList()
        gap.add(record(65534))
        gap.add(record(2))
        #expect(gap.lost == 3)
        gap.add(record(3))
        #expect(gap.lost == 3)

        #expect(eventSeconds(32768 * 3 + 16384) == "3.500")
        #expect(probeText(nil) == "not asked yet" && probeText(true) == "yes" && probeText(false) == "no")
        #expect(audioFlagsText(DeviceFigures()) == nil, "not where the firmware does not record audio")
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
            ("PPG_A13", .ppg), ("PPG1_A13", .ppg), ("Batt_Percentage", .other), ("Sound_Level", .soundLevel), ("Timestamp", nil),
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
