// The Swift binding's own behaviour, beyond what the traces cover: as the Python binding's
// test_protocol.py, test_configuration.py and test_sd_data_file.py check it.

import Foundation
import ShimmerHostCore
import ShimmerLogAndStream
import ShimmerVerisense
import Testing

let mono: UInt64 = 1000
let wall: UInt64 = 1_790_960_000_000

/// Replays a trace's handshake into `p`, up to its first call of `stop`; that call's argument.
@discardableResult
func handshake(_ p: LogAndStreamProtocol, from trace: String, until stop: String) throws -> String? {
    for line in try lines(of: trace) {
        let call = line.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        guard call[0] == "call" else { continue }
        let m = UInt64(call[2])!, w = UInt64(call[3])!
        switch call[1] {
        case stop: return call.count > 4 ? call[4] : nil
        case "connect": _ = try p.connect(monotonicMs: m, wallMs: w)
        case "receive": _ = try p.receive(bytes(hex: call[4]), monotonicMs: m, wallMs: w)
        case "tick": _ = try p.tick(monotonicMs: m, wallMs: w)
        default: Issue.record("the handshake of \(trace) calls \(call[1])")
        }
    }
    Issue.record("\(trace) never calls \(stop)")
    return nil
}

/// Replays a whole trace into `p`, its queries left out; every event its calls produced, in order.
func replay(_ trace: String, into p: LogAndStreamProtocol) throws -> [Event] {
    let queries: Set<String> = [
        "macaddress", "if820unsupported", "crc", "memoryread", "olderconfig", "sdbackuppath", "names", "namecheck",
        "calibrations", "eventchannel", "audio", "firmwarerules", "calibdump", "inquiry", "statusbytes",
        "calibrationwarnings", "timeline", "rewrittenbytes",
        "sensorunavailable", "exgmodes", "raterows", "settinggate",
    ]
    var events: [Event] = []
    for line in try lines(of: trace) {
        let fields = line.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        guard fields[0] == "call", !queries.contains(fields[1]) else { continue }
        let args: [String] = fields.count > 4 ? Array(fields[4...]) : [""]
        let out: Output = try call(p, fields[1], UInt64(fields[2])!, UInt64(fields[3])!, args)
        events += out.events
    }
    return events
}

@Suite struct ProtocolTests {
    @Test func theLibraryIsTheVersionThisBindingWasBuiltFor() {
        #expect(libraryVersion() == "0.1.0")
        // The ABI this binding covers: a new one needs the binding brought up to it.
        #expect(libraryAbiVersion() == 53)
    }

    @Test func theDefaultReconnectPolicyTriesASecondAfterTheLossAndAllowsATryThirtySeconds() throws {
        // C ABI 33. The traces make every reconnect with a policy; this is the core's default one.
        let r = Reconnector(0)
        #expect(r.nextDeadline == 1000)
        let early = try r.tick(999)
        #expect(early.isEmpty)
        let start = try r.tick(1000)
        #expect(start == [.startAttempt(attempt: 1)])
        #expect(r.nextDeadline == 31000)
        let failed = try r.attemptFailed(attempt: 1, 1500)
        #expect(failed == [.attemptFailed(attempt: 1, timedOut: false, nextDelayMs: 2000)])
        #expect(r.nextDeadline == 3500)
        let cancelled = try r.cancel()
        #expect(cancelled == [.finished(.cancelled)])
        #expect(r.nextDeadline == nil)
        let again = try r.cancel()
        #expect(again.isEmpty, "it is over")
    }

    @Test func withNoStatusAfterTheReconnectAStreamComesBackWithoutASecondLog() {
        #expect(planStreamResume(streamingBefore: true, sdLoggingBefore: true) == .startStreaming)
        #expect(planStreamResume(streamingBefore: false, sdLoggingBefore: true) == StreamResumeAction.none)
    }

    @Test func aNewProtocolIsDisconnectedWithNothingPending() throws {
        let p = LogAndStreamProtocol()
        #expect(try p.state == .disconnected)
        #expect(p.nextDeadline == nil)
        #expect(p.samplingRate.isNaN)
        #expect(p.channels.isEmpty)
        #expect(p.configuration.isEmpty)
        #expect(p.deviceIdentity == nil)
        #expect(p.macAddress == nil)
        #expect(p.editConfiguration() == nil)
    }

    @Test func theHandshakeStartsOnTheMonotonicClock() throws {
        let p = LogAndStreamProtocol()
        #expect(try p.connect(monotonicMs: mono, wallMs: wall).writes.isEmpty)
        #expect(p.nextDeadline == mono + 300)
        // A day on the wall clock is not 300 ms on the monotonic one.
        #expect(try p.tick(monotonicMs: mono + 299, wallMs: wall + 86_400_000).isEmpty)
        #expect(try p.tick(monotonicMs: mono + 300, wallMs: wall).writes == [Data([0x3F])])
    }

    @Test func theClocksDefaultToNow() throws {
        let p = LogAndStreamProtocol()
        let before = monotonicMs()
        _ = try p.connect()
        let deadline = try #require(p.nextDeadline)
        #expect(before + 300 <= deadline && deadline <= monotonicMs() + 300)
        #expect(abs(Double(wallMs()) - Date().timeIntervalSince1970 * 1000) < 1000)
    }

    @Test func aLinkLostReasonComesBackAsGiven() throws {
        let p = LogAndStreamProtocol()
        _ = try p.connect(monotonicMs: mono, wallMs: wall)
        let reason = "the peripheral disconnected — Gerät außer Reichweite"
        let out = try p.linkLost(reason: reason, monotonicMs: mono + 10, wallMs: wall + 10)
        #expect(out.events.first?.type == .linkLost)
        #expect(out.events.first?.message == reason)
        #expect(try p.state == .disconnected)
    }

    @Test func loggingAskedForBeforeTheHandshakeIsRefused() throws {
        let p = LogAndStreamProtocol()
        _ = try p.connect(monotonicMs: mono, wallMs: wall)
        let out = try p.stopLogging(monotonicMs: mono + 10, wallMs: wall + 10)
        #expect(out.writes.isEmpty)
        #expect(out.events.first?.type == .discarded)
        #expect(out.events.first?.message == "stop_logging() not sent; called in state Connecting")
        #expect(try p.state == .connecting)
    }

    @Test func aFactoryTestAskedForBeforeTheHandshakeIsRefused() throws {
        let p = LogAndStreamProtocol()
        _ = try p.connect(monotonicMs: mono, wallMs: wall)
        let out = try p.startFactoryTest(suite: 2, monotonicMs: mono + 10, wallMs: wall + 10)
        #expect(out.writes.isEmpty)
        #expect(out.events.first?.type == .discarded)
        #expect(out.events.first?.message == "start_factory_test() not sent; called in state Connecting")
        #expect(try p.state == .connecting)
    }

