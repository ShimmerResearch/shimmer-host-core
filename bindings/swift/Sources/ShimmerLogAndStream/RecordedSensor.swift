import CShimmerLogAndStream
import Foundation

// The recorded sensor (C ABI 25, bindings/HOST.md): a Shimmer, a dock, a base or a Verisense that
// answers from the conformance traces (conformance/traces), for trying a host, an app or a test with
// no hardware on the desk. It is the core's: what it answers, and how, is the library's, the same in
// every binding. This file only keeps time and moves bytes.

/// What a recorded sensor answers, from its traces, by the C ABI's fixed codes (SHIMMER_RECORDED_).
public enum RecordedProtocol: Int32, CaseIterable, Sendable {
    /// LogAndStream over Bluetooth: a Shimmer3 or Shimmer3R.
    case logAndStream = 1
    /// The dock protocol, on a USB port (`dock_capture_view`).
    case dock = 2
    /// A multi-slot base's command port (`smart_dock_capture_view`).
    case smartDock = 3
    /// A Verisense over BLE (`verisense_session_*`).
    case verisense = 4
}

/// How the recorded Bluetooth module update channel behaves: a healthy IF820's by default. What is
/// nil stays as it was.
public struct RecordedUpdateOptions: Equatable, Sendable {
    /// A data write longer than this many bytes is never written, as on a link short of airtime.
    public var stallAbove: Int?
    /// Each data byte takes this many milliseconds to write.
    public var byteDelayMs: Int?
    /// After the module restarts, the device reports its old version for one more connection.
    public var lateRestart: Bool?
    /// The module refuses every VERIFY.
    public var refuseVerify: Bool?

    public init(stallAbove: Int? = nil, byteDelayMs: Int? = nil, lateRestart: Bool? = nil, refuseVerify: Bool? = nil) {
        self.stallAbove = stallAbove
        self.byteDelayMs = byteDelayMs
        self.lateRestart = lateRestart
        self.refuseVerify = refuseVerify
    }
}

/// Why a link to a recorded sensor refused a call: it is opened once, and not after it has closed.
public struct RecordedSensorError: Error, Equatable, Sendable, CustomStringConvertible {
    public var description: String

    public init(_ description: String) {
        self.description = description
    }
}

/// The writes a `RecordedSensor.holdReplies(_:)` holds.
public final class HeldReplies: Sendable {
    private let sensor: RecordedSensor
    private let id: UInt32

    fileprivate init(sensor: RecordedSensor, id: UInt32) {
        self.sensor = sensor
        self.id = id
    }

    /// How many writes are held, not yet answered.
    public var held: Int { sensor.held(id) }

    /// Answers each held write, in order, as if it had just been made, on a link still open, and
    /// holds no more.
    public func release() {
        sensor.release(id)
    }
}

/// One device answering from recordings, across the links a host opens to it: a Shimmer3 or
/// Shimmer3R, a dock, a base or a Verisense, as its traces say.
///
///     let sensor = try RecordedSensor(traces: [shimmer3rSession])   // each trace's text
///     let link = sensor.link()
///     try await link.open(onBytes: { chunk in /* to the protocol */ }, onLost: { why in /* ... */ })
///     link.write(out.writes[0])
///
/// It is not a simulation. It answers what was recorded: each write as the first trace that
/// recorded it answered it, in turn, the last answer again after that, else as the first recorded
/// write of its kind, else not at all. What a replay cannot give, the device keeps, across links: the
/// link's checksum mode (each link starts with none), its memory read back as written, its clock,
/// its red LED, and the Bluetooth module's version after an update. Each link (`link()`, a
/// `TraceSensor`) starts its answers afresh.
///
/// Its test hooks hold the answers to the writes that match until released, answer the next with a
/// given reply, push bytes unasked, and drop the link, whatever the protocol (bindings/HOST.md). A
/// match is the bytes a write starts with, or its first byte (a LogAndStream opcode, a Verisense
/// request's header). The hooks are the device's, so they last across its links.
///
/// Its time is kept on a serial queue of its own, where its links' `onBytes` and `onLost` are
/// called, in order. Any thread may call it. The core's sensor is freed with it.
public final class RecordedSensor: @unchecked Sendable {
    /// The device's name, for showing.
    public let name: String
    /// What it answers.
    public let answers: RecordedProtocol
    /// It answers a Verisense's requests: it was given Verisense session traces.
    public var verisense: Bool { answers == .verisense }

