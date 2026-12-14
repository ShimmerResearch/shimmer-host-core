import Foundation

/// A run of configuration bytes the firmware rewrites itself on a write (C ABI 34):
/// `LogAndStreamProtocol.configRewrittenRanges`. A read-back that differs from what was written only
/// there is no fault.
public struct RewrittenRange: Equatable, Sendable {
    /// The first byte's offset in the configuration.
    public var start: Int
    public var length: Int
    /// The bits of each byte that are the firmware's: 0xFF the whole byte.
    public var mask: Int

    public init(start: Int, length: Int, mask: Int) {
        self.start = start
        self.length = length
        self.mask = mask
    }
}

/// One ExG mode a device has (C ABI 34): `Configuration.exgModes`.
public struct ExgMode: Equatable, Sendable {
    /// What a picker shows.
    public var label: String
    /// The sensor key that turns the mode on.
    public var sensor: String

    public init(label: String, sensor: String) {
        self.label = label
        self.sensor = sensor
    }
}

/// One enabled sensor's own rate against the sampling rate (C ABI 34): `Configuration.rateRows`.
public struct RateRow: Equatable, Sendable {
    public var sensor: String
    public var hz: Double
    /// The sensor takes a sample at least as often as the stream's.
    public var covers: Bool

    public init(sensor: String, hz: Double, covers: Bool) {
        self.sensor = sensor
        self.hz = hz
        self.covers = covers
    }
}

/// What a read by address read (C ABI 21): `LogAndStreamProtocol.memoryRead`.
public struct MemoryRead: Equatable, Sendable {
    /// GET_INFOMEM (0x8E) for the configuration memory, GET_DAUGHTER_CARD_MEM (0x69) for the
    /// expansion board's.
    public var command: Int
    /// The first byte's offset, as the call gave it.
    public var offset: Int
    public var bytes: Data
}

public enum State: Int32, Sendable {
    case disconnected = 0
    case connecting = 1
    case ready = 2
    case starting = 3
    case streaming = 4
    case stopping = 5
    case failed = 6
    /// The data-rate test is running (`LogAndStreamProtocol.startDataRateTest`).
    case testing = 7
    /// A configuration is being written and read back (`LogAndStreamProtocol.setSamplingRate`).
    case configuring = 8
    /// The factory test is running (`LogAndStreamProtocol.startFactoryTest`).
    case factoryTesting = 9
    /// An SD file is downloading (`LogAndStreamProtocol.sdDownload`).
    case transferring = 10
}