    @Test func aFactoryTestEndsWithItsReport() throws {
        // The chips suite after the recorded handshake: the result, its outcome and the report.
        let p = LogAndStreamProtocol()
        try handshake(p, from: "logandstream/factory_test_chips_pass.trace", until: "factorytest")
        // The device's status is read first (C ABI 19); an idle device is then sent the test.
        #expect(try p.startFactoryTest(suite: 2, monotonicMs: 4000, wallMs: 1_790_960_003_000).writes
            == [Data([0x72])])
        #expect(try p.state == .factoryTesting)
        #expect(try p.receive(
            Data([0xFF, 0x8A, 0x71, 0x24, 0x00, 0xBC]), monotonicMs: 4000, wallMs: 1_790_960_003_000).writes
            == [Data([0xA8, 0x02])])
        let report = "//**************************** TEST START ************************************//\r\n"
            + "\r\nOverall Result = PASS\r\n"
            + "//***************************** TEST END *************************************//\r\n"
        let out = try p.receive(
            Data([0xFF, 0xF4]) + Data(report.utf8), monotonicMs: 4030, wallMs: 1_790_960_003_030)
        let result = try #require(out.events.first { $0.type == .factoryTestResult })
        #expect(result.message == report)
        #expect(FactoryTestOutcome(rawValue: Int(result.values[1])) == .complete)
        #expect(result.values[2] == 2)
        #expect(FactoryTestVerdict(rawValue: Int(result.values[3])) == .pass)
        #expect(result.factoryTest == FactoryTestResult(
            complete: true, outcome: .complete, suite: 2, verdict: .pass, failureMask: 0, report: report))
        #expect(try p.state == .ready)
    }

    @Test func theBluetoothModuleVersionIsReadFromReadyOnly() throws {
        let p = LogAndStreamProtocol()
        _ = try p.connect(monotonicMs: mono, wallMs: wall)
        let out = try p.readBluetoothModuleVersion(monotonicMs: mono + 10, wallMs: wall + 10)
        #expect(out.writes.isEmpty)
        #expect(out.events.first?.message == "read_bluetooth_module_version() not sent; called in state Connecting")
        #expect(try p.state == .connecting)
    }

    @Test func theLastSmallCommandsAreFromReadyOnly() throws {
        let calls: [(String, (LogAndStreamProtocol) throws -> Output)] = [
            ("set_crc_mode", { try $0.setCrcMode(0, monotonicMs: 1010, wallMs: 2010) }),
            ("update_calibration_dump", { try $0.updateCalibrationDump(monotonicMs: 1010, wallMs: 2010) }),
            ("read_configuration", { try $0.readConfiguration(monotonicMs: 1010, wallMs: 2010) }),
            ("set_real_time_clock_at", { try $0.setRealTimeClockAt(1767225600000, monotonicMs: 1010, wallMs: 2010) }),
            ("inquire", { try $0.inquire(monotonicMs: 1010, wallMs: 2010) }),
            ("read_calibration_dump", { try $0.readCalibrationDump(monotonicMs: 1010, wallMs: 2010) }),
            ("write_running_settings", { try $0.writeRunningSettings(rateHz: 100, sensors: Data([1, 2, 3]), gsrRange: 5, internalExpPower: true, monotonicMs: 1010, wallMs: 2010) }),
            ("read_configuration_memory", { try $0.readConfigurationMemory(offset: 0, length: 4, monotonicMs: 1010, wallMs: 2010) }),
            ("write_configuration_memory", { try $0.writeConfigurationMemory(offset: 0, Data([1]), monotonicMs: 1010, wallMs: 2010) }),
            ("read_expansion_board_memory", { try $0.readExpansionBoardMemory(offset: 0, length: 4, monotonicMs: 1010, wallMs: 2010) }),
            ("write_expansion_board_memory", { try $0.writeExpansionBoardMemory(offset: 0, Data([1]), monotonicMs: 1010, wallMs: 2010) }),
        ]
        for (name, call) in calls {
            let p = LogAndStreamProtocol()
            #expect(p.crcMode == 0 && p.crcFailures == 0 && p.memoryRead == nil)
            #expect(p.editOlderConfiguration() == nil)
            _ = try p.connect(monotonicMs: 1000, wallMs: 2000)
            let out = try call(p)
            #expect(out.writes.isEmpty)
            #expect(out.events.first?.message == "\(name)() not sent; called in state Connecting")
            #expect(try p.state == .connecting)
        }
        #expect(DockProtocol().clockSetTime == nil)
        #expect(DockRequest.enterBootloader.rawValue == 10)
    }

    @Test func theSrBoardsAreListedForEachHardware() {
        let shimmer3r = SrBoard.list(forHardwareVersion: 10)
        #expect(shimmer3r.map(\.id) == [31, 38, 47, 48, 49])
        #expect(shimmer3r[2] == SrBoard(id: 47, name: "ECG/EMG/Resp", label: "ECG/EMG/Resp (SR47)"))
        let shimmer3 = SrBoard.list(forHardwareVersion: 3)
        #expect(shimmer3.map(\.id) == [8, 14, 31, 36, 37, 38, 44, 46, 47, 48, 49, 55])
        #expect(shimmer3.last?.label == "High-g Accel (SR55)")
        #expect(SrBoard.list(forHardwareVersion: 0) == shimmer3)
    }

    @Test func theSrNumberWriteIsFromReadyOnlyAndRefusesWhatIsNotAByte() throws {
        let p = LogAndStreamProtocol()
        _ = try p.connect(monotonicMs: 1000, wallMs: 2000)
        let out = try p.writeExpansionBoard(boardId: 47, revision: 8, specialRevision: 1, monotonicMs: 1010, wallMs: 2010)
        #expect(out.writes.isEmpty)
        #expect(out.events.first?.message == "write_expansion_board() not sent; called in state Connecting")
        #expect(try p.state == .connecting)
        #expect(throws: ShimmerLibraryError.self) {
            try LogAndStreamProtocol().writeExpansionBoard(
                boardId: 256, revision: 8, specialRevision: 1, monotonicMs: 1000, wallMs: 2000)
        }
        #expect(throws: ShimmerLibraryError.self) {
            try DockProtocol().writeExpansionBoard(
                boardId: 47, revision: 8, specialRevision: 256, monotonicMs: 1000, wallMs: 2000)
        }
    }

    @Test func aDockConfigurationWriteSetsTheClockUnlessTurnedOff() {
        // C ABI 31: on by default; setting it sends nothing.
        let d = DockProtocol()
        #expect(d.clockWithConfiguration)
        d.clockWithConfiguration = false
        #expect(!d.clockWithConfiguration)
        #expect(d.nextDeadline == nil)
        d.clockWithConfiguration = true
        #expect(d.clockWithConfiguration)
    }

    @Test func theSensorClockTimeIsOffUntilTurnedOnAndNothingIsPlacedBeforeAStream() {
        // C ABI 32: off by default; setting it sends nothing.
        let p = LogAndStreamProtocol()
        #expect(!p.sensorClockTime)
        #expect(p.timeline == nil)
        p.sensorClockTime = true
        #expect(p.sensorClockTime)
        #expect(p.nextDeadline == nil)
        #expect(p.timeline == nil)
        p.sensorClockTime = false
        #expect(!p.sensorClockTime)
    }

    @Test func theEventChannelAndAudioCallsAreFromReadyOnly() throws {
        let calls: [(String, (LogAndStreamProtocol) throws -> Output)] = [
            ("probe_event_channel", { try $0.probeEventChannel(monotonicMs: 1010, wallMs: 2010) }),
            ("set_event_stream", { try $0.setEventStream(true, monotonicMs: 1010, wallMs: 2010) }),
            ("read_event_channel_status", { try $0.readEventChannelStatus(monotonicMs: 1010, wallMs: 2010) }),
            ("probe_audio", { try $0.probeAudio(monotonicMs: 1010, wallMs: 2010) }),
            ("read_audio_status", { try $0.readAudioStatus(monotonicMs: 1010, wallMs: 2010) }),
        ]
        for (name, call) in calls {
            let p = LogAndStreamProtocol()
            // Neither is known until the device has been asked.
            #expect(p.eventChannel == nil && p.audio == nil)
            _ = try p.connect(monotonicMs: 1000, wallMs: 2000)
            let out = try call(p)
            #expect(out.writes.isEmpty)
            #expect(out.events.first?.message == "\(name)() not sent; called in state Connecting")
            #expect(try p.state == .connecting)
            #expect(p.eventChannel == nil && p.audio == nil)
        }
        #expect(EventType.eventStreamResult.rawValue == 30 && EventType.audioStatus.rawValue == 34)
    }

    @Test func aHostReadsTheMacAddressAfterTheHandshake() throws {
        let p = LogAndStreamProtocol()
        try handshake(p, from: "logandstream/bt_version_read.trace", until: "readbtversion")
        #expect(p.macAddress == "E747AA7D2F31")
    }

    @Test func aCalibrationOfTheWrongSizeIsNotPassedOn() {
        let p = LogAndStreamProtocol()
        #expect(throws: ShimmerLibraryError.invalidArgument("a calibration's alignment is 9 values, not 3")) {
            try p.writeCalibration(
                sensorId: 2, range: 0, offset: [0, 0, 0], sensitivity: [1, 1, 1], alignment: [1, 0, 0])
        }
    }

    @Test func aHostReadsTheConfigurationAndTheDeviceItCameFrom() throws {
        // In this trace, the handshake's configuration is then written back unchanged.
        let p = LogAndStreamProtocol()
        let written = try #require(try handshake(p, from: "logandstream/config_bytes_unchanged.trace", until: "writeconfig"))
        #expect(p.configuration.count == 384)
        #expect(p.configuration == bytes(hex: written))
        #expect(p.deviceIdentity?.description == "hardware 10, firmware 3 v1.01.016, expansion board SR48-8-1")
        #expect(p.samplingRate == 51.2)
        #expect(p.channelIndex("Timestamp", format: .raw) != nil)
        #expect(p.channelIndex("No such channel") == nil)
    }
}