    // Everything below is read and changed only on `queue`, where the core is called (its handle is
    // not thread-safe) and every send waits for its time.
    fileprivate let queue = DispatchQueue(label: "com.shimmerresearch.logandstream.recorded")
    private let onItsQueue = DispatchSpecificKey<Bool>()
    fileprivate let s: OpaquePointer
    private var _writes: [Data] = []
    private var current: TraceSensor?
    fileprivate weak var update: RecordedUpdateChannel?

    /// `traces` are the text of each trace, the first taking precedence where two record a write. A
    /// trace with no header line is taken as a protocol trace's writes and receives. `minReplyMs` is
    /// the least time before a reply, so that none arrives inside the write that asked for it: 2 ms
    /// by default. Throws `LogAndStreamError.invalidArgument` for text that is not a trace.
    public init(traces: [String], name: String? = nil, minReplyMs: UInt64? = nil) throws {
        guard let s = shimmer_logandstream_recorded_new() else {
            preconditionFailure("the shimmer-logandstream library could not make a recorded sensor")
        }
        for trace in traces {
            if shimmer_logandstream_recorded_add_trace(s, trace) < 0 {
                shimmer_logandstream_recorded_free(s)
                let first = String(trace.prefix { $0 != "\n" })
                throw LogAndStreamError.invalidArgument("not a trace the recorded sensor answers from: \(first)")
            }
        }
        if let minReplyMs {
            let code = shimmer_logandstream_recorded_set_option(s, SHIMMER_RECORDED_MIN_REPLY_MS, minReplyMs)
            if code < 0 {
                shimmer_logandstream_recorded_free(s)
                throw LogAndStreamError.refusedCall(code)
            }
        }
        let answers = RecordedProtocol(rawValue: shimmer_logandstream_recorded_answers(s)) ?? .logAndStream
        self.s = s
        self.answers = answers
        self.name = name ?? (answers == .verisense ? "Verisense (recorded)" : "Shimmer3R (recorded)")
        queue.setSpecific(key: onItsQueue, value: true)
    }

    deinit {
        shimmer_logandstream_recorded_free(s)
    }

    /// Every write any of its links made, in order.
    public var writes: [Data] { onQueue { _writes } }

    /// A link for one connection: answered afresh, the device's state kept.
    public func link() -> TraceSensor {
        TraceSensor(sensor: self)
    }

    // MARK: The test hooks

    /// Holds the answers to every write that starts with `match` from now until released, whichever
    /// link makes it: the write is taken, and answered only on `release()`, if its link is still
    /// open. An empty `match` holds nothing.
    public func holdReplies(_ match: Data) -> HeldReplies {
        let id = onQueue { withBytes(match) { shimmer_logandstream_recorded_hold(self.s, $0, $1) } }
        return HeldReplies(sensor: self, id: id)
    }

    /// Holds the answers to every write whose first byte is `first`: a LogAndStream opcode, a
    /// Verisense request's header.
    public func holdReplies(_ first: UInt8) -> HeldReplies {
        holdReplies(Data([first]))
    }

    /// Answers the next write that starts with `match` with `reply` instead of its recording, which
    /// is left for the write after it: a NACK, a reply cut short, another property's. Once. On
    /// LogAndStream the reply is a frame given without the link's checksum, which the device adds.
    public func failNext(_ match: Data, reply: Data) throws {
        let code = onQueue { () -> Int32 in
            withBytes(match) { m, mLength in
                withBytes(reply) { r, rLength in
                    shimmer_logandstream_recorded_fail_next(self.s, m, mLength, r, rLength)
                }
            }
        }
        try check(code)
    }

    /// Answers the next write whose first byte is `first` with `reply`.
    public func failNext(_ first: UInt8, reply: Data) throws {
        try failNext(Data([first]), reply: reply)
    }

    /// The device sends these bytes now, unasked: a status push, an event record. On LogAndStream
    /// they are a frame without the link's checksum, which the device adds. Nothing if no link is
    /// open.
    public func push(_ bytes: Data) throws {
        try onQueue { () throws -> Void in
            try check(withBytes(bytes) { shimmer_logandstream_recorded_push(self.s, $0, $1, monotonicMs()) })
            self.carryOut()
        }
    }

    /// Drops the open link, as a device going out of range would: its `onLost` gets `reason`, and
    /// its writes go nowhere. False if no link is open.
    @discardableResult
    public func drop(_ reason: String = "the link dropped") -> Bool {
        onQueue { () -> Bool in
            guard self.current != nil else { return false }
            _ = shimmer_logandstream_recorded_drop(self.s, reason)
            self.carryOut()
            return true
        }
    }

    // MARK: Its Bluetooth module