public enum EventType: Int32, Sendable {
    /// The state changed; see `Event.state`.
    case stateChanged = 1
    /// The handshake finished: the device is configured and ready to stream; or an SD data file's
    /// header was read. The channels are known from now on. See `Event.message`.
    case initialised = 2
    /// One decoded data packet, or SD data file record; see `Event.values` and `Event.packet`.
    case sample = 3
    /// The protocol failed, for instance a command timed out; see `Event.message`.
    case error = 4
    /// Bytes were dropped, or something was ignored, for information; see `Event.message`.
    case discarded = 5
    /// The host reported that the link to the device was lost; see `Event.message` for why.
    case linkLost = 6
    /// The data-rate test so far, every 250 ms while it measures; see `Event.dataRate`.
    case dataRateProgress = 7
    /// How the data-rate test ended; every test ends with exactly one. See `Event.dataRate`, and
    /// `Event.message` for the figures or why it ended early.
    case dataRateResult = 8
    /// How a configuration write ended; every write ends with exactly one. `Event.values`:
    /// complete (1 if every change was written, else 0) and the sampling rate afterwards (Hz);
    /// `Event.message`: what was written, or why not.
    case configurationResult = 9
    /// The battery, from every reply to GET_VBATT: the handshake's, one a minute after, and
    /// `LogAndStreamProtocol.readBattery`'s. See `Event.battery`, and `Event.message`.
    case battery = 10
    /// The device's status, from every reply to GET_STATUS (one whenever a READY link has been
    /// quiet for 5 s, and `LogAndStreamProtocol.readStatus`'s), and whenever the device pushes it
    /// unasked (a dock, the button). See `Event.status`, and `Event.message`.
    case status = 11
    /// The device's clock, from the reply to `LogAndStreamProtocol.readRealTimeClock`; see
    /// `Event.realTimeClockMs`.
    case realTimeClock = 12
    /// How `LogAndStreamProtocol.startLogging` or `stopLogging` ended; each ends with exactly one.
    /// `Event.values`: complete (1 if the device acknowledged the command, else 0) and start (1 for
    /// a start, 0 for a stop); `Event.message`: what happened. An acknowledged start does not say
    /// the device logs: its STATUS does.
    case loggingResult = 13
    /// How `LogAndStreamProtocol.startFactoryTest` ended, and the device's report; each test ends
    /// with exactly one. `Event.values`: complete (1 if the report's TEST END line came, else 0),
    /// the outcome (`FactoryTestOutcome`), the suite, the verdict of the report's Overall Result
    /// line (`FactoryTestVerdict`; none for the LED suites) and the failure mask that line prints,
    /// raw (0 if none); `Event.message`: the report, from its TEST START line, as far as it came.
    case factoryTestResult = 14
    /// The factory test's report as it comes (C ABI 27): `Event.message` is the next part the
    /// protocol collected (the TEST START line whole, then the text as it arrives, without bytes
    /// that are not text). Joined in order, the parts are the FACTORY_TEST_RESULT's report, which
    /// follows them.
    case factoryTestReportText = 42
    /// How `LogAndStreamProtocol.readBluetoothModuleVersion`, `toggleLed` or `updateSdLogConfig`
    /// ended; each ends with exactly one. `Event.values`: complete (1 if the device answered, else
    /// 0) and the command's opcode (0xA1, 0x06 or 0x9C); `Event.message`: the Bluetooth module's
    /// version text for a version read that is complete, otherwise what happened, or why not.
    case commandResult = 15
    /// How an SD card call ended (`LogAndStreamProtocol.sdFreeSpace`, `sdListDirectory`,
    /// `sdFileInfo`, `sdDelete` or `sdDownload`); each ends with exactly one. See `Event.sd`, and
    /// `Event.message` for what happened, or why not.
    case sdResult = 16
    /// A download's verified bytes, in order: `Event.sdOffset` and `Event.packet`.
    case sdData = 17
    /// How `LogAndStreamProtocol.readNames`, `writeNames` or `restoreStockNames` ended; each ends
    /// with exactly one. See `Event.names`, and `Event.message` for what was read, or why not.
    case namesResult = 18
    /// The bytes `DockProtocol.readExpansionBoardMemory` read, just before its DOCK_RESULT:
    /// `Event.memoryOffset` and `Event.packet`.
    case expansionBoardMemory = 19
    /// How a `DockProtocol` request ended; see `Event.dock`.
    case dockResult = 20
    /// Which of a base's slots hold a Shimmer, from `SmartDockProtocol.connect` and
    /// `readOccupancy`, and when the base sends them unasked; see `Event.occupancy`.
    case occupancy = 21
    /// The slot a base routes to the Shimmer's UART, or none; see `Event.activeSlot`.
    case activeSlot = 22
    /// The base restarted, and routes no slot.
    case baseRestarted = 23
    /// How a `SmartDockProtocol` request ended; see `Event.base`.
    case baseResult = 24
    /// A `VerisenseSession`'s bootstrap read both configurations: see `VerisenseSession.production`
    /// and `VerisenseSession.operational`.
    case verisenseReady = 25
    /// How a `VerisenseSession` request ended; see `Event.verisenseResult`.
    case verisenseResult = 26
    /// A Verisense's stream payload, as the device sent it: `Event.packet`.
    case verisenseStream = 27
    /// A data response the logged data's transfer took: `Event.verisenseSyncIndex` and `Event.packet`.
    case verisenseSyncData = 28
    /// How the logged data's transfer ended; see `Event.verisenseSyncResult`.
    case verisenseSyncResult = 29
    /// How `LogAndStreamProtocol.probeEventChannel` or `setEventStream` ended (C ABI 22); each ends
    /// with exactly one. See `Event.eventStream`, and `Event.message` for what happened.
    case eventStreamResult = 30
    /// One record of the event channel, on a link that has opted in
    /// (`LogAndStreamProtocol.setEventStream`): the inputs' state at the opt-in, then every button
    /// and TTL edge and every loss. See `Event.eventRecord`, and `Event.message` for what it says.
    case eventRecord = 31
    /// The event channel's status, from the reply to
    /// `LogAndStreamProtocol.readEventChannelStatus`; see `Event.eventChannelStatus`, and
    /// `Event.message` for its summary.
    case eventChannelStatus = 32
    /// Whether the firmware records audio, as `LogAndStreamProtocol.probeAudio` found; each probe
    /// ends with exactly one. See `Event.audioSupport`, and `Event.message` for what happened.
    case audioSupport = 33
    /// The audio recorder's status, from the reply to `LogAndStreamProtocol.readAudioStatus`; see
    /// `Event.audioStatus`, and `Event.message` for its summary.
    case audioStatus = 34
    /// The calibration blob `VerisenseSession.readCalibration` read (C ABI 23), before the read's
    /// result; see `Event.verisenseCalibration`.
    case verisenseCalibration = 35
    /// The MAX86xxx PPG LED test did not pass (C ABI 23), before the test's result; see
    /// `Event.ppgLedTestFailed`.
    case verisensePpgLedTestFailed = 36
    /// An answered debug command's reply (C ABI 23), before its result; see
    /// `Event.verisenseDebugReply`.
    case verisenseDebugReply = 37
    /// The bank indexes whose payload fails its CRC, after the payload CRC check's reply (C ABI
    /// 23); see `Event.payloadCrcErrors`.
    case verisensePayloadCrcErrors = 38
    /// The factory test report's text as it came, the next part of it (C ABI 23): `Event.message`.
    case verisenseFactoryTestReportText = 39
    /// The factory test report's end (C ABI 23), before the run's result; see
    /// `Event.verisenseFactoryTestReport`.
    case verisenseFactoryTestReport = 40
    /// How a `VerisenseSession` operation ended (C ABI 23); each ends with exactly one, the state
    /// left as it was. See `Event.verisenseOperationResult`.
    case verisenseOperationResult = 41
    /// A Span's radio settings, as it read them (C ABI 41); see `Event.spanSettings`.
    case spanSettings = 43
    /// A Span's spectrum scan; see `Event.spectrum`.
    case spectrum = 44
    /// A node's reading; see `Event.nodeData` and `Event.frame`.
    case nodeData = 45
    /// A node's status; see `Event.nodeStatus` and `Event.frame`.
    case nodeStatus = 46
    /// Any other radio frame addressed to the Span; see `Event.frame`.
    case radioFrame = 47
    /// The Span restarted, and said so.
    case powerOnReset = 48
    /// How a `SpanProtocol` request ended; see `Event.span`.
    case spanResult = 49
}