/// The calls of C ABI 34: the host views of a configuration.
@Suite struct HostViewTests {
    @Test func theHostViewsAnswerForTheGsrBoard() throws {
        let p = LogAndStreamProtocol()
        try handshake(p, from: "logandstream/config_host_views_gsr.trace", until: "sensorunavailable")
        let c = try #require(p.editConfiguration())
        #expect(c.sensorUnavailable("ecg")?.contains("GSR+ (SR48)") == true)
        #expect(c.sensorUnavailable("gsr") == nil)
        #expect(c.exgModes.isEmpty && c.exgMode == -1)
        #expect(throws: ShimmerLibraryError.self) { try c.setExgMode(0) }
        #expect(try c.setExgMode(-1).isEmpty)
        let gyro = try #require(c.rateRows.first { $0.sensor == "gyro" })
        #expect(gyro.hz == 60.0 && gyro.covers)
        #expect(c.settingGate("tcxo")?.contains("firmware clears") == true)
        #expect(c.settingGate("gyro_range") == nil)
    }
}

/// The event channel and audio recording (C ABI 22), against the devices the traces script: what
/// the traces replay as values, read here into the binding's own types.
@Suite struct EventChannelAndAudioTests {
    @Test func aProbeAnsweredBringsByte232sSettingsAndItsFirmwaresChecks() throws {
        let p = LogAndStreamProtocol()
        try handshake(p, from: "logandstream/event_channel_probe_answered.trace", until: "eventchannel")
        #expect(p.eventChannel == nil && p.audio == nil)
        let before = try #require(p.editConfiguration())
        let keysBefore: [String] = before.settings.map(\.key)
        #expect(!keysBefore.contains("button_mode"))

        // The probe is SET_FEATURE with the event stream off; the device acknowledges it.
        #expect(try p.probeEventChannel(monotonicMs: 3487, wallMs: 1_790_960_002_487).writes
            == [Data([0xB7, 0x03, 0x00])])
        let out = try p.receive(Data([0xFF, 0xF4]), monotonicMs: 3507, wallMs: 1_790_960_002_507)
        #expect(out.events.first?.type == .eventStreamResult)
        let result: EventStreamResult = try #require(out.events.first?.eventStream)
        let acknowledged = EventStreamResult(
            complete: true, enabled: false,
            message: "event stream off: acknowledged; the firmware has the event channel")
        #expect(result == acknowledged)
        #expect(p.eventChannel == true && p.audio == nil)

        // The configuration taken again has byte 232's settings, and not byte 233's. Its button mode
        // is "As before", so the log triggers are held, not offered (settingGate).
        let config = try #require(p.editConfiguration())
        let keys: [String] = config.settings.map(\.key)
        #expect(keys.contains("button_mode") && keys.contains("ttl_input") && !keys.contains("log_triggers"))
        #expect(config.settingGate("log_triggers")?.contains("As before") == true)
        #expect(!keys.contains("audio_mode") && !keys.contains("sound_level"))

        // The device's own configuration needs no correcting twice.
        try config.applyFirmwareRules(of: p)
        #expect(try config.applyFirmwareRules(of: p) == 0)
        // Every press recorded and an undock start: a press cannot start logging, so the firmware
        // holds Start Logging On Button Press off, and the check does it first.
        try config.set("button_mode", to: 5)
        try config.set("log_triggers", to: 1)
        try config.set("button_start", to: 1)
        #expect(try config.applyFirmwareRules(of: p) == 1)
        #expect(try config.get("button_start") == 0)
        #expect(try config.get("button_mode") == 5)
        #expect(try config.applyFirmwareRules(of: p) == 0)
    }

    @Test func theEventChannelsRecordsAndStatusAreReadIntoTheirFields() throws {
        let p = LogAndStreamProtocol()
        let idle = try replay("logandstream/event_channel_records_while_idle.trace", into: p)
        // An opt-in acknowledged says the firmware has the event channel, as a probe does.
        #expect(p.eventChannel == true)
        let results: [EventStreamResult] = idle.compactMap { $0.eventStream }
        #expect(results.count == 1 && results[0].complete && results[0].enabled)
        let records: [EventRecord] = idle.compactMap { $0.eventRecord }
        // The inputs' state at the opt-in, then each edge, numbered from it.
        let expected: [EventRecord] = [
            EventRecord(kind: 2, flags: 0, seq: 0, ticks: 1000, channel: 255, state: 0, dropped: 0, message: "Initial state"),
            EventRecord(kind: 1, flags: 0, seq: 1, ticks: 5000, channel: 0, state: 1, dropped: 0, message: "Button pressed"),
            EventRecord(kind: 1, flags: 0, seq: 2, ticks: 6000, channel: 0, state: 0, dropped: 0, message: "Button released"),
            EventRecord(kind: 1, flags: 0, seq: 3, ticks: 7000, channel: 0, state: 1, dropped: 0, message: "Button pressed"),
        ]
        #expect(records == expected)

        let statusRead = try replay("logandstream/event_channel_status_read.trace", into: LogAndStreamProtocol())
        let status: [EventChannelStatus] = statusRead.compactMap { $0.eventChannelStatus }
        let summary: String =
            "inputs 0x03, streaming, TTL armed, state 0x01, next seq 4, 0 dropped this session, 2 lost on the link"
        let expectedStatus = EventChannelStatus(
            inputsEnabled: 3, streaming: true, fileOpen: false, fileError: false, ttlArmed: true,
            ttlThrottled: false, state: 1, nextSeq: 4, sessionDropped: 0, linkLost: 2, message: summary)
        #expect(status == [expectedStatus])
        // Before the probe the status is not sent, and a DISCARDED says so.
        let discarded: [String?] = statusRead.filter { $0.type == .discarded }.map(\.message)
        let notSent: String = "read_event_channel_status() not sent; "
            + "the device has not said whether it has the event channel (probe_event_channel)"
        #expect(discarded == [notSent])

        // A probe refused: the firmware has none.
        let refused = LogAndStreamProtocol()
        let nack: [EventStreamResult] = try replay("logandstream/event_channel_probe_refused.trace", into: refused)
            .compactMap { $0.eventStream }
        let refusal = EventStreamResult(
            complete: false, enabled: false,
            message: "event stream off: refused (NACK); the firmware has no event channel")
        #expect(nack == [refusal])
        #expect(refused.eventChannel == false)
    }

    @Test func theAudioProbeAndTheRecordersStatusAreReadIntoTheirFields() throws {
        let p = LogAndStreamProtocol()
        let events = try replay("logandstream/audio_status_read.trace", into: p)
        #expect(p.audio == true && p.eventChannel == nil)
        let support: [AudioSupport] = events.compactMap { $0.audioSupport }
        let answered = AudioSupport(
            supported: true, message: "audio recording: answered GET_AUDIO_STATUS; the firmware records audio")
        #expect(support == [answered])
        let status: [AudioStatus] = events.compactMap { $0.audioStatus }
        let summary: String = "mode 2, Recording, fault: The card fell behind; silence was written, 240 s, "
            + "65536 silence samples, 140 escape drains, 0 write errors, 270 ADF errors (266 saturation), "
            + "59 chunks, 3 skipped"
        let recording = AudioStatus(
            version: 1, mode: 2, state: 2, fault: 4, seconds: 240, silenceSamples: 65536, escapeDrains: 140,
            writeErrors: 0, adfErrors: 270, adfSaturation: 266, fingerprintChunks: 59,
            fingerprintChunksSkipped: 3, message: summary)
        #expect(status == [recording])

        // Silence for a second says no, and leaves the link READY.
        let silent = LogAndStreamProtocol()
        let no: [AudioSupport] = try replay("logandstream/audio_probe_unanswered.trace", into: silent).compactMap { $0.audioSupport }
        #expect(no.count == 1 && no[0].supported == false)
        #expect(silent.audio == false)
        #expect(try silent.state == .ready)

        // A probe the link's loss ended did not finish: neither yes nor no.
        let lost = LogAndStreamProtocol()
        let unfinished: [AudioSupport] = try replay("logandstream/audio_probe_link_lost.trace", into: lost)
            .compactMap { $0.audioSupport }
        let notFinished = AudioSupport(supported: nil, message: "audio recording: not finished; the link was lost")
        #expect(unfinished == [notFinished])
        #expect(lost.audio == nil)
    }

    @Test func theStatusCarriesTheAudioRecorder() throws {
        let pushed: [DeviceStatus] = try replay("logandstream/audio_status_pushed_with_its_bits.trace", into: LogAndStreamProtocol())
            .compactMap { $0.status }
        // The handshake's, one pushed with audio recording set, one pushed with audio fault and USB
        // set, and one read with neither.
        #expect(pushed.map(\.audioRecording) == [false, true, false, false])
        #expect(pushed.map(\.audioFault) == [false, false, true, false])
        #expect(pushed.map(\.usbPluggedIn) == [false, false, true, false])
        #expect(pushed.map(\.sdLogging) == [false, true, false, false])

        // A Shimmer3 sends one status byte: the firmware does not say.
        let shimmer3: [DeviceStatus] = try replay("logandstream/status_read_shimmer3.trace", into: LogAndStreamProtocol())
            .compactMap { $0.status }
        #expect(shimmer3.count == 2)
        #expect(shimmer3.allSatisfy { $0.audioRecording == nil && $0.audioFault == nil && $0.usbPluggedIn == nil })
    }
}

