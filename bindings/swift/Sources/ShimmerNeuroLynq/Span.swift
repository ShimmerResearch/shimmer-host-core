import CShimmerHostCore
import Foundation
import ShimmerHostCore

// The NeuroLynQ Span (C ABI 41): the USB dongle through which a host polls NeuroLynQ's nodes over an
// 802.15.4 radio.

/// What a `SpanProtocol` request asked, by the C ABI's fixed codes (SHIMMER_NEUROLYNQ_SPAN_REQUEST_).
public enum SpanRequest: Int32, CaseIterable, Sendable {
    case readSettings = 0
    case writeSettings = 1
    case spectrumScan = 2
    case send = 3
    case requestData = 4
    case requestStatus = 5
    case startRecording = 6
    case stopRecording = 7
    case stopAll = 8
    case testCommand = 9
    case sync = 10
}

/// How a `SpanProtocol` request ended, by the C ABI's fixed codes (SHIMMER_NEUROLYNQ_SPAN_); `complete` to
/// `unfinished` are a `DockOutcome`'s codes.
public enum SpanOutcome: Int32, CaseIterable, Sendable {
    case complete = 0
    /// The Span answered BAD_CMD to the last try: it does not take that component and property.
    case badCommand = 1
    /// The Span answered BAD_ARG to the last try.
    case badArgument = 2
    /// The Span answered BAD_CRC to the last try.
    case badCrc = 3
    /// No reply to the last try within 2000 ms, or no answer from the node within 2000 ms.
    case unanswered = 4
    /// Not used: a damaged frame ends no request.
    case damagedReply = 5
    /// A reply that does not hold what its property holds.
    case malformedReply = 6
    /// The link was lost, or the protocol failed, first.
    case unfinished = 7
    /// Called before READY, or with an argument the Span or the nodes do not take: nothing was sent.
    case notSent = 8
    /// A settings write the Span acknowledged and read back otherwise.
    case notApplied = 9
}

/// A test command's sub-command (`SpanProtocol.testCommand`), as the node's firmware numbers them
/// (FW_TEST_COMMANDS).
public enum SpanTest: UInt32, CaseIterable, Sendable {
    /// Start the SD card and LED test.
    case sdAndLed = 1
    /// Stop the SD card test.
    case stop = 2
    /// The LED test.
    case leds = 3
    /// Reset the heart rate algorithm.
    case heartRateReset = 4
    /// Set the red LED from the byte after it: bit 0 its state, and bit 1 with bit 0 forces it on.
    case setLed = 5
}

/// How a `SpanProtocol` request ended (`Event.span`): each request ends with exactly one, in the
/// order the calls were made. One not complete is a result, not a failure.
public struct SpanResult: Equatable, Sendable {
    public var request: SpanRequest
    public var outcome: SpanOutcome
    /// What was done, or why not.
    public var message: String

    public var complete: Bool { outcome == .complete }

    /// The request and the outcome as the C ABI gives them.
    public var values: [Double] { [Double(request.rawValue), Double(outcome.rawValue)] }

    public init(request: SpanRequest, outcome: SpanOutcome, message: String) {
        self.request = request
        self.outcome = outcome
        self.message = message
    }

    /// From SPAN_RESULT's values and message; nil for codes this binding does not know.
    public init?(values v: [Double], message: String) {
        guard v.count >= 2, let request = SpanRequest(rawValue: Int32(v[0])),
            let outcome = SpanOutcome(rawValue: Int32(v[1]))
        else { return nil }
        self.init(request: request, outcome: outcome, message: message)
    }
}

/// A Span's radio settings, as it stores them.
public struct SpanSettings: Equatable, Sendable {
    /// The 802.15.4 channel, 11 to 26.
    public var channel: Int
    /// The group: the PAN identifier its nodes share.
    public var group: Int
    /// Its own address: 0 for a Span.
    public var address: Int
    /// The window each node's slot lasts, in ticks of 32768 Hz.
    public var windowTicks: Int

    public init(channel: Int, group: Int, address: Int, windowTicks: Int) {
        self.channel = channel
        self.group = group
        self.address = address
        self.windowTicks = windowTicks
    }

    /// From SPAN_SETTINGS's four values.
    public init?(values v: [Double]) {
        guard v.count >= 4 else { return nil }
        self.init(channel: Int(v[0]), group: Int(v[1]), address: Int(v[2]), windowTicks: Int(v[3]))
    }

