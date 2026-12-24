import Foundation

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
    case smartDockRestarted = 23
    /// How a `SmartDockProtocol` request ended; see `Event.smartDock`.
    case smartDockResult = 24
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
    /// How a `VerisenseSession` query ended (C ABI 51); each ends with exactly one, the state left as
    /// it was. See `Event.verisenseQueryResult`.
    case verisenseQueryResult = 62
    /// What `VerisenseSession.runThroughputTest` counted (C ABI 53), before the test's result; see
    /// `Event.verisenseThroughput`.
    case verisenseThroughput = 63
    /// The algorithm hub took a page of the firmware `VerisenseSession.uploadHubFirmware` sends it (C
    /// ABI 53); see `Event.verisenseHubFirmwareProgress`.
    case verisenseHubFirmwareProgress = 64
    /// The algorithm hub runs its new firmware (C ABI 53), before the upload's result; see
    /// `Event.verisenseHubFirmwareVersion`.
    case verisenseHubFirmwareVersion = 65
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

/// What a protocol gave: its type, and its values, text and bytes. The accessors here read the
/// events every family gives; each family's module adds those that read its own events' values
/// (`Event.status` and `Event.dock` in ShimmerLogAndStream, `Event.smartDock` in ShimmerSmartDock,
/// `Event.span` in ShimmerNeuroLynq, `Event.verisenseResult` in ShimmerVerisense), so they are there
/// once that module is imported.
public struct Event: Equatable, Sendable {
    public var type: EventType
    /// STATE_CHANGED's new state.
    public var state: State?
    /// The text of INITIALISED, ERROR, DISCARDED, LINK_LOST, DATA_RATE_RESULT,
    /// CONFIGURATION_RESULT, LOGGING_RESULT and COMMAND_RESULT, BATTERY's and STATUS's summary,
    /// FACTORY_TEST_RESULT's report, the text of EVENT_STREAM_RESULT, EVENT_RECORD,
    /// EVENT_CHANNEL_STATUS, AUDIO_SUPPORT and AUDIO_STATUS, and a Verisense's factory test report
    /// and its operations' results (C ABI 23), and its algorithm hub's firmware version (C ABI 53).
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

    /// BATTERY's.
    public var battery: Battery? {
        type == .battery && values.count >= 3 ? Battery(values) : nil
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

    package init(writes: [Data], events: [Event]) {
        self.writes = writes
        self.events = events
    }
}

/// Why a call into the shimmer-host-core library failed, whatever the device: thrown by every
/// module of this package.
public enum ShimmerLibraryError: Error, Equatable, Sendable, CustomStringConvertible {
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