/// How a factory test ended: FACTORY_TEST_RESULT's second value.
public enum FactoryTestOutcome: Int, Sendable {
    /// The report's TEST END line came.
    case complete = 0
    /// The device refused the test (a NACK): it does not run it while it is sensing.
    case refused = 1
    /// No ACK within 2 s: the command did not land.
    case unanswered = 2
    /// The report did not finish in time, or the protocol failed first.
    case incomplete = 3
    case linkLost = 4
}

/// The report's Overall Result line: FACTORY_TEST_RESULT's fourth value.
public enum FactoryTestVerdict: Int, Sendable {
    /// No such line: the LED suites print none, nor does a report cut short.
    case none = 0
    case pass = 1
    case fail = 2
}

public enum Format: Int32, Sendable {
    /// Calibrated: the Java driver's CAL.
    case calibrated = 0
    /// As the device sent it: the Java driver's UNCAL.
    case raw = 1
}

/// One column of every sample: a channel in one format, with its units. Names and units are the
/// Java driver's, and the columns come in its order: each channel calibrated, then raw.
public struct Channel: Equatable, Sendable {
    public var name: String
    public var format: Format
    public var units: String
}

/// How a factory test ended, and the report the device printed: FACTORY_TEST_RESULT's.
public struct FactoryTestResult: Equatable, Sendable {
    /// Whether the report's TEST END line came.
    public var complete: Bool
    public var outcome: FactoryTestOutcome
    /// 0 everything, 1 the LEDs, 2 the chips, 3 the LEDs in the device's operating states.
    public var suite: Int
    /// The report's Overall Result line; none for the LED suites.
    public var verdict: FactoryTestVerdict
    /// The mask that line prints with FAIL (a bit per test, bit n-1 for test n), raw; 0 if none.
    public var failureMask: UInt32
    /// The report, from its TEST START line, as far as it came.
    public var report: String

    /// From the event's five values, in the C ABI's order, and its text.
    init(_ v: [Double], report: String) {
        self.init(
            complete: v[0] != 0, outcome: FactoryTestOutcome(rawValue: integer(v[1])) ?? .incomplete, suite: integer(v[2]),
            verdict: FactoryTestVerdict(rawValue: integer(v[3])) ?? .none, failureMask: UInt32(clamping: integer(v[4])),
            report: report)
    }