    /// The four values, in the C ABI's order.
    public var values: [Double] { [Double(channel), Double(group), Double(address), Double(windowTicks)] }
}

/// A Span's version, as it answers READ VER: hardware 7 and firmware identifier 11 for a Span.
public struct SpanVersion: Equatable, Sendable {
    public var hardware: Int
    public var firmwareIdentifier: Int
    public var major: Int
    public var minor: Int
    public var internalVersion: Int

    public init(hardware: Int, firmwareIdentifier: Int, major: Int, minor: Int, internalVersion: Int) {
        self.hardware = hardware
        self.firmwareIdentifier = firmwareIdentifier
        self.major = major
        self.minor = minor
        self.internalVersion = internalVersion
    }

    /// The firmware's version, e.g. "2.1.0".
    public var firmwareText: String { "\(major).\(minor).\(internalVersion)" }
}

/// A radio frame addressed to the Span, as it received it.
public struct RadioFrame: Equatable, Sendable {
    public var destination: Int
    public var source: Int
    /// The radio payload's first byte, its AM id: what it is (GET_DATA 0x9A to UART_COMMAND 0xA1).
    public var am: Int
    /// The received signal strength as the Span's radio gives it, signed.
    public var rssiRaw: Int
    /// The same in dBm: the raw value less 45, as the Java Span driver reads it (AmCommandDetails).
    public var rssiDbm: Int
    /// When the read that ended the frame was passed to `SpanProtocol.receive(_:)`, on the monotonic
    /// clock.
    public var monotonicMs: UInt64
    /// The same, on the wall clock.
    public var wallMs: UInt64
    /// The radio payload after its AM id; empty if there is none.
    public var payload: Data

    /// From a radio event's first seven values, and its bytes.
    public init?(values v: [Double], payload: Data?) {
        guard v.count >= 7 else { return nil }
        destination = Int(v[0])
        source = Int(v[1])
        am = Int(v[2])
        rssiRaw = Int(v[3])
        rssiDbm = Int(v[4])
        monotonicMs = UInt64(v[5])
        wallMs = UInt64(v[6])
        self.payload = payload ?? Data()
    }

    /// The seven values, in the C ABI's order.
    public var values: [Double] {
        [
            Double(destination), Double(source), Double(am), Double(rssiRaw), Double(rssiDbm), Double(monotonicMs),
            Double(wallMs),
        ]
    }
}

/// A node's reading (RSP_DATA).
public struct NodeData: Equatable, Sendable {
    /// The GSR range, 0 to 3.
    public var gsrRange: Int
    /// The GSR value as the node's ADC reads it.
    public var gsrAdc: Int
    /// The heart rate in beats a minute; nil if the node has none.
    public var heartRate: Int?

    public init(gsrRange: Int, gsrAdc: Int, heartRate: Int? = nil) {
        self.gsrRange = gsrRange
        self.gsrAdc = gsrAdc
        self.heartRate = heartRate
    }

    /// From NODE_DATA's values after the frame's seven.
    public init?(values v: [Double]) {
        guard v.count >= 10 else { return nil }
        self.init(gsrRange: Int(v[7]), gsrAdc: Int(v[8]), heartRate: v[9] < 0 ? nil : Int(v[9]))
    }
}

/// A node's status (RSP_STATUS).
public struct NodeStatus: Equatable, Sendable {
    /// Its status bits.
    public var status: Int
    /// Its battery as the node's ADC reads it.
    public var batteryAdc: Int
    /// Its charger's status.
    public var charger: Int
    /// The KiB its sessions hold; nil if the node sent none. The firmware's name for the field is
    /// free space, but both firmwares send the used space.
    public var usedKib: Int?

    public init(status: Int, batteryAdc: Int, charger: Int, usedKib: Int? = nil) {
        self.status = status
        self.batteryAdc = batteryAdc
        self.charger = charger
        self.usedKib = usedKib
    }

    /// From NODE_STATUS's values after the frame's seven.
    public init?(values v: [Double]) {
        guard v.count >= 11 else { return nil }
        self.init(
            status: Int(v[7]), batteryAdc: Int(v[8]), charger: Int(v[9]), usedKib: v[10] < 0 ? nil : Int(v[10]))
    }
}