/// The files written beside a data file (C ABI 22): their kinds and paths, and their records.
@Suite struct CompanionFileTests {
    @Test func theKindsOfFileWrittenBesideADataFile() {
        let kinds: [SdCompanionKind] = [
            SdCompanionKind(index: 0, name: "events", extensions: []),
            SdCompanionKind(index: 1, name: "audio", extensions: [".WAV", ".AFP"]),
        ]
        #expect(SdCompanionKind.all == kinds)
    }

    @Test func aDataPathAndItsCompanionsEitherWay() {
        // The paths need no device: a protocol before any link gives them.
        let p = LogAndStreamProtocol()
        let file = "data/T_1/S-000/001"
        #expect(p.sdCompanionPath(file, kind: 0) == "events/T_1/S-000/001")
        #expect(p.sdCompanionPath(file, kind: 1, fileExtension: 0) == "audio/T_1/S-000/001.WAV")
        #expect(p.sdCompanionPath(file, kind: 1, fileExtension: 1) == "audio/T_1/S-000/001.AFP")
        #expect(p.sdCompanionPath("data/T_1/S-000", kind: 0) == "events/T_1/S-000")
        #expect(p.sdCompanionPath("data/T_1/S-000", kind: 1) == "audio/T_1/S-000")
        // An extension the kind has not, a kind there is not, a path outside data/.
        #expect(p.sdCompanionPath(file, kind: 0, fileExtension: 0) == nil)
        #expect(p.sdCompanionPath(file, kind: 1, fileExtension: 2) == nil)
        #expect(p.sdCompanionPath(file, kind: 2) == nil)
        #expect(p.sdCompanionPath(file, kind: -1) == nil)
        #expect(p.sdCompanionPath("events/T_1/S-000/001", kind: 0) == nil)

        #expect(p.sdDataPath(forCompanion: "audio/T_1/S-000/001.AFP") == file)
        #expect(p.sdDataPath(forCompanion: "AUDIO/T_1/S-000/001.afp") == file)
        #expect(p.sdDataPath(forCompanion: "events/T_1/S-000/001") == file)
        #expect(p.sdDataPath(forCompanion: "audio/T_1/S-000") == "data/T_1/S-000")
        #expect(p.sdDataPath(forCompanion: file) == nil)
    }

    @Test func aFileThatDoesNotReadIsRefusedWithWhy() {
        #expect(throws: ShimmerLibraryError.refused("too short to be an event file")) {
            _ = try FileRecords.parseEventFile(Data())
        }
        #expect(throws: ShimmerLibraryError.refused("an audio WAV's header is 512 bytes; got 2")) {
            _ = try FileRecords.parseAudioWavHeader(Data([0x52, 0x49]))
        }
        #expect(throws: ShimmerLibraryError.refused("too short to be a fingerprint file")) {
            _ = try FileRecords.parseAudioFingerprintFile(Data())
        }
    }

    @Test func anEventFilesHeaderAndItsRecords() throws {
        // A header (SEVT, version 1, a 64-byte header, 16-byte records, a Shimmer3R) and one
        // record, the file's last.
        var file = Data([0x53, 0x45, 0x56, 0x54, 0x01, 0x40, 0x10, 0x0A]) + Data(count: 72)
        file[64] = 3
        file[65] = 0x80
        file[76] = 0xFF
        let events = try FileRecords.parseEventFile(file)
        #expect(events.records.count == 2)
        #expect(events.header.number("header_length") == 64 && events.header.number("record_length") == 16)
        #expect(events.header.number("hardware_version") == 10 && events.header.number("complete") == 1)
        let last = events.records[1]
        #expect(last.number("kind") == 3 && last.number("flags") == 0x80 && last.number("channel") == 255)
        #expect(last.text("describe") == "End of file")
        // A number is not text, nor text a number, and a field the record has not is not there.
        #expect(last.number("describe") == nil && last.text("kind") == nil && last.number("no_such_field") == nil)
    }

    @Test func aWavCutShortHasItsSampleCountFromTheFilesLength() throws {
        // The trace's WAV that was cut short, which it reads with the file's length: 1000 samples
        // and a byte over.
        let calls: [[String]] = try lines(of: "logandstream/file_records_audio_wav_headers.trace")
            .filter { $0.hasPrefix("call\taudiowav\t") }
            .map { $0.split(separator: "\t", omittingEmptySubsequences: false).map(String.init) }
        let cutShort = try #require(calls.first { $0[2] == "2513" })
        let wavHeader = bytes(hex: cutShort[3])
        #expect(wavHeader.count == 512)
        let alone = try FileRecords.parseAudioWavHeader(wavHeader)
        #expect(alone.records.count == 1)
        #expect(alone.header.number("closed") == 0 && alone.header.number("samples") == nil)
        #expect(alone.header.text("mac") == "CF9B9E3615BC" && alone.header.number("mode") == 3)
        let withLength = try FileRecords.parseAudioWavHeader(wavHeader, fileLength: 2513)
        #expect(withLength.header.number("samples") == 1000)
        // Exactly its header: no samples.
        #expect(try FileRecords.parseAudioWavHeader(wavHeader, fileLength: 512).header.number("samples") == 0)
    }

    @Test func aFingerprintFilesChunksAndLandmarks() throws {
        let line = try #require(try lines(of: "logandstream/file_records_audio_fingerprint_files.trace")
            .first { $0.hasPrefix("call\taudiofingerprint\t") })
        let file = try FileRecords.parseAudioFingerprintFile(bytes(hex: String(line.split(separator: "\t")[2])))
        #expect(file.header.number("chunks") == 2 && file.header.number("chunks_skipped") == 1)
        #expect(file.header.number("last_chunk_truncated") == 0)
        let kinds: [String?] = file.records.dropFirst().map { $0.text("kind") }
        #expect(kinds == ["CHUNK", "LANDMARK", "LANDMARK", "CHUNK", "LANDMARK"])
        #expect(file.records[1].number("start_ticks") == 100_000 && file.records[1].number("records") == 2)
        #expect(file.records[2].number("hash") == 336_592_899)
    }
}

/// The configuration editor, on the configuration the config_bytes_unchanged trace's handshake
/// leaves (a Shimmer3R GSR+, LogAndStream v1.01.016, at 51.2 Hz with GSR off).
@Suite struct ConfigurationTests {
    let p = LogAndStreamProtocol()
    let held: Data
    let config: Configuration

