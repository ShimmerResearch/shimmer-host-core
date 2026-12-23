// The check bindings/CAPTURE.md asks of every Capture app: every command driven on one device,
// failing on any error. CI runs it against the recorded sensor (CaptureKitTests); the macOS app runs
// it on a real unit with --check, leaving out what changes the unit: the sampling-rate write, the
// factory test (which writes a file to its SD card), setting its clock and the red LED.

import Foundation
import ShimmerHostCore
import ShimmerLogAndStream

public enum CaptureCheck {
    /// Connect and handshake, read the battery and the status, start, record and check the CSV's
    /// rows (shimmer-capture-web's file), stop, run the event markers and audio view as the recorded
    /// sensor holds it (the probes' answers, the three settings written, the markers on, the records
    /// listed, both statuses read, the markers off; before any other configuration write), write the
    /// sampling rate, edit the configuration (a sensor turned on, a range
    /// changed) and write it, read the calibrations and write one, start and stop logging to the SD
    /// card and update its configuration file, read the names (and say which platform wrote the
    /// record), write, preview and restore them and
    /// arm the reboot on disconnect, read the SD card and go down to a session, download its files
    /// (its companion files left on the card) and delete them, then with Consensys backup layout off
    /// download another session's files with their event files, WAVs and fingerprint files and
    /// delete them, run the data-rate test, run the factory test's chips suite and save its
    /// report, read the Bluetooth module's version (shown by its label) and the clock, set the clock,
    /// toggle the red LED twice, measure the clock drift and save it, name the module's image with
    /// its CRC-32 and update the Bluetooth module with it (the recorded sensor only), disconnect,
    /// connect again.
    /// Without `changes`, what changes a unit is left out: the sampling rate, the configuration's
    /// write (it is only listed), the calibration's write (they are only read), SD logging, the
    /// names past their read, the event markers and audio view past its probes and its two status
    /// reads, the SD card past its free space and root, the factory test, the clock's setting and the LED. What failed, in words; empty if nothing did.
    public static func run(
        _ target: Target, folder: URL, streamSeconds: Double = 3, changes: Bool = true,
        link: Link? = nil, say: @escaping @Sendable (String) -> Void = { _ in }
    ) async -> [String] {
        var problems: [String] = []
        let logged = LogCounter()
        let session = DeviceSession(target: target)
        session.testLink = link
        session.onLog = { entry in
            logged.add(entry)
            say("  \(entry.line)")
        }
        func step(_ what: String, _ ok: Bool) {
            say("\(ok ? "ok  " : "FAIL") \(what)")
            if !ok { problems.append(what) }
        }

        do {
            try await session.connect()
        } catch {
            step("connect and handshake: \(error)", false)
            return problems
        }
        var f = session.figures()
        step("connect and handshake: \(f.hardware ?? "-")", f.ready)

        let batteries = logged.count("battery:")
        session.readBattery()
        step("read battery", await eventually(5) { logged.count("battery:") > batteries })
        let statuses = logged.count("status:")
        session.readStatus()
        step("read status", await eventually(5) { logged.count("status:") > statuses })

        session.startStreaming()
        step("start", await session.wait(seconds: 5) { $0.streaming })
        do {
            try session.startRecording(folder: folder)
        } catch {
            step("record: \(error)", false)
        }
        try? await Task.sleep(nanoseconds: UInt64(streamSeconds * 1e9))
        f = session.figures()
        let file = f.recording
        session.stopRecording()
        _ = await session.wait(seconds: 5) { $0.recordedRows > 0 }
        let rows = session.figures().recordedRows
        step("stream \(streamSeconds) s: \(f.samples) samples, \(f.missing) missing, reception \(formatted(f.reception, 2)) %",
             f.samples > 0 && f.missing == 0)
        step("record: \(rows) rows in \(file?.lastPathComponent ?? "no file")", file.map { csvIsWhole($0, rows: rows) } ?? false)

        session.stopStreaming()
        step("stop", await session.wait(seconds: 5) { $0.ready })

        // The event markers and audio recording: what the probes at READY said; with changes, the
        // view as the recorded sensor holds it: Button Mode set to record presses only, Record TTL
        // Input turned on and Audio Recording set to the fingerprint, checked and written, the
        // markers on and their three records listed, both statuses read, the markers off. On a
        // unit, the probes and the two status reads only, each where its probe said yes. Before
        // any other configuration write: the recorded sensor answers every configuration read
        // after this write with these settings in, and a Write of them then finds nothing to write.
        let events = await EventsCard(session: session)
        await MainActor.run { events.refresh() }
        let hasEvents = await events.eventChannel
        let hasAudio = await events.audio
        step("event markers and audio: the firmware has the event markers: \(probeText(hasEvents)); "
            + "it records audio: \(probeText(hasAudio))",
            changes ? hasEvents == true && hasAudio == true : hasEvents != nil && hasAudio != nil)
        if changes {
            if let c = session.editConfiguration() {
                var refused: String?
                do {
                    try c.set("button_mode", to: 5)
                    try c.set("ttl_input", to: 1)
                    try c.set("audio_mode", to: 1)
                } catch {
                    refused = "\(error)"
                }
                // The edit changes configuration bytes 232 and 233 of the device's, and no other.
                let changed = changedBytes(c.bytes, from: session.deviceConfiguration())
                var asked = false
                let writes = session.figures().configurationWrites
                let outcome = session.writeEdit(c, confirmSpeech: {
                    asked = true
                    return true
                })
                let written = await session.wait(seconds: 25) { $0.configurationWrites > writes && $0.ready }
                f = session.figures()
                // What the device holds afterwards is the edit: bytes 232 and 233 as written.
                let differs = changedBytes(c.bytes, from: session.deviceConfiguration())
                // Nothing for the firmware's checks to correct, and no raw audio to ask about.
                let unasked = refused == nil && outcome == .written(corrected: 0) && !asked
                step("event markers and audio: Button Mode, Record TTL Input and Audio Recording written "
                    + "(\(changed) bytes)\(refused.map { "; refused: \($0)" } ?? ""): \(f.configurationResult ?? "no result")",
                    unasked && changed == 2 && written && f.configurationComplete == true && differs == 0)
            } else {
                step("event markers and audio: no configuration to edit", false)
            }

            let on = await events.setMarkers(true)
            let listed = await eventually(10) { session.eventMarkers().records.count >= 3 }
            let list = session.eventMarkers()
            let texts: [String] = list.records.map { "\($0.seq) \($0.message)" }
            // The newest first: the release, the press, the inputs' state. On the device's clock the
            // press is about 1.5 s after the state, and the release 250 ms after the press.
            let seconds: [Double] = list.records.map { Double($0.ticks) / 32768 }
            var paced = false
            if seconds.count == 3 {
                let pressAfter: Double = seconds[1] - seconds[2]
                let releaseAfter: Double = seconds[0] - seconds[1]
                paced = pressAfter > 1 && pressAfter < 2 && abs(releaseAfter - 0.25) < 0.001
            }
            let expected: [String] = ["2 Button released", "1 Button pressed", "0 Initial state"]
            let asRecorded = texts == expected && list.lost == 0 && paced
            step("event markers and audio: the markers on\(on.map { ": \($0)" } ?? ""); \(texts), \(list.lost) lost",
                 on == nil && listed && asRecorded)

            let eventProblem = await events.readEventStatus()
            let eventStatus = await events.eventStatus
            step("event markers and audio: the event status: \(eventStatus ?? "-")",
                 eventProblem == nil && eventStatus?.contains("next seq 3") == true)
            let audioProblem = await events.readAudioStatus()
            let audioStatus = await events.audioStatus
            step("event markers and audio: the audio status: \(audioStatus ?? "-")",
                 audioProblem == nil && audioStatus?.hasPrefix("mode 1") == true)

            let off = await events.setMarkers(false)
            let result = await events.streamResult
            step("event markers and audio: the markers off: \(result?.message ?? "-")",
                 off == nil && result?.complete == true && !session.figures().eventMarkersOn)
        } else {
            if hasEvents == true {
                let problem = await events.readEventStatus()
                let status = await events.eventStatus
                step("event markers and audio: the event status: \(status ?? "-")", problem == nil)
            }
            if hasAudio == true {
                let problem = await events.readAudioStatus()
                let status = await events.audioStatus
                step("event markers and audio: the audio status: \(status ?? "-")", problem == nil)
            }
        }
        _ = await session.wait(seconds: 5) { $0.ready }

        if changes {
            let configured = logged.count("sampling rate")
            let rate = session.figures().rateHz
            session.setSamplingRate(rate == 256 ? 51.2 : 256)
            let written = await eventually(10) { logged.count("sampling rate") > configured }
            _ = await session.wait(seconds: 5) { $0.ready }
            step("write the sampling rate: \(session.figures().configurationResult ?? "no result")", written)
        }

        if let c = session.editConfiguration() {
            let settings = c.settings
            let sensors = c.sensors
            step("the configuration: \(settings.count) settings, \(sensors.count) sensors, problems \(c.problems)",
                 !settings.isEmpty && !sensors.isEmpty)
            if changes {
                let off = sensors.first { (try? c.sensorEnabled($0)) == false }
                let noted = off.flatMap { try? c.setSensorEnabled($0, true) } ?? []
                if let range = settings.first(where: { $0.key == "gyro_range" && $0.readOnly == nil }),
                   let now = try? c.get(range.key), let other = range.options.first(where: { $0.value != now }) {
                    try? c.set(range.key, to: other.value)
                }
                let changed = changedBytes(c.bytes, from: session.deviceConfiguration())
                let writes = session.figures().configurationWrites
                // As the editor's Write: the firmware's checks made on the edit, then the edit written.
                var corrected = -1
                if case .written(let n) = session.writeEdit(c, confirmSpeech: { true }) { corrected = n }
                let written = await session.wait(seconds: 25) { $0.configurationWrites > writes && $0.ready }
                f = session.figures()
                step("write the configuration (\(off.map(sensorName) ?? "no sensor") on\(noted.isEmpty ? "" : ", \(noted)"), "
                    + "the gyro's range; \(changed) bytes; the firmware's checks changed \(corrected)): "
                    + "\(f.configurationResult ?? "no result")",
                    written && changed > 0 && corrected >= 0 && f.configurationComplete == true)
            }
        } else {
            step("the configuration: none to edit", false)
        }

        let calibrations = session.calibrations()
        step("the calibrations: \(calibrations.count), \(calibrations.filter(\.own).count) the device's own",
             !calibrations.isEmpty)
        if changes, let c = calibrations.first(where: { $0.sensor == "gyro" }) ?? calibrations.first {
            var values = c.inForce
            values.offset[0] += 1
            let writes = session.figures().configurationWrites
            session.writeCalibration(sensorId: c.sensorId, range: c.range, values)
            let written = await session.wait(seconds: 25) { $0.configurationWrites > writes && $0.ready }
            f = session.figures()
            step("write the calibration (\(sensorName(c.sensor)), \(c.rangeLabel)): \(f.configurationResult ?? "no result")",
                 written && f.configurationComplete == true)
        }

        if changes {
            for (what, command, said) in [
                ("start logging", session.startLogging, "SD logging start"),
                ("stop logging", session.stopLogging, "SD logging stop"),
                ("update the SD card's configuration file", session.updateSdLogConfig, "SD configuration file update"),
            ] {
                let before = logged.count(said)
                let statuses = logged.count("status:")
                command()
                let answered = await eventually(5) { logged.count(said) > before }
                if said != "SD configuration file update" { _ = await eventually(5) { logged.count("status:") > statuses } }
                _ = await session.wait(seconds: 5) { $0.ready }
                step("\(what): \(logged.last(said) ?? "no answer")", answered && logged.last(said)?.contains("acknowledged") == true)
            }
        }

        // The names: read; with changes, the Acme names written and read back, the reboot armed, the
        // stock names restored. On a unit without the record, the library's refusal.
        let names = await NamesCard(session: session)
        let readProblem = await names.read()
        let record = await names.record
        step("names: \(readProblem ?? record.map { "\($0.names.btClassic), \($0.names.ble), \($0.names.usbProduct), \($0.names.usbManufacturer)\($0.valid ? "" : " (not valid)")" } ?? "-")",
             readProblem == nil || (!changes && readProblem?.contains("not sent") == true))
        // Once a record is read, the platform that wrote it: the recorded sensor's is a Shimmer3R's.
        if record != nil {
            let writtenBy = await names.writtenBy
            step("names: \(writtenBy ?? "the platform that wrote the record is not shown")",
                 target.transport == .recorded ? writtenBy == "Written by: Shimmer3R" : writtenBy != nil)
        }
        if changes && readProblem == nil {
            await MainActor.run {
                names.typed = Names(btClassic: "Acme", ble: "AcmeBLE", usbProduct: "Acme", usbManufacturer: "Acme Health Ltd.")
            }
            let previews = await MainActor.run { NameField.allCases.map { names.check($0).preview } }
            step("names: previewed as \(previews)",
                 previews == ["Acme-2F31-BT", "AcmeBLE-2F31-BLE", "Acme 2F31", "Acme Health Ltd."])
            let written = await names.write()
            let back = await names.record?.names.btClassic
            step("names: written and read back\(written.map { ": \($0)" } ?? "")", written == nil && back == "Acme")
            let armed = await names.armReboot()
            step("names: the reboot on disconnect armed\(armed.map { ": \($0)" } ?? "")", armed == nil)
            let restored = await names.restoreStock()
            let stock = await names.stock
            step("names: the stock names restored\(restored.map { ": \($0)" } ?? "")", restored == nil && stock)
        }

        // The SD card over Bluetooth: down to a session, its files downloaded and verified, then
        // deleted with the folders they leave; on a unit, its free space and root only, or the
        // library's refusal where the unit has no SD transfer.
        let card = await SdCard(session: session)
        let opened = await card.open()
        let free = await card.free
        let rootCount = await card.entries.count
        let refusedUnsent = opened?.contains("not sent") == true
        step("SD card: \(opened ?? free.map { "\(byteCount(UInt64($0[0]) * 1024)) free, \(rootCount) entries at its root" } ?? "-")",
             opened == nil || (!changes && refusedUnsent))
        if changes && opened == nil {
            let trial = "data/DefaultTrial_1790927000"
            let sessionFolder = "\(trial)/Shimmer_2F31-000"
            var problem: String?
            for path in ["data", trial, sessionFolder] where problem == nil {
                problem = await card.openFolder(path)
            }
            let names = await card.entries.map(\.name)
            step("SD card: down to the session\(problem.map { ": \($0)" } ?? ""), \(names)", problem == nil && names == ["000", "001"])
            await MainActor.run { card.selected = Set(names.map { SdCard.child(sessionFolder, $0) }) }
            let into = folder.appendingPathComponent("sd")
            let downloaded = await card.download(into: into)
            let run = await card.run
            let stamp = run?.stamp ?? "-"
            let sizes = names.map { name -> UInt64 in
                let url = into.appendingPathComponent("\(stamp)/e747aa7d2f31/\(sessionFolder)/\(name)")
                return (try? FileManager.default.attributesOfItem(atPath: url.path)[.size] as? UInt64) ?? 0
            }
            step("SD card: downloaded under <stamp>/<MAC>/, \(run?.verified.count ?? 0) verified\(downloaded.map { ": \($0)" } ?? "")",
                 downloaded == nil && run?.verified.count == 2 && sizes == [3000, 2500])
            // The session's event files stay on the card with the layout on; it has no audio.
            step("SD card: \(run?.companionsLeft ?? 0) companion file(s) left on the card",
                 run?.companionsLeft == 2 && run?.unlisted.isEmpty == true)
            let deleted = await card.deleteVerified()
            let left = await (card.at, card.entries.map(\.name))
            step("SD card: the verified deleted, and their folders\(deleted.map { ": \($0)" } ?? "")",
                 deleted == nil && left.0 == "data" && left.1.count == 18 && !left.1.contains("DefaultTrial_1790927000"))

            // With the layout off, another session: each data file followed by its event file, its
            // WAV and its fingerprint file, each verified at its path on the card, then all eight
            // deleted with the session's folders under data/, events/ and audio/ and the trial's.
            await MainActor.run { card.consensys = false }
            let trial00 = "data/Trial_00/Shimmer_2F31-000"
            var opening: String?
            for path in ["data/Trial_00", trial00] where opening == nil {
                opening = await card.openFolder(path)
            }
            let files = await card.entries.map(\.name)
            step("SD card: down to \(trial00)\(opening.map { ": \($0)" } ?? ""), \(files)", opening == nil && files == ["000", "001"])
            await MainActor.run { card.selected = Set(files.map { SdCard.child(trial00, $0) }) }
            let withCompanions = await card.download(into: into)
            let second = await card.run
            let taken = second?.files.map(\.path) ?? []
            let held = taken.map { described(into, $0) }
            step("SD card: with the layout off, \(taken.count) file(s), \(second?.verified.count ?? 0) verified: \(held)"
                + "\(withCompanions.map { ": \($0)" } ?? "")",
                 withCompanions == nil && taken == companionDownload && second?.verified == companionDownload
                    && held == companionFiguresExpected)
            let deletedAll = await card.deleteVerified()
            let after = await (card.at, card.entries.map(\.name))
            step("SD card: the eight deleted, and their folders\(deletedAll.map { ": \($0)" } ?? "")",
                 deletedAll == nil && after.0 == "data" && after.1.count == 17 && !after.1.contains("Trial_00"))
            await MainActor.run { card.consensys = true }
        }
        _ = await session.wait(seconds: 5) { $0.ready }

        session.startDataRateTest(seconds: 5)
        let tested = await session.wait(seconds: 15) { $0.dataRateMessage != nil && $0.ready }
        f = session.figures()
        step("data-rate test, 5 s: \(f.dataRateMessage ?? f.lastError ?? "no result")", tested)

        if changes {
            session.startFactoryTest(suite: 2)
            let ended = await session.wait(seconds: 75) { $0.factoryTest != nil && $0.ready }
            f = session.figures()
            step("factory test: \(f.factoryTest.map(factoryTestSummary) ?? f.lastError ?? "no result")",
                 ended && f.factoryTest?.outcome == .complete)
            do {
                let saved = try session.saveFactoryReport(folder: folder)
                let text = try String(contentsOf: saved, encoding: .utf8)
                step("save the report: \(saved.lastPathComponent)", text.contains("TEST END"))
            } catch {
                step("save the report: \(error)", false)
            }
        }

        session.readBluetoothModule()
        let read = await session.wait(seconds: 5) { $0.bluetoothModuleLabel != nil && $0.ready }
        let module = session.figures().bluetoothModuleLabel
        // Shown by the library's label; the recorded sensor's module is an IF820, and the log's line
        // has the module's own text in brackets after the label.
        let line = logged.last("Bluetooth module: IF820 v")
        let labelled = target.transport != .recorded
            || (module?.hasPrefix("IF820 v") == true && line?.contains(" (CYW20820 ") == true)
        step("Bluetooth module: \(module ?? "no answer")", read && labelled)
        step("MAC address: \(session.figures().macAddress ?? "none")", session.figures().macAddress != nil)

        session.readClock()
        let clocked = await session.wait(seconds: 5) { $0.clock != nil && $0.ready }
        step("read the clock: \(session.figures().clock.map { clockDifference($0.offsetMs) } ?? "no answer")", clocked)
        if changes {
            let before = session.figures().clock
            session.setClock()
            let set = await session.wait(seconds: 5) { $0.clock != before && $0.ready }
            step("set the clock: \(session.figures().clock.map { clockDifference($0.offsetMs) } ?? "no answer")", set)
            // Twice, to leave it as it was.
            let toggles = logged.count("red LED toggle")
            session.toggleLed()
            _ = await eventually(5) { logged.count("red LED toggle") > toggles }
            session.toggleLed()
            let toggled = await eventually(5) { logged.count("red LED toggle") > toggles + 1 }
            _ = await session.wait(seconds: 5) { $0.ready }
            step("toggle the red LED twice", toggled)
        }

        session.startDrift(seconds: 0.5)
        let measured = await session.wait(seconds: 10) { ($0.drift?.samples.count ?? 0) >= 3 }
        session.stopDrift()
        _ = await session.wait(seconds: 5) { !$0.measuringDrift && $0.ready }
        f = session.figures()
        step("clock drift: \(f.drift?.samples.count ?? 0) samples, slope \(f.drift.map { "\($0.slope)" } ?? "-")",
             measured && f.drift.map { !$0.slope.isNaN } == true)
        do {
            let saved = try session.saveDrift(folder: folder)
            let lines = try String(contentsOf: saved, encoding: .utf8).split(separator: "\n")
            step("save the clock drift: \(saved.lastPathComponent)", lines.count == 1 + (f.drift?.samples.count ?? -1))
        } catch {
            step("save the clock drift: \(error)", false)
        }

        f = session.figures()
        step("no errors\(f.errors > 0 ? ": \(f.errors), the last \(f.lastError ?? "")" : "")", f.errors == 0)

        // The Bluetooth module's update: an image taken and verified; the module restarts, which ends
        // the session. Never on a real unit from here.
        if changes && target.transport == .recorded {
            let image = Data((0..<1300).map { UInt8(($0 * 7 + 3) & 0xFF) })
            // The image as the card names it once chosen, with the library's CRC-32 of it.
            let chosen = moduleImageLine("if820.bin", image)
            step("the module's image chosen: \(chosen)", chosen == "if820.bin, 1.3 KB, CRC-32 5d8caf24")
            do {
                let r = try await session.updateModule(image: image)
                let ended = await session.wait(seconds: 5) { $0.ended }
                step("update the Bluetooth module: \(r.message), \(r.chunk)-byte writes; the session ended",
                     r.complete && r.chunk == 512 && session.figures().moduleSent == 1300 && ended)
            } catch {
                step("update the Bluetooth module: \(error)", false)
            }
        }
        await session.disconnect()
        step("disconnect", session.figures().ended)

        try? await Task.sleep(nanoseconds: target.transport == .recorded ? 0 : 8_000_000_000)  // the unit's rest
        let again = DeviceSession(target: target)
        again.testLink = link == nil ? nil : try? RecordedSensor.standard()
        do {
            try await again.connect()
            step("connect again", again.figures().ready)
        } catch {
            step("connect again: \(error)", false)
        }
        await again.disconnect()
        return problems
    }