/// The NeuroLynQ Span (C ABI 41): the USB dongle that polls NeuroLynQ's nodes (ShimmerGQ and
/// Verisense NeuroLynQ) over an 802.15.4 radio, as the Java Span driver the NeuroLynQ desktop
/// application runs speaks to it. The dock protocol's `$` frames, at 230400 baud, 8N1, RTS on and
/// DTR off (bindings/HOST.md): its settings, a spectrum scan, and radio commands to one node or to
/// every node.
///
/// Driven as `DockProtocol` is: the host opens the Span's port (on an SR9, the FT2232H's second
/// port, the first being its bootloader's; on the nRF52840 Span, its one port), calls `connect()`,
/// passes every chunk it reads to `receive(_:)`, calls `tick()` when `nextDeadline` is due, writes
/// each of `Output.writes` as one write, and calls `linkLost(reason:)` when the port goes. Both
/// clocks default to now.
///
/// Each request, `readSettings()` to `sync(_:)`, ends with exactly one SPAN_RESULT (`Event.span`), in
/// the order made; calls made while one is under way wait their turn. A request before READY, or
/// with an argument the Span or the nodes do not take, ends at once `.notSent` and sends nothing; the
/// session goes on. A value that does not fit its field on the wire (a destination past 0xFFFF, a
/// channel past 255) throws `ShimmerLibraryError.refusedCall`, and nothing is sent.
///
/// A request to the Span (`readSettings()`, `writeSettings(_:)`, `spectrumScan()`) waits
/// `replyTimeoutMs` for its reply and is sent again up to `retries` times; BAD_CMD, BAD_ARG and
/// BAD_CRC end a try too. The rest are radio commands, which go to one node (its address) or to
/// every node (`broadcast`); 0x0000, the Span's own address, is not sent. To one node, a command
/// ends with the node's answer, or `.unanswered` 2000 ms on, and is never sent again, as the Java
/// driver never sends one again. To every node, it ends once the nodes' slots are over
/// (`setSweep(windowTicks:highestAddress:)`), its message counting the nodes that answered
/// meanwhile.
///
/// The nodes' answers, and every radio frame the Span receives addressed to it, are events as they
/// come: NODE_DATA for a node's reading (`Event.nodeData`), NODE_STATUS for its status
/// (`Event.nodeStatus`), RADIO_FRAME for any other, each with its frame (`Event.frame`). A frame
/// addressed to another node is a DISCARDED, as the Java driver drops it.
///
/// Not thread-safe: one thread (or one actor) at a time. One object serves one connection: after
/// `linkLost(reason:)` it stays DISCONNECTED and ignores every call. The core's Span is freed with
/// it.
public final class SpanProtocol {
    /// How long a request to the Span waits for its reply, and a command to one node for the node's
    /// answer, as the Java Span driver waits (AmCommandDetails.TIMEOUT_RESPONSE_STANDARD).
    public static let replyTimeoutMs = 2000
    /// How many times more a request to the Span is sent, unanswered or refused
    /// (SpanComms.NUMBER_OF_COMMAND_RETRIES).
    public static let retries = 3
    /// The window each node's slot lasts by default, in ticks of 32768 Hz: 4 ms, as the NeuroLynQ
    /// application gives its nodes (SpanManager.DEFAULT_RADIO_INTERVAL_NEUROLYNQ).
    public static let defaultWindowTicks: UInt32 = 131
    /// The highest node address a command to every node waits for by default: the most nodes one
    /// Span polls in the NeuroLynQ application, one 4 ms window each in a 200 ms poll (SpanManager).
    /// With `defaultWindowTicks`, a sweep of 200 ms.
    public static let defaultHighestAddress: UInt32 = 50
    /// A radio command's destination for every node at once.
    public static let broadcast: UInt32 = 0xFFFF

    private let s: OpaquePointer

    public init() {
        guard let s = shimmer_host_core_neurolynq_span_new() else {
            preconditionFailure("the shimmer-host-core library could not make a Span")
        }
        self.s = s
    }

    deinit {
        shimmer_host_core_neurolynq_span_free(s)
    }

    // MARK: Calls from the host