    /// What the Bluetooth module reports (GET_BT_VERSION_STR) once an update has been verified and
    /// the module has restarted. Unset, it reports what was recorded.
    public func setVersionAfterUpdate(_ text: String) throws {
        let code = onQueue { shimmer_logandstream_recorded_set_version_after_update(self.s, text) }
        try check(code)
    }

    /// How the module update channel behaves.
    public func setUpdateOptions(_ options: RecordedUpdateOptions) throws {
        if let v = options.stallAbove { try option(SHIMMER_RECORDED_UPDATE_STALL_ABOVE, UInt64(max(0, v))) }
        if let v = options.byteDelayMs { try option(SHIMMER_RECORDED_UPDATE_BYTE_DELAY_MS, UInt64(max(0, v))) }
        if let v = options.lateRestart { try option(SHIMMER_RECORDED_UPDATE_LATE_RESTART, v ? 1 : 0) }
        if let v = options.refuseVerify { try option(SHIMMER_RECORDED_UPDATE_REFUSE_VERIFY, v ? 1 : 0) }
    }

    /// A Bluetooth module update channel answering as a healthy IF820 would (bindings/CAPTURE.md):
    /// any image taken, checked against VERIFY's CRC-32, and after a good VERIFY the module restarts,
    /// which drops the link. `setUpdateOptions(_:)` makes it less healthy.
    public func moduleUpdate() -> RecordedUpdateChannel {
        RecordedUpdateChannel(sensor: self)
    }

    // MARK: Internals

    private func option(_ option: Int32, _ value: UInt64) throws {
        let code = onQueue { shimmer_logandstream_recorded_set_option(self.s, option, value) }
        try check(code)
    }

    /// Runs `body` on `queue`: at once if already on it (from a link's `onBytes` or `onLost`), else
    /// waiting for it.
    fileprivate func onQueue<T>(_ body: () throws -> T) rethrows -> T {
        if DispatchQueue.getSpecific(key: onItsQueue) == true {
            return try body()
        }
        return try queue.sync(execute: body)
    }

    fileprivate func held(_ hold: UInt32) -> Int {
        onQueue { Int(shimmer_logandstream_recorded_held(self.s, hold)) }
    }

    fileprivate func release(_ hold: UInt32) {
        onQueue { () -> Void in
            _ = shimmer_logandstream_recorded_release(self.s, hold, monotonicMs())
            self.carryOut()
        }
    }

    /// A link opens: another still open is over. On `queue`.
    fileprivate func opened(_ link: TraceSensor) throws {
        if let was = current, was !== link { was.ended() }
        current = link
        try check(shimmer_logandstream_recorded_open(s, monotonicMs()))
        carryOut()
    }

    /// A link writes. On `queue`.
    fileprivate func written(_ link: TraceSensor, _ data: Data) {
        guard current === link else { return }
        _writes.append(data)
        let code = withBytes(data) { shimmer_logandstream_recorded_write(self.s, $0, $1, monotonicMs()) }
        // Refused only with no link open, which `current` has already said.
        guard code >= 0 else { return }
        carryOut()
    }

    /// A link closes. On `queue`.
    fileprivate func closed(_ link: TraceSensor) {
        guard current === link else { return }
        current = nil
        _ = shimmer_logandstream_recorded_close(s)
        carryOut()
    }

    /// Carries out what the device does, in order: after every call into the core. On `queue`.
    fileprivate func carryOut() {
        while case let kind = shimmer_logandstream_recorded_next_action(s), kind != SHIMMER_RECORDED_ACTION_NONE {
            let after = DispatchTime.now() + .milliseconds(Int(shimmer_logandstream_recorded_action_after_ms(s)))
            switch kind {
            case SHIMMER_RECORDED_ACTION_SEND:
                let id = shimmer_logandstream_recorded_action_id(s)
                var count: UInt32 = 0
                let bytes = data(shimmer_logandstream_recorded_action_bytes(s, &count), count)
                // Reported sent as it goes, before the host has it: a STOP made in answer then finds
                // the stream where it got to.
                current?.schedule(at: after) { [self] in
                    _ = shimmer_logandstream_recorded_sent(self.s, id)
                    self.carryOut()
                    return bytes
                }
            case SHIMMER_RECORDED_ACTION_CANCEL:
                current?.cancel()
            case SHIMMER_RECORDED_ACTION_LOST:
                let said = string(shimmer_logandstream_recorded_action_text(s)) ?? ""
                let ended = current
                current = nil
                ended?.lost(said.isEmpty ? "the link dropped" : said)
            case SHIMMER_RECORDED_ACTION_DROP_AFTER:
                let why = string(shimmer_logandstream_recorded_action_text(s)) ?? ""
                queue.asyncAfter(deadline: after) { [self] in
                    _ = self.drop(why.isEmpty ? "the link dropped" : why)
                }
            case SHIMMER_RECORDED_ACTION_UPDATE_OPENED:
                let channel = update
                queue.asyncAfter(deadline: after) { channel?.opened() }
            case SHIMMER_RECORDED_ACTION_UPDATE_WRITTEN:
                let channel = update
                queue.asyncAfter(deadline: after) { channel?.written() }
            case SHIMMER_RECORDED_ACTION_UPDATE_STATUS:
                let channel = update
                let status = UInt8(truncatingIfNeeded: shimmer_logandstream_recorded_action_status(s))
                queue.asyncAfter(deadline: after) { channel?.status(status) }
            default:
                break  // an action this binding does not know: the library is newer than it
            }
        }
    }
}