    public init(
        complete: Bool, outcome: FactoryTestOutcome, suite: Int, verdict: FactoryTestVerdict, failureMask: UInt32,
        report: String
    ) {
        self.complete = complete
        self.outcome = outcome
        self.suite = suite
        self.verdict = verdict
        self.failureMask = failureMask
        self.report = report
    }
}

/// What the firmware's data-rate test measured, so far or in the end.
public struct DataRate: Equatable, Sendable {
    /// Bytes received from the device's start ACK to the end of the test, whole packets or not.
    public var bytes: Int
    /// Over how long, on the monotonic clock.
    public var elapsedMs: Int
    /// Kibibytes per second (bytes / 1024 per second).
    public var kibPerSecond: Double
    /// Whole test packets among those bytes.
    public var packets: Int
    /// Packets missing between them, by their counters.
    public var missingPackets: Int
    /// Bytes not in a whole test packet: a lost byte makes the rest of its packet unusable.
    public var droppedBytes: Int
    /// In a result, whether the test measured for its whole duration and the device then stopped;
    /// if not, the event's `message` says why. Always false in progress.
    public var complete: Bool

    /// From the event's seven values, in the C ABI's order.
    init(_ v: [Double]) {
        self.init(
            bytes: integer(v[0]), elapsedMs: integer(v[1]), kibPerSecond: v[2], packets: integer(v[3]),
            missingPackets: integer(v[4]), droppedBytes: integer(v[5]), complete: v[6] != 0)
    }

    public init(
        bytes: Int, elapsedMs: Int, kibPerSecond: Double, packets: Int, missingPackets: Int,
        droppedBytes: Int, complete: Bool
    ) {
        self.bytes = bytes
        self.elapsedMs = elapsedMs
        self.kibPerSecond = kibPerSecond
        self.packets = packets
        self.missingPackets = missingPackets
        self.droppedBytes = droppedBytes
        self.complete = complete
    }
}

/// The battery, as the Java driver's ShimmerBattStatusDetails reads GET_VBATT's reply.
public struct Battery: Equatable, Sendable {
    public var volts: Double
    /// The charge in percent; -1 if the reading is not a battery's (above 4.5 V).
    public var percent: Double
    /// The charger's status byte: 0xC0 suspended, 0x40 fully charged, 0x80 charging, 0x00 bad
    /// battery.
    public var chargerStatus: Int

    /// From the event's three values, in the C ABI's order.
    init(_ v: [Double]) {
        self.init(volts: v[0], percent: v[1], chargerStatus: integer(v[2]))
    }

    public init(volts: Double, percent: Double, chargerStatus: Int) {
        self.volts = volts
        self.percent = percent
        self.chargerStatus = chargerStatus
    }
}

/// The device's status bytes, as the Java driver's parseStatusByte reads them.
public struct DeviceStatus: Equatable, Sendable {
    public var docked: Bool
    public var sensing: Bool
    public var rtcSet: Bool
    public var sdLogging: Bool
    public var streaming: Bool
    public var sdPresent: Bool
    public var sdError: Bool
    public var redLedOn: Bool
    /// nil when the firmware does not say: only a Shimmer3R from LogAndStream v1.00.024 does.
    public var usbPluggedIn: Bool?
    /// Whether the device is recording audio (C ABI 22), which it pushes whenever it changes; nil
    /// when the firmware does not send the status byte that holds it, as `usbPluggedIn`. Firmware
    /// that does not record audio sends false, so false is the device's word only where
    /// `LogAndStreamProtocol.audio` is true.
    public var audioRecording: Bool?
    /// Whether the audio recorder has faulted (C ABI 22); nil as `audioRecording` is. It stays set
    /// after logging stops, until the next session starts. `Event.message` names neither.
    public var audioFault: Bool?

    /// From the event's eleven values (nine before C ABI 22), in the C ABI's order.
    init(_ v: [Double]) {
        docked = v[0] != 0
        sensing = v[1] != 0
        rtcSet = v[2] != 0
        sdLogging = v[3] != 0
        streaming = v[4] != 0
        sdPresent = v[5] != 0
        sdError = v[6] != 0
        redLedOn = v[7] != 0
        usbPluggedIn = v[8] < 0 ? nil : v[8] != 0
        audioRecording = v.count > 9 && v[9] >= 0 ? v[9] != 0 : nil
        audioFault = v.count > 10 && v[10] >= 0 ? v[10] != 0 : nil
    }
}