    /// Call once the port is open: READ VER, which must name a Span (another device fails the
    /// connection), then READ SETTINGS; a SPAN_SETTINGS, INITIALISED naming the firmware and the
    /// settings, and READY; or an ERROR and FAILED.
    public func connect(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_neurolynq_span_connect($0, $1, $2) }
    }

    /// Bytes read from the port, in the order they arrived, however the reads cut them.
    public func receive(_ data: Data, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { s, m, w in
            withBytes(data) { shimmer_host_core_neurolynq_span_receive(s, $0, $1, m, w) }
        }
    }

    /// Call when `nextDeadline` is due: a reply or a node's answer not come, or a sweep over.
    public func tick(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_neurolynq_span_tick($0, $1, $2) }
    }

    /// The port went: every request not yet ended ends `.unfinished`, then a LINK_LOST with the
    /// reason and DISCONNECTED, for good. Later bytes, ticks and calls are ignored.
    public func linkLost(reason: String, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_neurolynq_span_link_lost($0, reason, $1, $2) }
    }

    /// READ SETTINGS: a SPAN_SETTINGS, then its result.
    public func readSettings(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_neurolynq_span_read_settings($0, $1, $2) }
    }

    /// WRITE SETTINGS, which the Span applies at once and stores, then READ SETTINGS: a SPAN_SETTINGS
    /// of what was read back, then its result, `.notApplied` if that differs from what was written. A
    /// channel outside 11 to 26 is not sent. A channel past 255, or a group, address or window past
    /// 65535 (or below 0), throws `ShimmerLibraryError.refusedCall`.
    public func writeSettings(_ settings: SpanSettings, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws
        -> Output
    {
        try call(monotonicMs, wallMs) {
            shimmer_host_core_neurolynq_span_write_settings(
                $0, SpanProtocol.unsigned(settings.channel), SpanProtocol.unsigned(settings.group),
                SpanProtocol.unsigned(settings.address), SpanProtocol.unsigned(settings.windowTicks), $1, $2)
        }
    }

    /// READ SPECTRUM_SCAN: a SPECTRUM, then its result.
    public func spectrumScan(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_neurolynq_span_spectrum_scan($0, $1, $2) }
    }

    /// Any radio payload, its AM id first, 1 to 116 bytes (a longer one would overrun the Span's
    /// radio transmit buffer; another length is not sent), to `destination`. To one node it ends once
    /// written; to every node, with the sweep.
    public func send(_ destination: UInt32, _ payload: Data, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil)
        throws -> Output
    {
        try call(monotonicMs, wallMs) { s, m, w in
            withBytes(payload) { shimmer_host_core_neurolynq_span_send(s, destination, $0, $1, m, w) }
        }
    }

    /// GET_DATA: a node answers with its reading (NODE_DATA), or with its status (NODE_STATUS) while
    /// it starts sensing, which an idle node does on its first GET_DATA.
    public func requestData(_ destination: UInt32, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws
        -> Output
    {
        try call(monotonicMs, wallMs) { shimmer_host_core_neurolynq_span_request_data($0, destination, $1, $2) }
    }

    /// GET_STATUS, answered with the node's status (NODE_STATUS).
    public func requestStatus(_ destination: UInt32, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws
        -> Output
    {
        try call(monotonicMs, wallMs) { shimmer_host_core_neurolynq_span_request_status($0, destination, $1, $2) }
    }

    /// STARTSTOP, recording `session` (1 to 65535; 0 is not sent), answered with the node's status.
    public func startRecording(
        _ destination: UInt32, session: UInt32, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil
    ) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_neurolynq_span_start_recording($0, destination, session, $1, $2) }
    }

    /// STARTSTOP, recording stopped (the node keeps sensing), answered with the node's status.
    public func stopRecording(_ destination: UInt32, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws
        -> Output
    {
        try call(monotonicMs, wallMs) { shimmer_host_core_neurolynq_span_stop_recording($0, destination, $1, $2) }
    }

    /// STARTSTOP, sensing, recording and streaming stopped, answered with the node's status.
    public func stopAll(_ destination: UInt32, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_neurolynq_span_stop_all($0, destination, $1, $2) }
    }

    /// TEST_COMMAND `sub` (another code than `SpanTest`'s is not sent), `led` sent after `.setLed`
    /// only; answered with the node's status. `subCode` sends any code instead of `sub`'s, for a
    /// test of what the core refuses.
    public func testCommand(
        _ destination: UInt32, _ sub: SpanTest, led: UInt32 = 0, subCode: UInt32? = nil,
        monotonicMs: UInt64? = nil, wallMs: UInt64? = nil
    ) throws -> Output {
        try call(monotonicMs, wallMs) {
            shimmer_host_core_neurolynq_span_test_command($0, destination, subCode ?? sub.rawValue, led, $1, $2)
        }
    }

    /// SYNC: the host's time as ticks of 32768 Hz since 1970, stamped with the wall clock of the call
    /// that sends it (this one, or a later one if it waits its turn). A node answers only while
    /// recording with time sync on.
    public func sync(_ destination: UInt32, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_neurolynq_span_sync($0, destination, $1, $2) }
    }

    /// The window each node's slot lasts, in ticks of 32768 Hz, and the highest node address: how
    /// long a command to every node waits for the nodes' answers, as the Java host waits the window
    /// times its highest node address (SpanComms.delayForShimmerResponse). `defaultWindowTicks` and
    /// `defaultHighestAddress` until set. The window is the one the nodes hold, which the Span's own
    /// settings need not match. Takes effect from the next command to every node sent; sends
    /// nothing. Either past 65535 throws `ShimmerLibraryError.refusedCall`.
    public func setSweep(windowTicks: UInt32, highestAddress: UInt32) throws {
        try check(shimmer_host_core_neurolynq_span_set_sweep(s, windowTicks, highestAddress))
    }

    // MARK: Queries

    /// DISCONNECTED, CONNECTING, READY or FAILED.
    public var state: State {
        get throws {
            let code = shimmer_host_core_neurolynq_span_state(s)
            try check(code)
            guard let state = State(rawValue: code) else { throw ShimmerLibraryError.unknownState(code) }
            return state
        }
    }

    /// When to call `tick()` next, on the monotonic clock; nil if nothing is pending.
    public var nextDeadline: UInt64? {
        let deadline = shimmer_host_core_neurolynq_span_next_deadline(s)
        return deadline < 0 ? nil : UInt64(deadline)
    }

    /// The Span's version, as READ VER gave it; nil before.
    public var spanVersion: SpanVersion? {
        let items = (Int32(SHIMMER_DEVICE_HARDWARE_VERSION)...Int32(SHIMMER_DEVICE_FIRMWARE_INTERNAL))
            .map { Int(shimmer_host_core_neurolynq_span_version(s, $0)) }
        guard items.allSatisfy({ $0 >= 0 }) else { return nil }
        return SpanVersion(
            hardware: items[0], firmwareIdentifier: items[1], major: items[2], minor: items[3],
            internalVersion: items[4])
    }

    /// The Span's radio settings as last read; nil before.
    public var settings: SpanSettings? {
        let items = (Int32(SHIMMER_NEUROLYNQ_SPAN_SETTING_CHANNEL)...Int32(SHIMMER_NEUROLYNQ_SPAN_SETTING_WINDOW_TICKS))
            .map { Int(shimmer_host_core_neurolynq_span_settings(s, $0)) }
        guard items.allSatisfy({ $0 >= 0 }) else { return nil }
        return SpanSettings(channel: items[0], group: items[1], address: items[2], windowTicks: items[3])
    }

    // MARK: Internals

    /// A value for an unsigned 32-bit parameter: one outside it becomes the largest, which the core
    /// refuses as it refuses any value past its field.
    private static func unsigned(_ v: Int) -> UInt32 {
        v < 0 || v > Int(UInt32.max) ? UInt32.max : UInt32(v)
    }

    private func call(_ monotonic: UInt64?, _ wall: UInt64?, _ f: (OpaquePointer, UInt64, UInt64) -> Int32)
        throws -> Output
    {
        try check(f(s, monotonic ?? monotonicMs(), wall ?? wallMs()))
        return try drain()
    }

    /// Everything the last call produced: every write, then every event.
    private func drain() throws -> Output {
        var count: UInt32 = 0
        var writes: [Data] = []
        while let write = shimmer_host_core_neurolynq_span_next_write(s, &count) {
            writes.append(data(write, count))
        }
        var events: [Event] = []
        while case let kind = shimmer_host_core_neurolynq_span_next_event(s), kind != SHIMMER_EVENT_NONE {
            events.append(try event(kind))
        }
        return Output(writes: writes, events: events)
    }

    private func event(_ kind: Int32) throws -> Event {
        guard let type = EventType(rawValue: kind) else { throw ShimmerLibraryError.unknownEvent(kind) }
        if type == .stateChanged {
            let code = shimmer_host_core_neurolynq_span_event_state(s)
            guard let state = State(rawValue: code) else { throw ShimmerLibraryError.unknownState(code) }
            return Event(type: type, state: state)
        }
        var count: UInt32 = 0
        let values = doubles(shimmer_host_core_neurolynq_span_event_values(s, &count), count)
        let bytes = shimmer_host_core_neurolynq_span_event_bytes(s, &count).map { data($0, count) }
        return Event(type: type, message: string(shimmer_host_core_neurolynq_span_event_text(s)), values: values, packet: bytes)
    }
}

/// A NeuroLynQ Span's event values.
extension Event {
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
}