    /// The recorded sensor's second session, downloaded with Consensys backup layout off: each data
    /// file, then its event file, its WAV and its fingerprint file (`sd_card_companions`).
    static let companionDownload = ["000", "001"].flatMap { n in
        [
            "data/Trial_00/Shimmer_2F31-000/\(n)", "events/Trial_00/Shimmer_2F31-000/\(n)",
            "audio/Trial_00/Shimmer_2F31-000/\(n).WAV", "audio/Trial_00/Shimmer_2F31-000/\(n).AFP",
        ]
    }

    /// What `described` finds of those eight files, in their order.
    static let companionFiguresExpected = [
        "3000 B, logged data", "336 B, 17 records", "712 B, 100 samples", "556 B, 2 CHUNK, 3 LANDMARK",
        "2500 B, logged data", "336 B, 17 records", "812 B, 150 samples", "556 B, 2 CHUNK, 3 LANDMARK",
    ]

    /// What a file downloaded into `folder` from `path` on the card holds, read back by the library:
    /// its size, then for a data file that `SdDataFile` reads it, for an event file its records
    /// after the header, for a WAV its samples, for a fingerprint file its CHUNK and LANDMARK
    /// records; or that it does not read.
    static func described(_ folder: URL, _ path: String) -> String {
        let url = folder.appendingPathComponent(path)
        guard let data = try? Data(contentsOf: url) else { return "missing" }
        let size = "\(data.count) B"
        if path.hasPrefix("data/") {
            return SdCard.unverified(url, size: UInt64(data.count)) == nil ? "\(size), logged data" : "\(size), not read"
        }
        let kind = CompanionFile(name: url.lastPathComponent)
        guard let file = try? kind.read(data) else { return "\(size), not read" }
        switch kind {
        case .events:
            return "\(size), \(file.records.count - 1) records"
        case .wav:
            return "\(size), \(file.header.number("samples").map(csvNumber) ?? "-") samples"
        case .fingerprint:
            let kinds: [String?] = file.records.dropFirst().map { $0.text("kind") }
            return "\(size), \(kinds.filter { $0 == "CHUNK" }.count) CHUNK, \(kinds.filter { $0 == "LANDMARK" }.count) LANDMARK"
        }
    }

