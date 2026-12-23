// Shimmer Capture's check with no hardware (bindings/CAPTURE.md): every command driven against the
// recorded sensor, failing on any error; the event markers and audio view, the files opened in it,
// the SD card's companion files and the editor's Write as the recorded sensor answers them; and the
// figures, files, panels and event markers as the spec defines them.

import Foundation
import ShimmerHostCore
import ShimmerLogAndStream
import Testing

@testable import CaptureKit

/// CaptureKit's link over the package's recorded sensor, which has the same name.
typealias RecordedSensor = CaptureKit.RecordedSensor

/// This package: Tests/CaptureKitTests/CaptureKitTests.swift is three folders down.
let package = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
    .deletingLastPathComponent()
let repository = package.appendingPathComponent("../../../..").standardized

/// A conformance trace's file by its name, from whichever family's folder of conformance/traces holds it.
func conformanceTrace(_ name: String) -> URL {
    let traces = repository.appendingPathComponent("conformance/traces")
    let families = (try? FileManager.default.contentsOfDirectory(atPath: traces.path)) ?? []
    return families.map { traces.appendingPathComponent("\($0)/\(name).trace") }
        .first { FileManager.default.fileExists(atPath: $0.path) } ?? traces.appendingPathComponent("\(name).trace")
}

/// The bytes of the `n`th file (from 0) a file records trace reads, decoded from its hex as the
/// binding's replay decodes them: real files the firmware writes beside a data file.
func fileRecordsBytes(_ trace: String, _ n: Int) throws -> Data {
    let text = try String(contentsOf: conformanceTrace(trace), encoding: .utf8)
    let calls = text.split(separator: "\n").map { $0.split(separator: "\t", omittingEmptySubsequences: false) }
        .filter { $0.first == "call" }
    // A WAV's call gives the file's length before its bytes.
    let hex = String(calls[n].last ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
    var data = Data(capacity: hex.count / 2)
    var index = hex.startIndex
    while let next = hex.index(index, offsetBy: 2, limitedBy: hex.endIndex), index < hex.endIndex {
        data.append(UInt8(hex[index..<next], radix: 16)!)
        index = next
    }
    return data
}

/// The paths of the SD commands of one opcode the host wrote to the recorded sensor, in order: each
/// write ends with its path, after a byte that gives the path's length.
func sdPaths(_ writes: [Data], opcode: UInt8) -> [String] {
    writes.filter { $0.first == opcode }.map { w -> String in
        let bytes = [UInt8](w)
        let k = (1..<bytes.count).first { Int(bytes[$0]) == bytes.count - $0 - 1 } ?? bytes.count
        return String(decoding: bytes[min(k + 1, bytes.count)...], as: UTF8.self)
    }
}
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

    @Test func theRecordingKeepsItsOwnRate() async throws {
        // The configuration reads back as written, but the rate comes from the inquiry, which the
        // recorded sensor answers as recorded: 51.2 Hz (bindings/HOST.md).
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
        let answered = await eventually(5) { received.count >= before + 1 }
        try await Task.sleep(nanoseconds: 100_000_000)  // time for anything more to come
        // With no checksum asked for on this link, the STOP's ACK is a bare ACK.
        #expect(answered && received.count == before + 1 && received.last2.last == 0xFF, "the STOP's ACK, not the rest of a packet")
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
        for key in ["button_mode", "ttl_input", "audio_mode", "sound_level"] {
            #expect(keys.contains(key), "\(key)")
        }
        // Its button mode is "As before": the log triggers are held, with why, until the mode leaves it.
        #expect(!keys.contains("log_triggers"))
        #expect(heldSettings(c).contains { $0.key == "log_triggers" && $0.why.contains("As before") })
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

    @MainActor @Test func eachKindOfFileIsOpenedAndAnEventFilesRecordsReplaceTheListUntilALiveOne() async throws {
        let session = DeviceSession(target: .recorded)
        try await session.connect()
        let events = EventsCard(session: session)

        // A WAV, by its extension in any case: its header's fields, numbers as the recording writes them.
        let wav = try fileRecordsBytes("file_records_audio_wav_headers", 0)
        #expect(events.open(name: "000.wav", data: wav) == nil)
        var lines = try #require(events.opened?.lines)
        #expect(events.opened?.refused == false)
        #expect(lines.first == "000.wav")
        for line in ["format_version: 1", "mode: 3", "mac: CF9B9E3615BC", "gain: -8", "samples: 57600000"] {
            #expect(lines.contains(line), "\(line)")
        }
        // A fingerprint file: its header, then the count of its CHUNK and LANDMARK records.
        let fingerprint = try fileRecordsBytes("file_records_audio_fingerprint_files", 0)
        #expect(events.open(name: "000.Afp", data: fingerprint) == nil)
        lines = try #require(events.opened?.lines)
        #expect(lines.first == "000.Afp" && lines.contains("sample_rate_hz: 16000") && lines.contains("chunks: 2"))
        #expect(Array(lines.suffix(2)) == ["CHUNK records: 2", "LANDMARK records: 3"])
        #expect(events.markers.all.isEmpty, "neither a WAV nor a fingerprint file is listed")

        // An event file (no extension): its header, and its 17 records in place of the list.
        let eventFile = try fileRecordsBytes("file_records_event_files", 0)
        #expect(events.open(name: "000", data: eventFile) == nil)
        lines = try #require(events.opened?.lines)
        #expect(lines.first == "000" && lines.contains("file_open_ticks: 58764666478592") && lines.contains("complete: 1"))
        #expect(events.markers.file == "000" && events.markers.source == "file")
        #expect(events.markers.all.count == 17 && events.markers.records.count == 17)
        #expect(events.markers.all.first?.message == "Button pressed" && events.markers.records.first?.message == "End of file")

        // A file the library does not read: its refusal, and the list as it was.
        let refusal = events.open(name: "001", data: Data([0, 1, 2, 3, 4, 5, 6, 7]))
        #expect(refusal == #"001: not an event file: it starts "\0\u{1}\u{2}\u{3}", not "SEVT""#)
        #expect(events.opened?.refused == true)
        #expect(events.opened?.lines == ["001", #"not an event file: it starts "\0\u{1}\u{2}\u{3}", not "SEVT""#])
        #expect(events.markers.file == "000" && events.markers.all.count == 17)

        // A record arriving live clears it, and the list starts afresh.
        #expect(await events.setMarkers(true) == nil)
        #expect(await eventually(10) { session.eventMarkers().records.count >= 3 && session.eventMarkers().file == nil })
        events.refresh()
        #expect(events.markers.file == nil && events.markers.source == "live")
        #expect(events.markers.all.map(\.message) == ["Initial state", "Button pressed", "Button released"])
        #expect(await events.setMarkers(false) == nil)
        await session.disconnect()
    }

    /// bindings/CAPTURE.md: a file is made only inside the folder chosen. A path from a device that
    /// is not what it says, which would leave it, is refused and nothing is made: by the library's
    /// word on the path, and by the app's own check of where the file would lie.
    @MainActor @Test func aCardPathThatWouldLeaveTheChosenFolderMakesNothing() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("capture-\(UUID())")
        let chosen = root.appendingPathComponent("chosen")
        try FileManager.default.createDirectory(at: chosen, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let session = DeviceSession(target: .recorded)
        session.testLink = try RecordedSensor.standard()
        try await session.connect()
        for consensys in [false, true] {
            for hostile in ["../escaped", "data/../../escaped", "data//000"] {
                let card = SdCard(session: session)
                card.run = SdRun(mac: nil, folder: chosen, stamp: "stamp", consensys: consensys,
                                 files: [SdFile(path: hostile, size: 4)])
                let problem = await card.resume()
                #expect(problem?.contains("outside") == true, "\(hostile): \(problem ?? "nil")")
            }
        }
        await session.disconnect()
        #expect(try FileManager.default.contentsOfDirectory(atPath: root.path) == ["chosen"])
        #expect(try FileManager.default.contentsOfDirectory(atPath: chosen.path).isEmpty)

        // The app's own check, whatever the library says.
        for hostile in ["../escaped", "a/../../escaped", "", ".."] {
            #expect(sdFileInside(chosen, hostile) == nil, "\(hostile)")
        }
        #expect(sdFileInside(chosen, "data/000")?.lastPathComponent == "000")
        #expect(sdFileInside(chosen, "data/../000")?.deletingLastPathComponent().lastPathComponent == "chosen")
    }

    @MainActor @Test func theSdCardsCompanionFilesStayOnTheCardWithTheLayoutOn() async throws {
        // The recorded sensor said yes to both probes: its sessions' event files and audio go with them.
        let session = DeviceSession(target: .recorded)
        let sensor = try RecordedSensor.standard()
        session.testLink = sensor
        try await session.connect()
        #expect(session.figures().eventChannel == true && session.figures().audio == true)
        let card = SdCard(session: session)
        #expect(await card.open() == nil)
        let sessionFolder = "data/DefaultTrial_1790927000/Shimmer_2F31-000"
        for path in ["data", "data/DefaultTrial_1790927000", sessionFolder] {
            #expect(await card.openFolder(path) == nil, "\(path)")
        }
        card.selected = [sessionFolder + "/000", sessionFolder + "/001"]
        let into = FileManager.default.temporaryDirectory.appendingPathComponent("capture-\(UUID())")
        #expect(await card.download(into: into) == nil)

        // Before the two files, the session's folder listed under events/ (its two event files) and
        // under audio/ (not found: none); the two event files left on the card.
        let listed = sdPaths(sensor.writes, opcode: 0xCC)
        #expect(Array(listed.suffix(2))
            == ["events/DefaultTrial_1790927000/Shimmer_2F31-000", "audio/DefaultTrial_1790927000/Shimmer_2F31-000"])
        #expect(card.folders["events/DefaultTrial_1790927000/Shimmer_2F31-000"]?.map(\.size) == [336, 336])
        #expect(card.folders["audio/DefaultTrial_1790927000/Shimmer_2F31-000"] == nil)
        let run = try #require(card.run)
        #expect(run.consensys && run.files.map(\.path) == [sessionFolder + "/000", sessionFolder + "/001"])
        #expect(run.verified.count == 2 && run.companionsLeft == 2 && run.unlisted.isEmpty)
        #expect(sdPaths(sensor.writes, opcode: 0xC4) == run.files.map(\.path))

        // The deletes as before: the two files, the session's folder and the trial's, under data/ only.
        #expect(await card.deleteVerified() == nil)
        #expect(sdPaths(sensor.writes, opcode: 0xCA)
            == run.files.map(\.path) + [sessionFolder, "data/DefaultTrial_1790927000"])
        #expect(card.at == "data" && card.entries.count == 18)
        #expect(session.figures().errors == 0)
        await session.disconnect()
    }

    @MainActor @Test func theSdCardDownloadsEachDataFileWithItsCompanionsWithTheLayoutOff() async throws {
        let session = DeviceSession(target: .recorded)
        let sensor = try RecordedSensor.standard()
        session.testLink = sensor
        try await session.connect()
        let card = SdCard(session: session)
        card.consensys = false
        #expect(await card.open() == nil)
        let trial = "data/Trial_00/Shimmer_2F31-000"
        for path in ["data", "data/Trial_00", trial] {
            #expect(await card.openFolder(path) == nil, "\(path)")
        }
        #expect(card.entries.map(\.name) == ["000", "001"])
        card.selected = [trial + "/000", trial + "/001"]
        let into = FileManager.default.temporaryDirectory.appendingPathComponent("capture-\(UUID())")
        #expect(await card.download(into: into) == nil)

        // The session's folders under events/ and audio/ listed first, the audio in the card's order,
        // which is not the download's; then each data file followed by its event file, its WAV and its
        // fingerprint file, each at its path on the card and verified by its kind's parser.
        #expect(Array(sdPaths(sensor.writes, opcode: 0xCC).suffix(2))
            == ["events/Trial_00/Shimmer_2F31-000", "audio/Trial_00/Shimmer_2F31-000"])
        #expect(card.folders["audio/Trial_00/Shimmer_2F31-000"]?.map(\.name) == ["000.AFP", "000.WAV", "001.AFP", "001.WAV"])
        let run = try #require(card.run)
        #expect(!run.consensys && run.companionsLeft == 0)
        #expect(run.files.map(\.path) == CaptureCheck.companionDownload)
        #expect(run.files.map(\.companion) == [false, true, true, true, false, true, true, true])
        #expect(sdPaths(sensor.writes, opcode: 0xC4) == CaptureCheck.companionDownload)
        #expect(run.verified == CaptureCheck.companionDownload)
        #expect(CaptureCheck.companionDownload.map { CaptureCheck.described(into, $0) } == CaptureCheck.companionFiguresExpected)

        // The eight deleted in that order, then the session's folders under data/, events/ and audio/,
        // and the trial's under data/: no trial's folder under events/ or audio/ was listed.
        #expect(await card.deleteVerified() == nil)
        #expect(sdPaths(sensor.writes, opcode: 0xCA) == CaptureCheck.companionDownload + [
            trial, "events/Trial_00/Shimmer_2F31-000", "audio/Trial_00/Shimmer_2F31-000", "data/Trial_00",
        ])
        #expect(card.at == "data" && card.entries.count == 18 && !card.entries.map(\.name).contains("Trial_00"))
        #expect(session.figures().errors == 0)
        await session.disconnect()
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
            try String(contentsOf: conformanceTrace(name), encoding: .utf8)
        }
        old.testLink = RecordedSensor(traces: texts)
        try await old.connect()
        #expect(old.figures().audio == false, "v1.01.016 does not record audio")
        await #expect(throws: LinkError.self) { try await old.updateModule(image: image) }
        // A firmware update would mend it, so the library's words end saying so.
        #expect(old.moduleUpdateBlocked()
            == "the module update needs LogAndStream v1.01.022 or later on the sensor: update the firmware first")
        await old.disconnect()
        // The app's own reasons stand as they are.
        #expect(DeviceSession(target: .recorded).moduleUpdateBlocked() == "not connected")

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

    @Test func theModuleIsShownByTheLibrarysLabelAndLoggedWithItsOwnTextAfterIt() async throws {
        // The recorded sensor's module is an IF820: the figures show the library's label for its
        // text, and the log's line has the text in brackets after the label.
        let session = DeviceSession(target: .recorded)
        let logged = LogCounter()
        session.onLog = { logged.add($0) }
        try await session.connect()
        #expect(session.figures().bluetoothModuleLabel == nil, "before the module is read")
        session.readBluetoothModule()
        #expect(await session.wait(seconds: 5) { $0.bluetoothModuleLabel != nil && $0.ready })
        let f = session.figures()
        let text = "CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1"
        #expect(f.bluetoothModuleLabel == "IF820 v1.4.16.16")
        #expect(f.bluetoothModule == text)
        #expect(logged.last("Bluetooth module: ") == "Bluetooth module: IF820 v1.4.16.16 (\(text))")
        await session.disconnect()
    }

    @MainActor @Test func theNamesCardSaysWhichPlatformWroteTheRecordOnceItIsRead() async throws {
        let session = DeviceSession(target: .recorded)
        try await session.connect()
        let card = NamesCard(session: session)
        #expect(card.writtenBy == nil && session.namesPlatform() == nil, "before a record is read")
        #expect(await card.read() == nil)
        #expect(session.namesPlatform() == NamePlatform.shimmer3R)
        #expect(card.writtenBy == "Written by: Shimmer3R")
        await session.disconnect()
    }

    @Test func theExgCardOnTheRecordedSensorTakenAsAnSr47Board() async throws {
        // The recording's board (GSR+) has no ExG, so the edit is taken as an SR47-8-1's, as the
        // TypeScript app's check takes it; nothing is written.
        let session = DeviceSession(target: .recorded)
        try await session.connect()
        let own = try #require(session.editConfiguration())
        #expect(!showsExgCard(own))
        let ecg = heldSensors(own).first { $0.key == "ecg" }
        #expect(ecg?.why.contains("GSR+ (SR48)") == true && ecg?.why.contains("ECG/EMG/Resp (SR47)") == true, "\(String(describing: ecg))")
        #expect(!heldSensors(own).contains { $0.key == "gsr" })
        #expect(heldSettings(own).contains { $0.key == "tcxo" })

        var id = try #require(session.deviceIdentity())
        id.expansionBoardId = 47
        id.expansionBoardRevision = 8
        id.expansionBoardSpecial = 1
        let f = session.figures()
        let c = try Configuration(session.deviceConfiguration(), device: id)
        if f.eventChannel == true { try c.setEventChannel(true) }
        if f.audio == true { try c.setAudio(true) }
        #expect(showsExgCard(c))

        // Off and each mode the card offers, three unipolar inputs included; custom only while held.
        let choices = exgChoices(c)
        #expect(choices.map(\.label) == ["Off", "ECG", "EMG", "Test signal", "Respiration", "Three unipolar inputs"])
        #expect(choices.map(\.sensor) == ["", "ecg", "emg", "exg_test", "exg_respiration", "exg_three_unipolar"])
        #expect(choices.map(\.index) == [-1, 0, 1, 2, 3, 4])
        #expect(c.exgMode == -1 && exgHolds(c).hasPrefix("The chips hold: Off."))

        // The gain and resolution up front, the rest under Advanced, none of them in the list.
        let settings = exgSettings(c)
        #expect(settings.front.map(\.key) == ["exg_gain", "exg_resolution"])
        let advanced = settings.advanced.map(\.key)
        for key in ["exg_rate", "exg_reference_electrode", "exg_respiration_detect_freq"] {
            #expect(advanced.contains(key), "\(key) under Advanced: \(advanced)")
        }
        #expect(!listedSettings(c).contains { $0.key.hasPrefix("exg_") })
        #expect(!listedSensors(c).contains(where: isExgSensor))
        #expect(!heldSensors(c).contains { isExgSensor($0.key) })

        /// The gain as the card's picker shows it: its option's label.
        func gain(_ c: Configuration) throws -> String? {
            let value = try c.get("exg_gain")
            return exgSettings(c).front.first { $0.key == "exg_gain" }?.options.first { $0.value == value }?.label
        }

        // One mode at a time, by the library's rules.
        try c.setExgMode(0)
        #expect(c.exgMode == 0)
        #expect(try c.sensorEnabled("ecg"))
        try c.setExgMode(1)
        #expect(c.exgMode == 1)
        #expect(try c.sensorEnabled("emg"))
        #expect(try c.sensorEnabled("ecg") == false)
        #expect(exgHolds(c).hasPrefix("The chips hold: EMG."))

        // Three unipolar inputs, picked: held, custom still not offered, the reference at Fixed
        // Potential of the mode's two, and lead-off under Advanced.
        try c.setExgMode(4)
        #expect(c.exgMode == 4)
        #expect(exgHolds(c).hasPrefix("The chips hold: Three unipolar inputs."))
        #expect(!exgChoices(c).contains { $0.sensor == "exg_custom" })
        let unipolar = exgSettings(c).advanced
        let reference = try #require(unipolar.first { $0.key == "exg_reference_electrode" })
        #expect(reference.options.map(\.label) == ["Fixed Potential", "Inverse of Ch1+Ch2"])
        #expect(try c.get("exg_reference_electrode") == 0)
        #expect(unipolar.contains { $0.key == "exg_lead_off_detection" })

        // The test signal at the Java driver's gain 1: 0x15 in CH1SET and CH2SET, bytes 3 and 4 of each bank.
        try c.setExgMode(2)
        let test = [exgBankHex(c.bytes, chip: 0), exgBankHex(c.bytes, chip: 1)]
        for bank in test {
            let b = bank.split(separator: " ")
            #expect(b.count == 10 && b[3] == "15" && b[4] == "15", "\(bank)")
        }
        #expect(try gain(c) == "1")

        // A bank edited by hand, in the edit itself: CH1SET and CH2SET at 0x05 is gain 6, and the
        // card follows.
        var typed = test[0].split(separator: " ").map(String.init)
        typed[3] = "05"
        typed[4] = "05"
        try setExgBank(c, chip: 0, hex: typed.joined(separator: " "))
        #expect(try gain(c) == "6")
        #expect(exgBankHex(c.bytes, chip: 0).split(separator: " ")[3] == "05")
        #expect(exgBankHex(c.bytes, chip: 1) == test[1])

        // Text that is not 10 bytes of hex is refused and changes nothing.
        #expect(throws: ExgBankRefused.self) {
            try setExgBank(c, chip: 1, hex: "zz")
        }
        #expect(exgBankHex(c.bytes, chip: 1) == test[1])

        // Off turns the ExG sensors off.
        try c.setExgMode(-1)
        #expect(c.exgMode == -1)
        #expect(c.sensors.filter(isExgSensor).allSatisfy { (try? c.sensorEnabled($0)) == false })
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

    @Test func anExgBankIsTenBytesOfHex() throws {
        #expect(try parseExgBank("02 a0 10 40 40 2d 00 00 02 03") == [0x02, 0xa0, 0x10, 0x40, 0x40, 0x2d, 0x00, 0x00, 0x02, 0x03])
        #expect(try parseExgBank("0x02,0xA0,0x10,0x40,0x40,0x2D,0,0,2,3") == [0x02, 0xa0, 0x10, 0x40, 0x40, 0x2d, 0x00, 0x00, 0x02, 0x03])
        for bad in ["zz", "", "02 a0 10 40 40 2d 00 00 02", "02 a0 10 40 40 2d 00 00 02 03 04", "102 a0 10 40 40 2d 00 00 02 03"] {
            #expect(throws: ExgBankRefused.self, "\(bad)") { _ = try parseExgBank(bad) }
        }
        var bytes = Data(repeating: 0, count: 40)
        bytes[13] = 0x15
        bytes[29] = 0xab
        #expect(exgBankHex(bytes, chip: 0) == "00 00 00 15 00 00 00 00 00 00")
        #expect(exgBankHex(bytes, chip: 1) == "00 00 00 00 00 00 00 00 00 ab")
        #expect(exgBankHex(Data(count: 25), chip: 1) == "")
    }

    @Test func aRateRowReadsAsTheTypeScriptAppWritesIt() {
        #expect(rateRowText(RateRow(sensor: "gyro", hz: 256, covers: true), samplingRate: 51.2)
            == "Gyroscope: 256 Hz, keeps up with the 51.2 Hz stream")
        #expect(rateRowText(RateRow(sensor: "mag", hz: 10, covers: false), samplingRate: 51.2)
            == "Magnetometer: 10 Hz, slower than the 51.2 Hz stream")
    }

    @Test func theModuleIsShownByItsLabelAndLoggedWithItsOwnTextAfterIt() {
        // The library's own label for an IF820's text.
        let text = "CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50"
        let label = LogAndStreamProtocol().bluetoothModuleLabel(text)
        #expect(bluetoothModuleShown(label) == "IF820 v1.4.18.18")
        #expect(bluetoothModuleLogLine(label, text)
            == "Bluetooth module: IF820 v1.4.18.18 (CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50)")
    }

    @Test func aModuleThatGaveNoTextIsNotReportedAndATextNoRuleKnowsIsLoggedOnce() {
        #expect(bluetoothModuleShown(nil) == "not reported")
        #expect(bluetoothModuleLogLine(nil, "") == "Bluetooth module: not reported")
        #expect(bluetoothModuleLogLine(nil, "\0\0") == "Bluetooth module: not reported")
        #expect(bluetoothModuleLogLine("Some module 2", " Some module 2 ") == "Bluetooth module: Some module 2")
    }

    @Test func thePlatformThatWroteANameRecordInTheCardsWords() {
        #expect(namePlatformName(nil) == nil)
        #expect(namePlatformName(NamePlatform.unknown) == "unknown")
        #expect(namePlatformName(NamePlatform.shimmer3) == "Shimmer3")
        #expect(namePlatformName(NamePlatform.shimmer3R) == "Shimmer3R")
        #expect(namePlatformName(NamePlatform.shimmer4Sdk) == "Shimmer4 SDK")
    }

    @Test func aModuleImageChosenIsNamedWithItsSizeAndItsCrc32InEightHexDigits() {
        let image = Data((0..<1300).map { UInt8(($0 * 7 + 3) & 0xFF) })
        #expect(moduleImageLine("if820.bin", image) == "if820.bin, 1.3 KB, CRC-32 5d8caf24")
        #expect(moduleImageLine("empty.bin", Data()) == "empty.bin, 0 B, CRC-32 00000000")
        #expect(moduleImageLine("x", size: 9, crc32: 0xCBF4_3926) == "x, 9 B, CRC-32 cbf43926")
    }

    @Test func aRefusalAFirmwareUpdateWouldMendSaysSoAndTheOthersStandAsTheLibraryGivesThem() {
        #expect(moduleRefusalLine("some firmware", If820Unsupported.notLogAndStream) == "some firmware: update the firmware first")
        #expect(moduleRefusalLine("too old", If820Unsupported.firmwareTooOld) == "too old: update the firmware first")
        #expect(moduleRefusalLine("the module update is for a Shimmer3R only", If820Unsupported.notShimmer3R)
            == "the module update is for a Shimmer3R only")
        #expect(moduleRefusalLine("not known yet", If820Unsupported.unknown) == "not known yet")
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

    @Test func eventMarkersAreDrawnAtTheirDistanceFromTheLatestSample() {
        // bindings/CAPTURE.md's cases: a record's ticks, the latest sample's raw Timestamp, and where
        // the record is drawn with that sample at 12.5 s.
        let cases: [(ticks: Int, timestamp: Int, x: Double)] = [
            (1_000_000, 967_232, 13.5),
            (83616, 100_000, 12.0),
            (16_777_472, 16_776_960, 12.515625),  // the timestamp wrapped since
            (16_776_960, 256, 12.484375),  // before the wrap
            (0x0123_4567_89AB, 6_782_174, 12.600006103515625),
            (8_388_608, 0, -243.5),  // half the 24 bits away
        ]
        for c in cases {
            #expect(markerX(ticks: c.ticks, latestTimestamp: c.timestamp, latestX: 12.5) == c.x, "\(c)")
        }

        // Edges (type 1) and losses of edges (type 4) are drawn, coloured for their input; the inputs'
        // state (2) and heartbeats (3) are not.
        func record(_ kind: Int, channel: Int) -> EventRecord {
            EventRecord(kind: kind, flags: 0, seq: 0, ticks: 1_000_000, channel: channel, state: 0, dropped: 0, message: "words")
        }
        #expect(plotMarker(record(1, channel: 0), latestTimestamp: 967_232, latestX: 12.5)
            == PlotMarker(x: 13.5, label: "words", input: .button))
        #expect(plotMarker(record(1, channel: 1), latestTimestamp: 967_232, latestX: 12.5)?.input == .ttl)
        #expect(plotMarker(record(4, channel: 255), latestTimestamp: 967_232, latestX: 12.5)?.input == .other)
        #expect(plotMarker(record(2, channel: 255), latestTimestamp: 967_232, latestX: 12.5) == nil)
        #expect(plotMarker(record(3, channel: 255), latestTimestamp: 967_232, latestX: 12.5) == nil)

        // A label closer than 40 points to the last one drawn is left out.
        #expect(markerLabelled([0, 30, 41, 80, 81.5, 200]) == [true, false, true, false, true, true])
        #expect(markerLabelled([0, 40, 79.5, 80]) == [true, true, false, true]) // one exactly 40 away is drawn

        // At most the last 500, kept in time order, the earliest dropped first; Clear empties them.
        var list = PlotMarkerList()
        list.add(PlotMarker(x: 2, label: "b", input: .button))
        list.add(PlotMarker(x: 1, label: "a", input: .button))
        #expect(list.markers.map(\.label) == ["a", "b"])
        for i in 0..<600 { list.add(PlotMarker(x: 10 + Double(i), label: "\(i)", input: .ttl)) }
        #expect(list.markers.count == 500 && list.markers.first?.label == "100" && list.markers.last?.label == "599")
        list.clear()
        #expect(list.markers.isEmpty)
    }

    @Test func aRecordsTimeIsWrittenInMillisecondsSinceTheEpochAndInUtc() {
        // bindings/CAPTURE.md's cases.
        let cases: [(ticks: Int, offset: Int, unixMs: String, utc: String)] = [
            (58_812_707_639_296, 0, "1794821400125.000", "2026-11-16T09:30:00.125Z"),
            (58_812_707_639_297, 0, "1794821400125.031", "2026-11-16T09:30:00.125Z"),
            (58_812_707_639_296, -117_964_800, "1794817800125.000", "2026-11-16T08:30:00.125Z"),
        ]
        for c in cases {
            let ms = eventUnixMs(ticks: c.ticks, offsetTicks: c.offset)
            #expect(String(format: "%.3f", ms) == c.unixMs, "\(c)")
            #expect(isoUtc(ms) == c.utc, "\(c)")
        }
        // The milliseconds are taken whole, not rounded: .998 is still the 59th.
        #expect(isoUtc(1_793_355_451_059.998) == "2026-10-30T10:17:31.059Z")
    }

    @Test func theEventMarkersAreSavedAsShimmerCaptureWebSavesThem() throws {
        let saved = Date(timeIntervalSince1970: 1_794_821_400.125)
        #expect(eventCsvFileName(source: "live", saved: saved) == "events_live_2026-11-16T09-30-00-125Z.csv")
        #expect(eventCsvFileName(source: "file", saved: saved) == "events_file_2026-11-16T09-30-00-125Z.csv")

        // A live record: its offset 0.
        let live = EventRecord(
            kind: 1, flags: 0x05, seq: 7, ticks: 58_812_707_639_296, channel: 1, state: 2, dropped: 3, message: "TTL high")
        #expect(eventCsvRow(live, source: "live", offsetTicks: 0)
            == "live,7,1,TTL high,1,0,1,0x05,58812707639296,1794821400125.000,2026-11-16T09:30:00.125Z,3")
        var list = EventMarkerList()
        list.optedIn()
        list.add(live)
        #expect(eventCsv(list) == eventCsvNames + "\r\n"
            + "live,7,1,TTL high,1,0,1,0x05,58812707639296,1794821400125.000,2026-11-16T09:30:00.125Z,3\r\n")
        #expect(eventCsvNames == "source,seq,type,event,channel,button,ttl,flags,ticks,unix_ms,time_utc,dropped")

        // An event file's records, read by the library: the first, a press; the last, which is of no
        // input; every one since the list was cleared, the oldest first, not just the 200 shown.
        let bytes = try fileRecordsBytes("file_records_event_files", 0)
        let file = try CompanionFile.events.read(bytes)
        let records = eventFileRecords(file)
        #expect(records.count == 17)
        list.showFile("000", records: records, offsetTicks: 0)
        let lines = eventCsv(list).components(separatedBy: "\r\n")
        #expect(lines.count == 1 + 17 + 1 && lines.last == "")
        #expect(lines[1] == "file,0,1,Button pressed,0,1,0,0x00,58764666458276,1793355299630.005,2026-10-30T10:14:59.630Z,0")
        #expect(lines[17] == "file,16,3,End of file,,0,0,0x80,58764671420334,1793355451059.998,2026-10-30T10:17:31.059Z,0")
        #expect(!eventCsv(list).replacingOccurrences(of: "\r\n", with: "").contains("\n"))
        // A cell with a comma is quoted, as a recording's.
        var quoted = live
        quoted.message = "a, b"
        #expect(eventCsvRow(quoted, source: "live", offsetTicks: 0).contains(",\"a, b\","))
    }

    @Test func aCompanionTickedItselfIsTakenOnceAndStaysWithConsensysLayout() {
        let data = SdFile(path: "data/T/S-000/000", size: 10)
        let event = SdFile(path: "events/T/S-000/000", size: 4)
        let companion = { (path: String) in !path.hasPrefix("data/") }
        let off = sdTicked([event, data, event], consensys: false, companion: companion)
        #expect(off.map(\.path) == [event.path, data.path] && off.map(\.companion) == [true, false])
        #expect(sdTicked([event, data], consensys: true, companion: companion).map(\.path) == [data.path])
        #expect(sdTicked([event], consensys: true, companion: companion).isEmpty)
    }

    @Test func aFilesKindIsItsExtensionInAnyCase() {
        #expect(CompanionFile(name: "000.WAV") == .wav && CompanionFile(name: "001.wav") == .wav)
        #expect(CompanionFile(name: "000.AFP") == .fingerprint && CompanionFile(name: "000.aFp") == .fingerprint)
        #expect(CompanionFile(name: "000") == .events && CompanionFile(name: "000.bin") == .events)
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
            let original = try Data(contentsOf: conformanceTrace(name))
            #expect(bundled == original, "\(name).trace differs from conformance/traces: copy it again")
        }
    }
}