/// A link to a recorded sensor, for one connection (bindings/HOST.md, the Recorded link): made by
/// `RecordedSensor.link()`. Open it once; for another connection, make another.
public final class TraceSensor: @unchecked Sendable {
    /// The device it is a link to, whose state and test hooks last across its links.
    public let sensor: RecordedSensor

    /// The device's name, for showing.
    public var name: String { sensor.name }
    /// What the Link figure shows (bindings/CAPTURE.md).
    public var summary: String { "Recorded" }
    /// It answers a Verisense's requests.
    public var verisense: Bool { sensor.verisense }

    // On the sensor's queue.
    private var onBytes: (@Sendable (Data) -> Void)?
    private var onLost: (@Sendable (String) -> Void)?
    private var closed = false
    /// Bumped by a cancel: a send scheduled before it is not made.
    private var generation = 0
    private var _writes: [Data] = []

    fileprivate init(sensor: RecordedSensor) {
        self.sensor = sensor
    }

    /// Every write the host made on this link, in order.
    public var writes: [Data] { sensor.onQueue { _writes } }

    /// Opens the link, at once: there is nothing to connect to. From then on `onBytes` gets every byte
    /// the device sends, in order, and `onLost` is called once if the device drops the link; both
    /// on the sensor's queue. Throws `RecordedSensorError` if the link was opened before.
    public func open(onBytes: @escaping @Sendable (Data) -> Void, onLost: @escaping @Sendable (String) -> Void)
        async throws
    {
        try sensor.onQueue { () throws -> Void in
            guard self.onBytes == nil else { throw RecordedSensorError("a link is opened once") }
            guard !self.closed else { throw RecordedSensorError("the link is closed") }
            self.onBytes = onBytes
            self.onLost = onLost
            try self.sensor.opened(self)
        }
    }

    /// One write, made on the sensor's queue in order; returns at once. A write on a link not open,
    /// closed or dropped goes nowhere.
    public func write(_ data: Data) {
        sensor.queue.async {
            guard self.onBytes != nil, !self.closed else { return }
            self._writes.append(data)
            self.sensor.written(self, data)
        }
    }

    /// Ends the link; `onLost` is not called. Closing again does nothing.
    public func close() async {
        sensor.onQueue { () -> Void in
            guard !self.closed else { return }
            self.closed = true
            self.cancel()
            self.sensor.closed(self)
        }
    }

    /// Holds the answers to the writes that start with `match` until released (`RecordedSensor`).
    public func holdReplies(_ match: Data) -> HeldReplies {
        sensor.holdReplies(match)
    }

    /// Holds the answers to the writes whose first byte is `first` (`RecordedSensor`).
    public func holdReplies(_ first: UInt8) -> HeldReplies {
        sensor.holdReplies(first)
    }

    /// Answers the next write that starts with `match` with `reply` (`RecordedSensor`).
    public func failNext(_ match: Data, reply: Data) throws {
        try sensor.failNext(match, reply: reply)
    }

    /// The device sends these bytes now, unasked (`RecordedSensor`).
    public func push(_ bytes: Data) throws {
        try sensor.push(bytes)
    }

    /// The link drops, as a device going out of range would.
    public func drop(_ reason: String = "the link dropped") {
        sensor.onQueue { () -> Void in
            if !self.closed { self.sensor.drop(reason) }
        }
    }

    /// The Bluetooth module's update channel on the device (`RecordedSensor.moduleUpdate()`).
    public func moduleUpdate() -> RecordedUpdateChannel {
        sensor.moduleUpdate()
    }

    /// Sends what `bytes` gives at `deadline`, unless cancelled or the link has ended. On the
    /// sensor's queue.
    fileprivate func schedule(at deadline: DispatchTime, _ bytes: @escaping @Sendable () -> Data) {
        let scheduled = generation
        sensor.queue.asyncAfter(deadline: deadline) {
            guard !self.closed, self.generation == scheduled else { return }
            self.onBytes?(bytes())
        }
    }