    /// shimmer-capture-web's file: names led by HostTime_ms and TIMESTAMP, units led by ms and ticks,
    /// then `rows` rows of as many values; CRLF.
    static func csvIsWhole(_ url: URL, rows: Int) -> Bool {
        guard let text = try? String(contentsOf: url, encoding: .utf8), text.hasSuffix("\r\n") else { return false }
        let lines = text.components(separatedBy: "\r\n")
        guard lines.count == 2 + rows + 1, rows > 0 else { return false }
        let names = lines[0].split(separator: ",")
        let units = lines[1].split(separator: ",", omittingEmptySubsequences: false)
        return names.prefix(2) == ["HostTime_ms", "TIMESTAMP"] && units.prefix(2) == ["ms", "ticks"]
            && units.count == names.count && names.dropFirst(2).allSatisfy { $0.hasSuffix("_CAL") || $0.hasSuffix("_RAW") }
            && lines[2..<(2 + rows)].allSatisfy { $0.split(separator: ",", omittingEmptySubsequences: false).count == names.count }
    }
}

/// What a session logged, from its queue.
final class LogCounter: @unchecked Sendable {
    private let lock = NSLock()
    private var entries: [LogEntry] = []

    func add(_ entry: LogEntry) {
        lock.lock()
        entries.append(entry)
        lock.unlock()
    }

    /// The last entry's text that starts with `prefix`.
    func last(_ prefix: String) -> String? {
        lock.lock()
        defer { lock.unlock() }
        return entries.last { $0.text.hasPrefix(prefix) }?.text
    }

    func count(_ prefix: String) -> Int {
        lock.lock()
        defer { lock.unlock() }
        return entries.filter { $0.text.hasPrefix(prefix) }.count
    }
}

func eventually(_ seconds: Double, _ condition: () -> Bool) async -> Bool {
    let end = monotonicSeconds() + seconds
    while monotonicSeconds() < end {
        if condition() { return true }
        try? await Task.sleep(nanoseconds: 20_000_000)
    }
    return condition()
}