    init() throws {
        held = bytes(hex: try #require(try handshake(p, from: "logandstream/config_bytes_unchanged.trace", until: "writeconfig")))
        config = try #require(p.editConfiguration())
    }

    @Test func aConnectedDevicesConfigurationIsTheBytesItHolds() {
        #expect(config.bytes == held)
        #expect(config.samplingRate == 51.2)
        #expect(config.problems.isEmpty)
    }

    @Test func aRangeSetReadsBack() throws {
        let gsrRange = try #require(config.settings.first { $0.key == "gsr_range" })
        #expect(gsrRange.label == "GSR Range")
        #expect(!gsrRange.isText)
        #expect(gsrRange.readOnly == nil)
        // The Java driver's labels, with the ohm sign (U+2126).
        #expect(gsrRange.options.map(\.value) == [0, 1, 2, 3, 4])
        #expect(gsrRange.options.map(\.label) == [
            "8k\u{2126} to 63k\u{2126}", "63k\u{2126} to 220k\u{2126}", "220k\u{2126} to 680k\u{2126}",
            "680k\u{2126} to 4.7M\u{2126}", "Auto Range",
        ])
        #expect(try config.get("gsr_range") == 4)
        try config.set("gsr_range", to: 1)
        #expect(try config.get("gsr_range") == 1)
        #expect(config.bytes != held)
        #expect(config.bytes.count == 384)
    }

    @Test func aRefusedChangeSaysWhyAndChangesNothing() throws {
        #expect {
            try config.set("no_such_setting", to: 1)
        } throws: { error in
            guard case ShimmerLibraryError.refused(let why) = error else { return false }
            return !why.isEmpty
        }
        #expect(throws: ShimmerLibraryError.self) { try config.sensorEnabled("no_such_sensor") }
        #expect(config.bytes == held)
    }

    @Test func aSensorTurnedOnFollowsTheDriversRules() throws {
        #expect(config.sensors.contains("gsr"))
        #expect(try !config.sensorEnabled("gsr"))
        try config.setSensorEnabled("gsr", true)
        #expect(try config.sensorEnabled("gsr"))
        #expect(config.bytes != held)
    }

    @Test func bytesReadSomeOtherWayAreEditedTheSame() throws {
        let identity = try #require(p.deviceIdentity)
        let copy = try Configuration(held, device: identity)
        #expect(copy.bytes == held)
        #expect(copy.samplingRate == 51.2)
        #expect(throws: ShimmerLibraryError.self) { try Configuration(Data([1, 2, 3]), device: identity) }
    }

    @Test func bytes232And233sSettingsComeInWhereTheHostSaysTheFirmwareHasThem() throws {
        // This device was never asked, so its configuration has neither byte's settings; nor have
        // the same bytes read some other way, until the host says so.
        let wanted: [String] = ["button_mode", "log_triggers", "ttl_input", "audio_mode", "sound_level"]
        let listed = { (c: Configuration) -> [String] in c.settings.map(\.key).filter { wanted.contains($0) } }
        let identity = try #require(p.deviceIdentity)
        let other = try Configuration(held, device: identity)
        let both: [Configuration] = [config, other]
        for c in both {
            let plain = c.settings.count
            #expect(listed(c).isEmpty)
            try c.setEventChannel(true)
            // The handshake's button mode is "As before": the log triggers are held, not offered.
            #expect(listed(c) == ["button_mode", "ttl_input"])
            try c.setAudio(true)
            #expect(listed(c) == ["button_mode", "ttl_input", "audio_mode", "sound_level"])
            #expect(c.settings.count == plain + 4, "and nothing else changed")
            try c.setEventChannel(false)
            try c.setAudio(false)
            #expect(listed(c).isEmpty && c.settings.count == plain)
            #expect(c.bytes == held)
        }
    }

    @Test func aProtocolThatHasReadNoDeviceMakesOnlyTheTcxosCheck() throws {
        let fresh = LogAndStreamProtocol()
        #expect(try config.applyFirmwareRules(of: fresh) == 0)
        #expect(config.bytes == held)
        // The TCXO setting (byte 218, bit 4) is cleared, always.
        var changed = held
        changed[218] |= 0x10
        let identity = try #require(p.deviceIdentity)
        let tcxo = try Configuration(changed, device: identity)
        #expect(try tcxo.applyFirmwareRules(of: fresh) == 1)
        #expect(tcxo.bytes == held)
    }

    @Test func aHostAsksWhatTheDeviceDoesWithBytes232And233AndItsDefaultNames() throws {
        // C ABI 45: the board's inputs, on this device's board and on a Shimmer3R's SR48-6-0;
        // byte 232's behaviour as the firmware reads it, with Start Logging On Button Press; the
        // sound level read back; the default names a host shows as placeholders; and blank bytes.
        let identity = try #require(p.deviceIdentity)
        #expect(config.boardSupport == BoardSupport(recordsPresses: true, ttlInput: true))
        var sr48 = identity
        sr48.hardwareVersion = 10
        (sr48.expansionBoardId, sr48.expansionBoardRevision, sr48.expansionBoardSpecial) = (48, 6, 0)
        #expect(try Configuration(held, device: sr48).boardSupport == BoardSupport(recordsPresses: false, ttlInput: false))

        let cases: [(UInt8, Bool, ButtonLogModeBehaviour)] = [
            (0x00, false, ButtonLogModeBehaviour(undockStartsLogging: true)),  // legacy: byte 217 decides
            (0x00, true, ButtonLogModeBehaviour(pressTogglesLogging: true)),
            (0x01, false, ButtonLogModeBehaviour(buttonDisabled: true)),
            (0x02, false, ButtonLogModeBehaviour(pressTogglesLogging: true)),
            (0x0B, false, ButtonLogModeBehaviour(pressTogglesLogging: true, doublePress: true, undockStartsLogging: true)),
            (0x05, false, ButtonLogModeBehaviour(recordsPresses: true)),
            (0x12, false, ButtonLogModeBehaviour(pressTogglesLogging: true, loggingDisabled: true)),
        ]
        for (raw, buttonStart, holds) in cases {
            var bytes = held
            bytes[232] = raw
            bytes[217] = buttonStart ? bytes[217] | 0x20 : bytes[217] & ~0x20
            let e = try Configuration(bytes, device: identity)
            #expect(e.buttonLogModeBehaviour == nil, "without the event channel")
            try e.setEventChannel(true)
            #expect(e.buttonLogModeBehaviour == holds, "\(raw), button start \(buttonStart)")
        }

        #expect(try Configuration.soundLevelSupportedByReadback(written: 0x11, readBack: 0x11) == true)
        #expect(try Configuration.soundLevelSupportedByReadback(written: 0x11, readBack: 0x01) == false)
        #expect(try Configuration.soundLevelSupportedByReadback(written: 0x01, readBack: 0x11) == nil)
        #expect(throws: ShimmerLibraryError.self) { try Configuration.soundLevelSupportedByReadback(written: 256, readBack: 0) }

        let deviceName = String(format: "Shimmer_%02X%02X", Int(held[228]), Int(held[229]))
        #expect(try config.defaultText("device_name") == deviceName)
        #expect(try config.defaultText("trial_name") == "DefaultTrial")
        #expect(throws: ShimmerLibraryError.self) { try config.defaultText("gsr_range") }
        try config.setText("device_name", to: "")
        #expect(try config.getText("device_name") == deviceName)

        #expect(!config.isBlank)
        var erased = held
        erased.replaceSubrange(0..<6, with: [UInt8](repeating: 0xFF, count: 6))
        #expect(try Configuration(erased, device: identity).isBlank)
    }

    @Test func theAudioModesThatKeepRawAudioRecordSpeech() {
        // Modes 2 and 3, by the value's bits 0-1, whatever else the byte holds; not a value that
        // is no byte.
        let values: [Int] = [0, 1, 2, 3, 0xFE, 0xFD, 255, 256, -1]
        let speech: [Bool] = values.map { Configuration.audioModeRecordsSpeech($0) }
        #expect(speech == [false, false, true, true, true, false, true, false, false])
    }
}

/// The button mode in two parts (C ABI 23): what the button mode trace replays as codes, read here
/// into the binding's own types; and a value that is not a byte, which no trace holds.
@Suite struct ButtonModeTests {
    @Test func aModeSplitsIntoItsPartsAndJoinsWhereTheFirmwareHasAModeForThem() throws {
        #expect(try Configuration.splitButtonMode(4) == ButtonModeParts(recordsPresses: true, logging: .doublePress))
        #expect(try Configuration.splitButtonMode(0x86) == ButtonModeParts(recordsPresses: false, logging: .asBefore))
        #expect(Configuration.joinButtonMode(recordsPresses: true, logging: .doublePress) == .doubleRecorded)
        #expect(Configuration.joinButtonMode(recordsPresses: true, logging: .singlePress) == nil)
        #expect(ButtonLogging.allCases.filter { Configuration.canRecordPressesWith($0) } == [ButtonLogging.none, .doublePress])
        // A single press moves to a double press, to record presses with.
        #expect(try Configuration.withPressRecording(2, userButtonEnable: false) == 4)
        let options = Configuration.buttonLoggingOptions()
        #expect(options.map(\.logging) == ButtonLogging.allCases)
        #expect(options.map(\.label) == ["As before (Start Logging On Button Press decides)", "No", "Single press", "Double press"])
    }

    @Test func aValueThatIsNotAByteIsAnArgumentError() {
        #expect(throws: ShimmerLibraryError.invalidArgument("256 is not a byte, as a value of configuration byte 232 is")) {
            _ = try Configuration.splitButtonMode(256)
        }
        #expect(throws: ShimmerLibraryError.invalidArgument("-1 is not a byte, as a value of configuration byte 232 is")) {
            _ = try Configuration.withPressRecording(-1, userButtonEnable: true)
        }
    }
}

/// SdDataFile as a host uses it: a whole recording read from a file, and a file it does not read.
/// The values themselves are the core's, checked against Consensys by its own tests and replayed
/// here by the traces.
@Suite struct SdDataFileTests {
    let sd = repository.appendingPathComponent("tests/data/sd")

