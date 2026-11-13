// The Swift binding's own behaviour, beyond what the traces cover: as the Python binding's
// test_protocol.py, test_configuration.py and test_sd_data_file.py check it.

import Foundation
import ShimmerLogAndStream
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

@Suite struct ProtocolTests {
    @Test func theLibraryIsTheVersionThisBindingWasBuiltFor() {
        #expect(libraryVersion() == "0.1.0")
        // The ABI this binding covers: a new one needs the binding brought up to it.
        #expect(libraryAbiVersion() == 21)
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

    @Test func loggingAskedForBeforeTheHandshakeFailsTheProtocol() throws {
        let p = LogAndStreamProtocol()
        _ = try p.connect(monotonicMs: mono, wallMs: wall)
        let out = try p.stopLogging(monotonicMs: mono + 10, wallMs: wall + 10)
        #expect(out.writes.isEmpty)
        #expect(out.events.first?.type == .error)
        #expect(out.events.first?.message == "stop_logging() called in state Connecting")
        #expect(try p.state == .failed)
    }

    @Test func aFactoryTestAskedForBeforeTheHandshakeFailsTheProtocol() throws {
        let p = LogAndStreamProtocol()
        _ = try p.connect(monotonicMs: mono, wallMs: wall)
        let out = try p.startFactoryTest(suite: 2, monotonicMs: mono + 10, wallMs: wall + 10)
        #expect(out.writes.isEmpty)
        #expect(out.events.first?.type == .error)
        #expect(out.events.first?.message == "start_factory_test() called in state Connecting")
        #expect(try p.state == .failed)
    }

    @Test func aFactoryTestEndsWithItsReport() throws {
        // The chips suite after the recorded handshake: the result, its outcome and the report.
        let p = LogAndStreamProtocol()
        try handshake(p, from: "factory_test_chips_pass.trace", until: "factorytest")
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
        #expect(out.events.first?.message == "read_bluetooth_module_version() called in state Connecting")
        #expect(try p.state == .failed)
    }

    @Test func theLastSmallCommandsAreFromReadyOnly() throws {
        let calls: [(String, (LogAndStreamProtocol) throws -> Output)] = [
            ("set_crc_mode", { try $0.setCrcMode(0, monotonicMs: 1010, wallMs: 2010) }),
            ("update_calibration_dump", { try $0.updateCalibrationDump(monotonicMs: 1010, wallMs: 2010) }),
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
            #expect(out.events.first?.message == "\(name)() called in state Connecting")
            #expect(try p.state == .failed)
        }
        #expect(DockProtocol().clockSetTime == nil)
        #expect(DockRequest.enterBootloader.rawValue == 10)
    }

    @Test func aHostReadsTheMacAddressAfterTheHandshake() throws {
        let p = LogAndStreamProtocol()
        try handshake(p, from: "bt_version_read.trace", until: "readbtversion")
        #expect(p.macAddress == "E747AA7D2F31")
    }

    @Test func aCalibrationOfTheWrongSizeIsNotPassedOn() {
        let p = LogAndStreamProtocol()
        #expect(throws: LogAndStreamError.invalidArgument("a calibration's alignment is 9 values, not 3")) {
            try p.writeCalibration(
                sensorId: 2, range: 0, offset: [0, 0, 0], sensitivity: [1, 1, 1], alignment: [1, 0, 0])
        }
    }

    @Test func aHostReadsTheConfigurationAndTheDeviceItCameFrom() throws {
        // In this trace, the handshake's configuration is then written back unchanged.
        let p = LogAndStreamProtocol()
        let written = try #require(try handshake(p, from: "config_bytes_unchanged.trace", until: "writeconfig"))
        #expect(p.configuration.count == 384)
        #expect(p.configuration == bytes(hex: written))
        #expect(p.deviceIdentity?.description == "hardware 10, firmware 3 v1.01.016, expansion board SR48-8-1")
        #expect(p.samplingRate == 51.2)
        #expect(p.channelIndex("Timestamp", format: .raw) != nil)
        #expect(p.channelIndex("No such channel") == nil)
    }
}

/// The configuration editor, on the configuration the config_bytes_unchanged trace's handshake
/// leaves (a Shimmer3R GSR+, LogAndStream v1.01.016, at 51.2 Hz with GSR off).
@Suite struct ConfigurationTests {
    let p = LogAndStreamProtocol()
    let held: Data
    let config: Configuration

    init() throws {
        held = bytes(hex: try #require(try handshake(p, from: "config_bytes_unchanged.trace", until: "writeconfig")))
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
            guard case LogAndStreamError.refused(let why) = error else { return false }
            return !why.isEmpty
        }
        #expect(throws: LogAndStreamError.self) { try config.sensorEnabled("no_such_sensor") }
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
        #expect(throws: LogAndStreamError.self) { try Configuration(Data([1, 2, 3]), device: identity) }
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
}

@Suite struct SdSessionTests {
    @Test func theFilesAreChosenByNumberAndAnyOtherNameIsRefused() throws {
        #expect(try SdSession.chooseFiles(["1000", "999", "Calib.ini"]) == ["999", "1000"])
        #expect(throws: LogAndStreamError.refused("file 0 is given twice, as \"0\" and \"000\"")) {
            try SdSession.chooseFiles(["000", "0"])
        }
        #expect(throws: LogAndStreamError.refused(
            "no data file: a session's files are named by their numbers, 000, 001, ...")) {
            try SdSession.chooseFiles([])
        }
        #expect(throws: LogAndStreamError.self) { try SdSession.chooseFiles(["00\n1"]) }
    }

    @Test func aRefusedFileIsAnErrorEventAndTheSessionGoesOn() throws {
        let s = SdSession()
        var events: [Event] = []
        for line in try lines(of: "sd_session_a_file_refused.trace") {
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
        let line = try #require(try lines(of: "factory_test_everything_fail.trace")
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
        let line = try #require(try lines(of: "factory_report_verisense_sr68_9_0.trace")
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
        #expect(throws: LogAndStreamError.refused("a calibration blob is at least 12 bytes; this is 4")) {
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