/// How an event channel probe, opt-in or opt-out ended (C ABI 22): EVENT_STREAM_RESULT's,
/// `Event.eventStream`.
public struct EventStreamResult: Equatable, Sendable {
    /// Whether the device acknowledged the command. For a probe, whether the firmware has the event
    /// channel.
    public var complete: Bool
    /// What was asked: true for an opt-in, false for an opt-out and for the probe.
    public var enabled: Bool
    /// What happened.
    public var message: String

    /// From the event's two values, in the C ABI's order, and its text.
    init(_ v: [Double], message: String) {
        self.init(complete: v[0] != 0, enabled: v[1] != 0, message: message)
    }

    public init(complete: Bool, enabled: Bool, message: String) {
        self.complete = complete
        self.enabled = enabled
        self.message = message
    }
}

/// One record of the event channel (C ABI 22): EVENT_RECORD's, `Event.eventRecord`. An event
/// file's records hold the same, under the same names (`FileRecords.parseEventFile(_:)`).
public struct EventRecord: Equatable, Sendable {
    /// 1 an edge, 2 the inputs' state, 3 a heartbeat, 4 edges lost.
    public var kind: Int
    /// Bit 0 a time latched by hardware, bit 1 an edge put back by the debounce, bit 2 read late,
    /// bit 7 the last record of a file.
    public var flags: Int
    /// The link's own sequence number, from 0 at the opt-in: a gap is records the link lost.
    public var seq: Int
    /// When, on the device's RTC, 32768 ticks a second. A record can come after packets sampled
    /// later than its edge: order by this.
    public var ticks: Int
    /// 0 the button, 1 the TTL input, 255 none.
    public var channel: Int
    /// Every input's state after it: bit 0 the button held, bit 1 the TTL input high.
    public var state: Int
    /// The edges dropped since the opt-in.
    public var dropped: Int
    /// What it is: "Button pressed", "TTL low", "Initial state".
    public var message: String

    /// From the event's seven values, in the C ABI's order, and its text.
    init(_ v: [Double], message: String) {
        self.init(
            kind: integer(v[0]), flags: integer(v[1]), seq: integer(v[2]), ticks: integer(v[3]),
            channel: integer(v[4]), state: integer(v[5]), dropped: integer(v[6]), message: message)
    }

    public init(
        kind: Int, flags: Int, seq: Int, ticks: Int, channel: Int, state: Int, dropped: Int, message: String
    ) {
        self.kind = kind
        self.flags = flags
        self.seq = seq
        self.ticks = ticks
        self.channel = channel
        self.state = state
        self.dropped = dropped
        self.message = message
    }
}

/// The event channel's status (C ABI 22): EVENT_CHANNEL_STATUS's, `Event.eventChannelStatus`.
public struct EventChannelStatus: Equatable, Sendable {
    /// The inputs the configuration enables: bit 0 the button, bit 1 the TTL input.
    public var inputsEnabled: Int
    /// Records are being sent to this link.
    public var streaming: Bool
    /// An event file is open.
    public var fileOpen: Bool
    /// The event file was stopped by an error.
    public var fileError: Bool
    /// The TTL input is armed.
    public var ttlArmed: Bool
    /// The TTL input was switched off after a flood.
    public var ttlThrottled: Bool
    /// Each input's state now: bit 0 the button held, bit 1 the TTL input high.
    public var state: Int
    /// The link's next sequence number.
    public var nextSeq: Int
    /// The edges dropped this session.
    public var sessionDropped: Int
    /// The records the link lost.
    public var linkLost: Int
    /// Its summary.
    public var message: String

    /// From the event's ten values, in the C ABI's order, and its text.
    init(_ v: [Double], message: String) {
        self.init(
            inputsEnabled: integer(v[0]), streaming: v[1] != 0, fileOpen: v[2] != 0, fileError: v[3] != 0,
            ttlArmed: v[4] != 0, ttlThrottled: v[5] != 0, state: integer(v[6]), nextSeq: integer(v[7]),
            sessionDropped: integer(v[8]), linkLost: integer(v[9]), message: message)
    }