    @Test func aWholeRecordingIsReadInChunks() throws {
        let f = SdDataFile()
        let file = try Data(contentsOf: sd.appendingPathComponent("shimmer3_imu_gsr_bmp280_15min.bin"))
        var samples = 0
        var ticks: Int?
        var first: Double?
        for start in stride(from: 0, to: file.count, by: 1 << 16) {
            for e in try f.receive(file.subdata(in: start..<min(start + (1 << 16), file.count))) {
                if e.type == .initialised {
                    #expect(e.message?.hasPrefix("Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.005, 102.4 Hz") == true)
                    ticks = f.channelIndex("Timestamp", format: .raw)
                } else if e.type == .sample {
                    if first == nil {
                        first = e.values[try #require(ticks)]
                    }
                    samples += 1
                }
            }
        }
        #expect(try f.finish().isEmpty)
        #expect(samples == 93994)
        #expect(f.records == 93994)
        #expect(f.droppedRecords == 0)
        #expect(f.samplingRate == 102.4)
        // Its clock was never set: no real-time channel.
        #expect(f.channelIndex("RealTime") == nil)
        // The first record on its own counter time (DEV-1095): 1814 ticks before the header's.
        let headerTicks: Double = 1_422_600
        #expect(first == headerTicks - 1814)
    }

    @Test func aFileLoggedWithSdSyncThrowsAndPointsToConsensys() throws {
        var data = try Data(contentsOf: sd.appendingPathComponent("shimmer3_gsr_ppg.bin"))
        data[16] |= 0x04  // SDH_TIME_SYNC
        let f = SdDataFile()
        #expect {
            _ = try f.receive(data)
        } throws: { error in
            guard let error = error as? SdDataFileError else { return false }
            return error.message.contains("SD sync") && error.message.contains("import it with Consensys")
                && error.eventsBefore.isEmpty
        }
        #expect(try f.receive(data).isEmpty, "nothing more is read after the error")
        #expect(f.channels.isEmpty)
    }

    @Test func anSdHeadersButtonLogModeAndAudioMode() throws {
        // The header's bytes 225 and 226, from a file's reader and from a session's: nil before the
        // header is read, and byte 226 only from a Shimmer3R. Both files are from firmware before
        // the fields, which leaves 0xFF.
        let files: [(String, Bool)] = [("shimmer3r_bmp390_gsr.bin", true), ("shimmer3_gsr_ppg.bin", false)]
        for (name, shimmer3r) in files {
            let data = try Data(contentsOf: sd.appendingPathComponent(name))
            let f = SdDataFile()
            let s = SdSession()
            #expect(f.buttonLogMode == nil && f.audioMode == nil)
            #expect(s.buttonLogMode == nil && s.audioMode == nil)
            _ = try f.receive(data)
            _ = try s.startFile("000")
            _ = try s.receive(data)
            let audioMode: Int? = shimmer3r ? Int(data[226]) : nil
            #expect(f.buttonLogMode == Int(data[225]) && f.buttonLogMode == 255)
            #expect(f.audioMode == audioMode)
            #expect(s.buttonLogMode == 255 && s.audioMode == audioMode)
            #expect(shimmer3r ? audioMode == 255 : audioMode == nil)
        }
    }
}

@Suite struct SdSessionTests {
    @Test func theFilesAreChosenByNumberAndAnyOtherNameIsRefused() throws {
        #expect(try SdSession.chooseFiles(["1000", "999", "Calib.ini"]) == ["999", "1000"])
        #expect(throws: ShimmerLibraryError.refused("file 0 is given twice, as \"0\" and \"000\"")) {
            try SdSession.chooseFiles(["000", "0"])
        }
        #expect(throws: ShimmerLibraryError.refused(
            "no data file: a session's files are named by their numbers, 000, 001, ...")) {
            try SdSession.chooseFiles([])
        }
        #expect(throws: ShimmerLibraryError.self) { try SdSession.chooseFiles(["00\n1"]) }
    }

    @Test func aRefusedFileIsAnErrorEventAndTheSessionGoesOn() throws {
        let s = SdSession()
        var events: [Event] = []
        for line in try lines(of: "logandstream/sd_session_a_file_refused.trace") {
            let call = line.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
            guard call[0] == "call" else { continue }
            switch call[1] {
            case "startfile": events += try s.startFile(call[2])
            case "receive": events += try s.receive(bytes(hex: call[2]))
            case "finishfile": events += try s.finishFile()
            case "finish": events += try s.finish()
            default: Issue.record("unexpected call \(call[1])")
            }
        }
        #expect(events.filter { $0.type == .error }.map(\.message)
            == ["file 001 refused: its trial ID (2) is not the first file's (1)"])
        #expect(events.filter { $0.type == .sample }.count == 4)
        #expect(s.samplingRate == 51.2)
        #expect(s.records == 4)
    }
}

@Suite struct FactoryTestReportTests {
    @Test func theFactoryTestResultsReportIsReadTestByTest() throws {
        let line = try #require(try lines(of: "logandstream/factory_test_everything_fail.trace")
            .first { $0.hasPrefix("event\tfactorytest\t") })
        let text = try #require(String(data: bytes(hex: String(line.split(separator: "\t")[3])), encoding: .utf8))
        let report = FactoryTestReport.parse(text)
        #expect(report.verdict == "FAIL")
        #expect(report.fields.text("board") == "SHIMMER3R")
        #expect(report.fields.number("failure_mask") == 0x0080_1040)
        #expect(report.fields.number("failure_mask_meant") == 0x0080_1000)
        #expect(report.failed == [
            FactoryTestReport.FailedTest(number: 13, test: "SD_CARD"),
            FactoryTestReport.FailedTest(number: 24, test: "I2C4"),
        ])
        let vref = try #require(report.tests.first { $0.test == "VREF" })
        #expect(vref.number == 7 && vref.verdict == "PASS" && vref.fields.number("vref_mv") == 3002)
    }

    @Test func textThatIsNoReportReadsAsOneNotStarted() {
        let report = FactoryTestReport.parse("hello")
        #expect(report.fields.number("started") == 0)
        #expect(report.tests.isEmpty && report.failed.isEmpty && report.verdict == nil)
    }
}

@Suite struct VerisenseFactoryTestReportTests {
    @Test func aVerisensesReportReadsIntoTheSameShape() throws {
        let line = try #require(try lines(of: "verisense/factory_report_verisense_sr68_9_0.trace")
            .first { $0.hasPrefix("call\tverisenseparse\t") })
        let text = try #require(String(data: bytes(hex: String(line.split(separator: "\t")[2])), encoding: .utf8))
        let report = FactoryTestReport.parseVerisense(text)
        #expect(report.fields.text("board") == "VERISENSE")
        #expect(report.fields.number("failure_mask") == 0x840)
        #expect(report.failed == [
            FactoryTestReport.FailedTest(number: 7, test: "BATTERY_VOLTAGE"),
            FactoryTestReport.FailedTest(number: 12, test: "PULSE_OXIMETER"),
        ])
        #expect(FactoryTestReport.parseVerisense("hello").fields.text("unread") == "hello")
    }
}

@Suite struct VerisenseSessionTests {
    @Test func aCallOutOfPlaceFailsTheSession() throws {
        let s = VerisenseSession()
        #expect(try s.state == .disconnected)
        #expect(s.production == nil && s.operational == nil && s.nextDeadline == nil)
        let out = try s.startStreaming(monotonicMs: 1000)
        #expect(out.writes.isEmpty)
        let error = try #require(out.events.first { $0.type == .error })
        #expect(error.verisenseCause == .refused)
        #expect(error.message == "start_streaming() called in state Disconnected")
        #expect(try s.state == .failed)
    }

    @Test func theBootstrapAsksForTheProductionConfigurationFirst() throws {
        let s = VerisenseSession()
        let out = try s.connect(monotonicMs: 1000)
        #expect(out.writes == [VerisenseWrite(bytes: Data([0x13, 0, 0]), withResponse: false)])
        #expect(out.events.map(\.state) == [.connecting])
        #expect(s.nextDeadline == 4000)
    }

    @Test func aTimeoutIsRetriedAndARefusalIsNot() throws {
        let r = VerisenseConnectRetry()
        try r.begin()
        #expect(try r.failed(.timeout) == .again(retry: 1, reason: "request-timeout"))
        #expect(try r.failed(.refused) == .giveUp)
        #expect(try r.failed(nil) == .giveUp)
        try r.cancel()
        #expect(try r.failed(.linkLost) == .cancelled)
    }