    /// Cancels every send not yet made. On the sensor's queue.
    fileprivate func cancel() {
        generation += 1
    }

    /// The device dropped the link. On the sensor's queue.
    fileprivate func lost(_ reason: String) {
        guard !closed else { return }
        closed = true
        cancel()
        onLost?(reason)
    }

    /// Another link to the device opened: this one is over. On the sensor's queue.
    fileprivate func ended() {
        closed = true
        cancel()
    }
}

/// The recorded sensor's Bluetooth module update channel: the core's module, on the sensor's
/// queue. Shaped as a BLE link's update channel (`ModuleUpdateChannel` in ShimmerLogAndStreamBLE),
/// which this package does not depend on.
public final class RecordedUpdateChannel: @unchecked Sendable {
    private let sensor: RecordedSensor
    // On the sensor's queue.
    private var onStatus: (@Sendable (UInt8) -> Void)?
    private var openings: [CheckedContinuation<If820Update.Service, Error>] = []
    private var pending: [CheckedContinuation<Void, Error>] = []
    private var closed = false

    fileprivate init(sensor: RecordedSensor) {
        self.sensor = sensor
    }

    /// Opens the channel, its plain service; from then on `onStatus` gets each status byte, in order.
    public func open(onStatus: @escaping @Sendable (UInt8) -> Void) async throws -> If820Update.Service {
        try await withCheckedThrowingContinuation { (c: CheckedContinuation<If820Update.Service, Error>) in
            self.sensor.queue.async {
                self.onStatus = onStatus
                self.opening(c) { shimmer_logandstream_recorded_update_open($0, monotonicMs()) }
            }
        }
    }

    /// Opens the channel again, as after a stall, its transfer kept.
    public func reconnect() async throws -> If820Update.Service {
        try await withCheckedThrowingContinuation { (c: CheckedContinuation<If820Update.Service, Error>) in
            self.sensor.queue.async {
                // A write the module never took (a stall) is abandoned: its completion must not go
                // to a later write.
                let stalled = RecordedSensorError("the update channel was opened again")
                for p in self.pending { p.resume(throwing: stalled) }
                self.pending = []
                self.opening(c) { shimmer_logandstream_recorded_update_reconnect($0, monotonicMs()) }
            }
        }
    }

    /// Writes to the data characteristic, or else the control point; returns once the module has
    /// taken it.
    public func write(toData: Bool, _ bytes: Data) async throws {
        try await withCheckedThrowingContinuation { (c: CheckedContinuation<Void, Error>) in
            self.sensor.queue.async {
                self.pending.append(c)
                let code = withBytes(bytes) {
                    shimmer_logandstream_recorded_update_write(self.sensor.s, toData ? 1 : 0, $0, $1, monotonicMs())
                }
                do {
                    try check(code)
                } catch {
                    self.pending.removeLast()
                    c.resume(throwing: error)
                    return
                }
                self.sensor.carryOut()
            }
        }
    }

    /// Drops the link, at the update's asking.
    public func drop() {
        sensor.drop("the link was dropped for the Bluetooth module's update")
    }

    /// Closes the channel: nothing from it is passed on afterwards, and what is still pending fails.
    public func close() async {
        sensor.onQueue { () -> Void in
            self.closed = true
            _ = shimmer_logandstream_recorded_update_close(self.sensor.s)
            let error = RecordedSensorError("the update channel was closed")
            for c in self.openings { c.resume(throwing: error) }
            for c in self.pending { c.resume(throwing: error) }
            self.openings = []
            self.pending = []
        }
    }

    /// On the sensor's queue.
    private func opening(_ c: CheckedContinuation<If820Update.Service, Error>, _ call: (OpaquePointer) -> Int32) {
        sensor.update = self
        openings.append(c)
        do {
            try check(call(sensor.s))
        } catch {
            openings.removeLast()
            c.resume(throwing: error)
            return
        }
        sensor.carryOut()
    }

    /// The channel opened, after its time. On the sensor's queue.
    fileprivate func opened() {
        if !openings.isEmpty { openings.removeFirst().resume(returning: .plain) }
    }

    /// The oldest write still pending was written. On the sensor's queue.
    fileprivate func written() {
        if !pending.isEmpty { pending.removeFirst().resume() }
    }

    /// A status from the module; none once the channel is closed. On the sensor's queue.
    fileprivate func status(_ status: UInt8) {
        if !closed { onStatus?(status) }
    }
}