    public init(
        inputsEnabled: Int, streaming: Bool, fileOpen: Bool, fileError: Bool, ttlArmed: Bool, ttlThrottled: Bool,
        state: Int, nextSeq: Int, sessionDropped: Int, linkLost: Int, message: String
    ) {
        self.inputsEnabled = inputsEnabled
        self.streaming = streaming
        self.fileOpen = fileOpen
        self.fileError = fileError
        self.ttlArmed = ttlArmed
        self.ttlThrottled = ttlThrottled
        self.state = state
        self.nextSeq = nextSeq
        self.sessionDropped = sessionDropped
        self.linkLost = linkLost
        self.message = message
    }
}

/// Whether the firmware records audio, as a probe found (C ABI 22): AUDIO_SUPPORT's,
/// `Event.audioSupport`.
public struct AudioSupport: Equatable, Sendable {
    /// Whether it does; nil if the probe could not finish (the link lost, the protocol failed).
    public var supported: Bool?
    /// What happened.
    public var message: String

    /// From the event's one value and its text.
    init(_ v: [Double], message: String) {
        let supported: Bool? = v[0] < 0 ? nil : v[0] != 0
        self.init(supported: supported, message: message)
    }

    public init(supported: Bool?, message: String) {
        self.supported = supported
        self.message = message
    }
}

/// The audio recorder's status (C ABI 22): AUDIO_STATUS's, `Event.audioStatus`.
public struct AudioStatus: Equatable, Sendable {
    /// The payload's version (1).
    public var version: Int
    /// The mode configured: 0 off, 1 the fingerprint, 2 the fingerprint and raw audio, 3 raw audio.
    public var mode: Int
    /// 0 off, 1 starting, 2 recording, 3 stopped, 4 stopped by a fault.
    public var state: Int
    /// The session's first fault: 0 none, 1 a file could not be made, 2 the microphone would not
    /// start, 3 a write failed, 4 the card fell behind and silence was written, 5 the fingerprint
    /// fell behind and skipped chunks.
    public var fault: Int
    /// The seconds recorded.
    public var seconds: Int
    /// The samples written as silence.
    public var silenceSamples: Int
    public var escapeDrains: Int
    public var writeErrors: Int
    public var adfErrors: Int
    /// The ADF errors that were saturation.
    public var adfSaturation: Int
    public var fingerprintChunks: Int
    /// The fingerprint chunks skipped.
    public var fingerprintChunksSkipped: Int
    /// Its summary.
    public var message: String

    /// From the event's twelve values, in the C ABI's order, and its text.
    init(_ v: [Double], message: String) {
        self.init(
            version: integer(v[0]), mode: integer(v[1]), state: integer(v[2]), fault: integer(v[3]),
            seconds: integer(v[4]), silenceSamples: integer(v[5]), escapeDrains: integer(v[6]),
            writeErrors: integer(v[7]), adfErrors: integer(v[8]), adfSaturation: integer(v[9]),
            fingerprintChunks: integer(v[10]), fingerprintChunksSkipped: integer(v[11]), message: message)
    }

    public init(
        version: Int, mode: Int, state: Int, fault: Int, seconds: Int, silenceSamples: Int, escapeDrains: Int,
        writeErrors: Int, adfErrors: Int, adfSaturation: Int, fingerprintChunks: Int,
        fingerprintChunksSkipped: Int, message: String
    ) {
        self.version = version
        self.mode = mode
        self.state = state
        self.fault = fault
        self.seconds = seconds
        self.silenceSamples = silenceSamples
        self.escapeDrains = escapeDrains
        self.writeErrors = writeErrors
        self.adfErrors = adfErrors
        self.adfSaturation = adfSaturation
        self.fingerprintChunks = fingerprintChunks
        self.fingerprintChunksSkipped = fingerprintChunksSkipped
        self.message = message
    }
}

/// What the handshake read of the device: its hardware, firmware and expansion board. A host that
/// builds configuration bytes needs these to read the device's own (the Java driver's
/// configBytesParse depends on them).
public struct DeviceIdentity: Equatable, Sendable, CustomStringConvertible {
    /// The Java driver's HW_ID: 3 Shimmer3, 10 Shimmer3R.
    public var hardwareVersion: Int
    /// The Java driver's FW_ID: 3 LogAndStream.
    public var firmwareIdentifier: Int
    public var firmwareMajor: Int
    public var firmwareMinor: Int
    public var firmwareInternal: Int
    /// The board's SR number, e.g. 48 for SR48-8-1.
    public var expansionBoardId: Int
    public var expansionBoardRevision: Int
    public var expansionBoardSpecial: Int