    @Test func anOperationsNumbersOutOfRangeAreArgumentErrorsThatLeaveTheSessionAsItWas() throws {
        let s = VerisenseSession()
        #expect(throws: ShimmerLibraryError.invalidArgument("led_test's arguments 256 and 0 are out of their range")) {
            _ = try s.debugCommand(.ledTest, arg0: 256)
        }
        for (arg0, arg1) in [(65536, 0), (0, 65536), (-1, 0)] {
            #expect(throws: ShimmerLibraryError.self) {
                _ = try s.debugCommand(.icPowerConsumptionTest, arg0: arg0, arg1: arg1)
            }
        }
        for (major, minor, version, suite) in [(256, 9, 0, 0), (68, 256, 0, 0), (68, 9, 65536, 0), (68, 9, 0, 256)] {
            #expect(throws: ShimmerLibraryError.self) {
                _ = try s.runFactoryTestReport(
                    hardwareMajor: major, hardwareMinor: minor, hardwareInternal: version, suite: suite)
            }
        }
        #expect(try s.state == .disconnected)
        #expect(s.nextDeadline == nil)
        // Before the bootstrap an operation is out of place: the session fails, as for any call.
        let out = try s.readCalibration(monotonicMs: 1000)
        #expect(out.events.first { $0.type == .error }?.verisenseCause == .refused)
        #expect(try s.state == .failed)
    }

    @Test func theConstantsAreTheFirmwaresAndTheLibrarys() {
        #expect(VerisenseSession.payloadCrcCheckMost == 4)
        #expect(VerisenseSession.reportQuietMs == 120_000)
        #expect(VerisenseSession.reportQuietMinMs == 1000)
        #expect(VerisenseDebugCommand.ledTest.name == "led_test" && VerisenseDebugCommand.ledTest.rawValue == 0x0D)
        #expect(VerisensePpgLedTestFailure.ppgComms.name == "ppg-comms")
        #expect(VerisenseOperation.allCases.map(\.name) == [
            "read_calibration", "write_calibration", "start_ppg_led_test", "stop_ppg_led_test", "debug_command",
            "factory_test_report", "write_production_config", "hardware_test", "enter_dfu_mode", "throughput_test",
            "upload_hub_firmware",
        ])
    }
}

@Suite struct VerisenseDfuTests {
    @Test func theButtonlessEntryWritesOnceAndIsDoneOnSuccess() throws {
        let d = VerisenseDfu.buttonless()
        #expect(d.writeSize == 0)
        let steps = try d.start(0)
        #expect(steps == [.write(id: 1, channel: .buttonless, bytes: Data([0x01]))])
        #expect(d.nextDeadline == 30_000)
        #expect(try d.cancel(1).isEmpty, "a buttonless entry has no cancel")
        let done = try d.received(Data([0x20, 0x01, 0x01]), 10)
        #expect(done == [.finished(VerisenseDfuOutcome(
            complete: true, cancelled: false, transient: false, message: "rebooting into its bootloader"))])
    }

    @Test func aPackageWithoutAnApplicationIsRefusedAtTheStart() throws {
        let d = VerisenseDfu(transport: .ble(writeSize: 244), initPacket: Data([0x01]), image: Data([0x02]))
        guard case .finished(let o) = try d.start(0).last else {
            Issue.record("not finished")
            return
        }
        #expect(!o.complete && !o.transient)
    }

    @Test func attemptsAreMadeOnlyAfterAFailureWorthOne() {
        let a = VerisenseDfuAttempts(stage: .transfer)
        #expect(a.total == 3 && a.attempt == 1)
        let retry = a.failed(VerisenseDfuOutcome(complete: false, cancelled: false, transient: true))
        #expect(retry?.attempt == 2 && retry?.delayMs == 2000)
        #expect(retry?.status == "Reconnecting to bootloader (attempt 2 of 3)...")
        #expect(a.failed(VerisenseDfuOutcome(complete: false, cancelled: false, transient: false)) == nil)
    }

    @Test func aNackOfDfuModeOverUsbSendsTheUpdateOverBle() throws {
        #expect(VerisenseDfu.usbDfuRefused(header: 0x76))
        #expect(!VerisenseDfu.usbDfuRefused(header: 0x46))
        #expect(try VerisenseMessages().request(.writeDfuMode) == Data([0x26, 0, 0]))
    }
}

@Suite struct VerisenseCalibrationTests {
    let board = VerisenseBoard(hardwareMajor: 68, hardwareMinor: 9, firmwareMajor: 2, firmwareMinor: 0, firmwareInternal: 4)

    @Test func aSeedReadsBackAsTheBytesItWrites() throws {
        let seed = try VerisenseCalibration(seedFor: board)
        #expect(seed.blocks.count == 14)
        #expect(seed.bytes.count == 1020)
        #expect(seed.header.board == board)
        let again = try VerisenseCalibration(seed.bytes)
        #expect(again.bytes == seed.bytes && again.blocks == seed.blocks)
        #expect(seed.imu(sensorId: VerisenseCalibration.lsm6dsvAccel, range: 0)?.bias == [0, 0, 0])
        #expect(seed.imu(sensorId: VerisenseCalibration.lis2mdlMag, range: 1) == nil)
    }

    @Test func aBlobWhoseLengthsDoNotAddUpIsRefused() {
        #expect(throws: ShimmerLibraryError.refused("a calibration blob is at least 12 bytes; this is 4")) {
            _ = try VerisenseCalibration(Data([0, 0, 0, 0]))
        }
    }

    @Test func theBoardsSensorsAndTheFirmwareWithTheBlob() {
        #expect(VerisenseCalibration.sensors(hardwareMajor: 68, hardwareMinor: 9) == [37, 38, 39, 42])
        #expect(VerisenseCalibration.sensors(hardwareMajor: 61, hardwareMinor: 4) == [39, 40, 41])
        #expect(VerisenseCalibration.firmwareHasBlob(major: 2, minor: 0, internal: 4))
        #expect(!VerisenseCalibration.firmwareHasBlob(major: 2, minor: 0, internal: 3))
        #expect(VerisenseCalibration.crc(Data("123456789".utf8)) == 0x29B1)
    }
}

/// A Shimmer3's and Shimmer3R's calibrations apart from a device (C ABI 46): a calibration dump
/// read and built, an inertial sensor's 21-byte record read and written, and each sensor's defaults.
@Suite struct CalibrationCodecTests {
    let identity: [Double] = [1, 0, 0, 0, 1, 0, 0, 0, 1]
    let kionix = CalibrationValues(offset: [2047, 2047, 2047], sensitivity: [83, 83, 83], alignment: [0, -1, 0, -1, 0, 0, 0, 0, -1])

    @Test func aTwoRecordDumpGoesRoundUnchanged() throws {
        let record = try CalibrationCodecs.record(kionix)
        #expect(record == Data([7, 0xFF, 7, 0xFF, 7, 0xFF, 0, 83, 0, 83, 0, 83, 0, 0x9C, 0, 0x9C, 0, 0, 0, 0, 0x9C]))
        let version = CalibrationDumpVersion(hardwareVersion: 10, firmwareIdentifier: 3, firmwareMajor: 1, firmwareMinor: 0, firmwareInternal: 22)
        let records = [
            CalibrationDumpRecord(sensorId: 0x0100, range: 0, time: Data(count: 8), data: record),
            CalibrationDumpRecord(sensorId: 0x0200, range: 2, time: Data([1, 2, 3, 4, 5, 6, 7, 8]), data: record),
        ]
        let dump = try CalibrationCodecs.dumpBytes(version: version, records: records)
        let parsed = try CalibrationCodecs.parseDump(dump)
        #expect(parsed.statedLength == dump.count - 2)
        #expect(parsed.version == version && parsed.records == records)
        #expect(try CalibrationCodecs.dumpBytes(version: parsed.version, records: parsed.records) == dump)
        #expect(CalibrationCodecs.parseRecord(parsed.records[1].data) == kionix)
    }

    @Test func anAllZeroDumpHoldsNoRecordsAndARecordCutShortIsDropped() throws {
        #expect(try CalibrationCodecs.parseDump(Data(count: 64)).records.isEmpty)
        let one = try CalibrationCodecs.dumpBytes(
            version: CalibrationDumpVersion(hardwareVersion: 3, firmwareIdentifier: 2, firmwareMajor: 0, firmwareMinor: 11, firmwareInternal: 5),
            records: [CalibrationDumpRecord(sensorId: 1, range: 0, time: Data(count: 8), data: try CalibrationCodecs.record(kionix))])
        let cut = try CalibrationCodecs.parseDump(one.prefix(one.count - 5))
        #expect(cut.records.isEmpty && cut.version.hardwareVersion == 3)
    }

    @Test func whatADumpCannotHoldIsRefused() {
        let version = CalibrationDumpVersion(hardwareVersion: 10, firmwareIdentifier: 3, firmwareMajor: 1, firmwareMinor: 0, firmwareInternal: 22)
        for bad in [
            CalibrationDumpRecord(sensorId: 37, range: 0, time: Data(count: 7), data: Data(count: 21)),
            CalibrationDumpRecord(sensorId: 37, range: 0, time: Data(count: 8), data: Data(count: 256)),
        ] {
            #expect(throws: ShimmerLibraryError.self) { _ = try CalibrationCodecs.dumpBytes(version: version, records: [bad]) }
        }
        var tooBig = version
        tooBig.firmwareMinor = 256
        #expect(throws: ShimmerLibraryError.self) { _ = try CalibrationCodecs.dumpBytes(version: tooBig, records: []) }
    }

