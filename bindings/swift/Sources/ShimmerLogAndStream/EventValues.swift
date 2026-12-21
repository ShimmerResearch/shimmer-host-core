import Foundation
import ShimmerHostCore

// The values a LogAndStream protocol, its dock and an SD data file give, as the C ABI
// (include/shimmer_host_core.h) defines them; and Event's accessors for them.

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

/// A LogAndStream event's values: a Shimmer3's or Shimmer3R's, or its dock's.
extension Event {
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

    /// CALIBRATION_DUMP's (C ABI 48): the docked unit's calibration flags, change count and image.
    public var calibrationDump: DockCalibrationDump? {
        type == .calibrationDump ? DockCalibrationDump(values: values, image: packet) : nil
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
}

/// The channel list as the core gives it, for a protocol or an SD data file.
func readChannels(
    count: UInt32, name: (UInt32) -> UnsafePointer<CChar>?, units: (UInt32) -> UnsafePointer<CChar>?,
    format: (UInt32) -> Int32
) throws -> [Channel] {
    try (0..<count).map { i in
        guard let f = Format(rawValue: format(i)) else {
            throw ShimmerLibraryError.refusedCall(format(i))
        }
        return Channel(name: string(name(i)) ?? "", format: f, units: string(units(i)) ?? "")
    }
}

extension Array where Element == Channel {
    /// Where a channel is in `Event.values`; nil if there is none.
    func index(of name: String, _ format: Format) -> Int? {
        firstIndex { $0.name == name && $0.format == format }
    }
}

/// A count from the C ABI's doubles; 0 for one that is not a whole number in range.
private func integer(_ v: Double) -> Int {
    Int(exactly: v.rounded(.towardZero)) ?? 0
}