    public var description: String {
        "hardware \(hardwareVersion), firmware \(firmwareIdentifier) "
            + String(format: "v%d.%02d.%03d", firmwareMajor, firmwareMinor, firmwareInternal)
            + ", expansion board SR\(expansionBoardId)-\(expansionBoardRevision)-\(expansionBoardSpecial)"
    }
}

public struct Event: Equatable, Sendable {
    public var type: EventType
    /// STATE_CHANGED's new state.
    public var state: State?
    /// The text of INITIALISED, ERROR, DISCARDED, LINK_LOST, DATA_RATE_RESULT,
    /// CONFIGURATION_RESULT, LOGGING_RESULT and COMMAND_RESULT, BATTERY's and STATUS's summary,
    /// FACTORY_TEST_RESULT's report, the text of EVENT_STREAM_RESULT, EVENT_RECORD,
    /// EVENT_CHANNEL_STATUS, AUDIO_SUPPORT and AUDIO_STATUS, and a Verisense's factory test report
    /// and its operations' results (C ABI 23).
    public var message: String?
    /// A SAMPLE's values, one per channel, in the order of `LogAndStreamProtocol.channels` or
    /// `SdDataFile.channels`; the other events' values as the C ABI gives them (see `dataRate`,
    /// `battery`, `status` and `realTimeClockMs`). Empty for an event that has none.
    public var values: [Double]
    /// A SAMPLE's data packet as received, without its header and checksum, or its record as the
    /// SD data file holds it; an SD_DATA's and an EXPANSION_BOARD_MEMORY's bytes; a Verisense's
    /// stream payload, data response, calibration blob or debug command's reply.
    public var packet: Data?
    /// An SD_RESULT's entries: a listing's, or a file's details' one.
    public var sdEntries: [SdEntry]

    public init(
        type: EventType, state: State? = nil, message: String? = nil, values: [Double] = [],
        packet: Data? = nil, sdEntries: [SdEntry] = []
    ) {
        self.type = type
        self.state = state
        self.message = message
        self.values = values
        self.packet = packet
        self.sdEntries = sdEntries
    }

    /// SD_RESULT's.
    public var sd: SdResult? {
        type == .sdResult && values.count >= 3
            ? SdResult(values: values, entries: sdEntries, message: message ?? "") : nil
    }

    /// NAMES_RESULT's.
    public var names: NamesResult? {
        type == .namesResult && values.count >= 3 ? NamesResult(values: values, message: message ?? "") : nil
    }

    /// EXPANSION_BOARD_MEMORY's: the host offset its bytes (`packet`) were read from.
    public var memoryOffset: UInt32? {
        type == .expansionBoardMemory ? values.first.flatMap { UInt32(exactly: $0) } : nil
    }

    /// DOCK_RESULT's.
    public var dock: DockResult? {
        type == .dockResult ? DockResult(values: values, message: message ?? "") : nil
    }

    /// OCCUPANCY's: whether each slot holds a Shimmer, slot 1 first.
    public var occupancy: [Bool]? {
        type == .occupancy ? values.map { $0 != 0 } : nil
    }

    /// ACTIVE_SLOT's: the slot routed, or nil for none (and for other events).
    public var activeSlot: ActiveSlot? {
        guard type == .activeSlot, values.count >= 2, values[0] >= 1,
            let access = SlotAccess(rawValue: Int32(values[1]))
        else { return nil }
        return ActiveSlot(slot: Int(values[0]), access: access)
    }

    /// BASE_RESULT's.
    public var base: BaseResult? {
        type == .baseResult ? BaseResult(values: values, message: message ?? "") : nil
    }

    /// SPAN_SETTINGS's (C ABI 41).
    public var spanSettings: SpanSettings? {
        type == .spanSettings ? SpanSettings(values: values) : nil
    }

    /// SPECTRUM's: one point a MHz from 2400 MHz, in dBm, nil where the Span measured none.
    public var spectrum: [Double?]? {
        type == .spectrum ? values.map { $0.isNaN ? nil : $0 } : nil
    }

    /// The radio frame of a NODE_DATA, NODE_STATUS or RADIO_FRAME, as the Span received it.
    public var frame: RadioFrame? {
        type == .nodeData || type == .nodeStatus || type == .radioFrame
            ? RadioFrame(values: values, payload: packet) : nil
    }

    /// NODE_DATA's reading.
    public var nodeData: NodeData? {
        type == .nodeData ? NodeData(values: values) : nil
    }