    @Test func aRecordReadsBigEndianWithTheAlignmentInHundredths() {
        let record = Data([0x00, 0x64, 0x00, 0xC8, 0xFF, 0xCE, 0x03, 0xE8, 0x03, 0xE8, 0x03, 0xE8, 100, 0, 0, 0, 100, 0, 0, 0, 100])
        #expect(CalibrationCodecs.parseRecord(record) == CalibrationValues(offset: [100, 200, -50], sensitivity: [1000, 1000, 1000], alignment: identity))
        let gyro = Data([0, 0, 0, 0, 0, 0, 0x33, 0x2C, 0x33, 0x2C, 0x33, 0x2C, 100, 0, 0, 0, 100, 0, 0, 0, 100])
        #expect(CalibrationCodecs.parseRecord(gyro, sensitivityScale: 100)?.sensitivity == [131, 131, 131])
        #expect(CalibrationCodecs.parseRecord(Data(repeating: 0xFF, count: 21)) == nil)
        #expect(CalibrationCodecs.parseRecord(Data(count: 21)) == nil)
        #expect(CalibrationCodecs.parseRecord(Data(repeating: 0x11, count: 20)) == nil)
        #expect(CalibrationCodecs.parseRecord(record, sensitivityScale: 0) == nil)
    }

    @Test func aRecordWrittenTruncatesOffsetsAndKeepsAGyrosHundredths() throws {
        let v = CalibrationValues(offset: [2047, -5, 100], sensitivity: [83, 84, 85], alignment: [0, -1, 0, -1, 0, 0, 0, 0, -1])
        #expect(CalibrationCodecs.parseRecord(try CalibrationCodecs.record(v)) == v)
        let truncated = try CalibrationCodecs.record(CalibrationValues(offset: [2.9, -2.9, 100.4], sensitivity: [1, 1, 1], alignment: identity))
        #expect(CalibrationCodecs.parseRecord(truncated)?.offset == [2, -2, 100])
        let scaled = try CalibrationCodecs.record(
            CalibrationValues(offset: [0, 0, 0], sensitivity: [131, 65.5, 32.8], alignment: identity), sensitivityScale: 100)
        #expect(CalibrationCodecs.parseRecord(scaled, sensitivityScale: 100)?.sensitivity == [131, 65.5, 32.8])
        #expect(throws: ShimmerLibraryError.self) { _ = try CalibrationCodecs.record(kionix, sensitivityScale: 0) }
    }

    func sensitivity(_ imu: Imu, _ sensorId: Int, _ range: Int) -> Double? {
        CalibrationCodecs.defaultCalibration(imu: imu, sensorId: sensorId, range: range)?.values.sensitivity[0]
    }

    @Test func eachSensorsDefaultsByImuSensorAndRange() throws {
        #expect((0..<4).map { sensitivity(.shimmer3, 31, $0) } == [1631, 815, 408, 135])
        #expect([0, 2, 3, 1].map { sensitivity(.shimmer3NewImu, 31, $0) } == [1671, 836, 418, 209])
        #expect(sensitivity(.shimmer3R, 37, 0) == 1672)
        #expect(sensitivity(.shimmer3R, 38, 5) == 7)
        let gyro = try #require(CalibrationCodecs.defaults(imu: .shimmer3R, sensorId: 38))
        #expect(gyro.unit == "deg/s" && gyro.sensitivityScale == 100 && gyro.defaultRange == 0)
        #expect(gyro.ranges == [0, 1, 2, 3, 4, 5])
        #expect((0..<4).map { sensitivity(.shimmer3R, 41, $0) } == [6842, 3421, 2281, 1711])
        #expect(CalibrationCodecs.defaultCalibration(imu: .shimmer3R, sensorId: 40, range: 0)?.values.offset == [10, 10, 10])
        #expect(CalibrationCodecs.defaultCalibration(imu: .shimmer3R, sensorId: 39, range: 0)?.unit == "m/(s^2)")
    }

    @Test func aShimmer3sLsm303dlhcMagFallsBackToRange1AndASensorTheImuLacksHasNoDefaults() throws {
        let mag = try #require(CalibrationCodecs.defaultCalibration(imu: .shimmer3, sensorId: 32, range: 0))
        #expect(mag.range == 1 && mag.values.sensitivity == [1100, 1100, 980] && mag.unit == "local_flux")
        #expect(CalibrationCodecs.defaults(imu: .shimmer3, sensorId: 32)?.defaultRange == 1)
        #expect(CalibrationCodecs.defaultCalibration(imu: .shimmer3, sensorId: 40, range: 0) == nil)
        #expect(CalibrationCodecs.defaults(imu: .shimmer3, sensorId: 41) == nil)
    }
}

/// A host's Verisense utilities (C ABI 23): what the vectors do not cover, a refusal's message the
/// library's and a number out of its field's range the binding's argument error.
@Suite struct VerisenseUtilitiesTests {
    @Test func aRefusalSaysTheLibrarysReason() {
        #expect(throws: ShimmerLibraryError.refused("the ID \"2107150\" is not a Verisense ID: at least 8 hex digits")) {
            _ = try VerisenseUtilities.pairingPin("2107150")
        }
        #expect(throws: ShimmerLibraryError.refused("a duplicate's index is 2 or more, not 1")) {
            _ = try VerisenseUtilities.applyDuplicateSuffix("a.csv", duplicateIndex: 1)
        }
    }

    @Test func aNumberOutOfItsFieldsRangeIsAnArgumentError() {
        #expect(throws: ShimmerLibraryError.invalidArgument("a first payload index is 0 to 65535, not 65536")) {
            _ = try VerisenseUtilities.uploadBinaryFileName(uploadTimeMs: 0, firstPayloadIndex: 65536)
        }
        #expect(throws: ShimmerLibraryError.invalidArgument("a calibration's CRC is 0 to 65535, not -1")) {
            _ = try VerisenseUtilities.calibrationFileName(readTimeMs: 0, calibrationCrc: -1)
        }
        #expect(throws: ShimmerLibraryError.self) { _ = try VerisenseUtilities.firmwareVersionText(major: 256, minor: 0, internal: 0) }
        #expect(throws: ShimmerLibraryError.self) { _ = try VerisenseUtilities.firmwareVersionText(major: 0, minor: 0, internal: 65536) }
        #expect(throws: ShimmerLibraryError.self) {
            _ = try VerisenseUtilities.chargerStatusText(hardwareMajor: 68, hardwareMinor: 9, hardwareInternal: 0, statusValue: 256)
        }
        #expect(throws: ShimmerLibraryError.self) {
            _ = try VerisenseUtilities.chargerStatusText(hardwareMajor: 68, hardwareMinor: 9, hardwareInternal: 65536, statusValue: 2)
        }
        #expect(throws: ShimmerLibraryError.self) { _ = try VerisenseUtilities.applyDuplicateSuffix("a.csv", duplicateIndex: -2) }
    }

    @Test func theNamesAlreadyThereAreEachTheirOwn() throws {
        #expect(try VerisenseUtilities.nextAvailableDuplicateFileName("a.csv", existing: ["a.csv"]) == "a (2).csv")
        #expect(try VerisenseUtilities.nextAvailableDuplicateFileName("a.csv", existing: []) == "a.csv")
        #expect(throws: ShimmerLibraryError.invalidArgument("\"a.csv\0b\" holds a NUL, which no file name does")) {
            _ = try VerisenseUtilities.nextAvailableDuplicateFileName("a.csv", existing: ["a.csv\0b"])
        }
    }

    @Test func anAdvertisedNameSplitsAndIsBuiltAgain() {
        let name = VerisenseUtilities.parseAdvertisedName("My-Trial-00-21071503ABCD")
        #expect(name == VerisenseAdvertisedName(prefix: "My-Trial", passkeyId: "00", uniqueId: "21071503ABCD"))
        #expect(VerisenseUtilities.parseAdvertisedName("Verisense-2107150342A9") == nil)
        #expect(VerisenseUtilities.buildAdvertisedName(prefix: "My-Trial", passkeyId: "00", uniqueId: "21071503ABCD")
            == "My-Trial-00-21071503ABCD")
        #expect(VerisenseUtilities.defaultPasskeyForId("01") == "123456")
        #expect(VerisenseUtilities.defaultPasskeyForId("00") == nil)
    }
}