    /// NODE_STATUS's status.
    public var nodeStatus: NodeStatus? {
        type == .nodeStatus ? NodeStatus(values: values) : nil
    }

    /// SPAN_RESULT's; nil for codes this binding does not know.
    public var span: SpanResult? {
        type == .spanResult ? SpanResult(values: values, message: message ?? "") : nil
    }

    /// SD_DATA's: where its bytes go in the file.
    public var sdOffset: UInt64? {
        type == .sdData ? values.first.flatMap { UInt64(exactly: $0.rounded(.towardZero)) } : nil
    }

    /// DATA_RATE_PROGRESS's and DATA_RATE_RESULT's figures.
    public var dataRate: DataRate? {
        (type == .dataRateProgress || type == .dataRateResult) && values.count >= 7 ? DataRate(values) : nil
    }

    /// FACTORY_TEST_RESULT's.
    public var factoryTest: FactoryTestResult? {
        type == .factoryTestResult && values.count >= 5 ? FactoryTestResult(values, report: message ?? "") : nil
    }

    /// BATTERY's.
    public var battery: Battery? {
        type == .battery && values.count >= 3 ? Battery(values) : nil
    }

    /// STATUS's.
    public var status: DeviceStatus? {
        type == .status && values.count >= 9 ? DeviceStatus(values) : nil
    }

    /// EVENT_STREAM_RESULT's (C ABI 22).
    public var eventStream: EventStreamResult? {
        type == .eventStreamResult && values.count >= 2 ? EventStreamResult(values, message: message ?? "") : nil
    }

    /// EVENT_RECORD's (C ABI 22).
    public var eventRecord: EventRecord? {
        type == .eventRecord && values.count >= 7 ? EventRecord(values, message: message ?? "") : nil
    }

    /// EVENT_CHANNEL_STATUS's (C ABI 22).
    public var eventChannelStatus: EventChannelStatus? {
        type == .eventChannelStatus && values.count >= 10 ? EventChannelStatus(values, message: message ?? "") : nil
    }

    /// AUDIO_SUPPORT's (C ABI 22).
    public var audioSupport: AudioSupport? {
        type == .audioSupport && values.count >= 1 ? AudioSupport(values, message: message ?? "") : nil
    }

    /// AUDIO_STATUS's (C ABI 22).
    public var audioStatus: AudioStatus? {
        type == .audioStatus && values.count >= 12 ? AudioStatus(values, message: message ?? "") : nil
    }

    /// REAL_TIME_CLOCK's: the device's clock, in milliseconds since the Unix epoch, as the Java
    /// driver reads it.
    public var realTimeClockMs: Int64? {
        type == .realTimeClock ? values.first.flatMap { Int64(exactly: $0.rounded(.towardZero)) } : nil
    }
}

/// What one call produced: the bytes to write to the device, one entry per write, and the events
/// to deliver, both in order.
public struct Output: Equatable, Sendable {
    public var writes: [Data]
    public var events: [Event]

    public var isEmpty: Bool { writes.isEmpty && events.isEmpty }
}

public enum LogAndStreamError: Error, Equatable, Sendable, CustomStringConvertible {
    /// The core failed internally (SHIMMER_ERROR_INTERNAL): a bug in it. The object that threw can
    /// no longer be used.
    case internalFailure
    /// The core refused the call with this code.
    case refusedCall(Int32)
    /// A configuration change refused, with the core's reason: no such setting or sensor, a
    /// read-only setting, a value it does not take.
    case refused(String)
    /// An argument this binding cannot pass on, such as a calibration that is not 3, 3 and 9
    /// values.
    case invalidArgument(String)
    /// An event kind, or a state, this binding does not know: the library is newer than it.
    case unknownEvent(Int32)
    case unknownState(Int32)

    public var description: String {
        switch self {
        case .internalFailure:
            "the shimmer-host-core library failed internally; this object can no longer be used"
        case .refusedCall(let code): "the shimmer-host-core library refused the call (\(code))"
        case .refused(let reason): reason
        case .invalidArgument(let what): what
        case .unknownEvent(let kind): "unknown event kind \(kind) from the shimmer-host-core library"
        case .unknownState(let state): "unknown state \(state) from the shimmer-host-core library"
        }
    }
}

/// A count from the C ABI's doubles; 0 for one that is not a whole number in range.
private func integer(_ v: Double) -> Int {
    Int(exactly: v.rounded(.towardZero)) ?? 0
}
