import CShimmerLogAndStream
import Foundation

/// What a `VerisenseSession` request was, in a VERISENSE_RESULT (SHIMMER_VERISENSE_SESSION_*).
public enum VerisenseSessionRequest: Int32, CaseIterable, Sendable {
    case startStreaming = 0
    case stopStreaming = 1
    case writeOperationalConfig = 2
}

/// Why a `VerisenseSession` failed: its ERROR's value (SHIMMER_VERISENSE_CAUSE_*), and what a
/// `VerisenseConnectRetry` weighs.
public enum VerisenseCause: Int32, CaseIterable, Sendable {
    /// A reply did not come in its time.
    case timeout = 0
    case linkLost = 1
    /// A reply of another property than the request's.
    case unexpectedReply = 2
    /// An answer the session cannot go on from.
    case refused = 3
}

/// A write a `VerisenseSession` asks for: with response (a stream's stop, acknowledged at the ATT
/// layer) or without.
public struct VerisenseWrite: Equatable, Sendable {
    public var bytes: Data
    public var withResponse: Bool

    public init(bytes: Data, withResponse: Bool) {
        self.bytes = bytes
        self.withResponse = withResponse
    }
}

/// How a `VerisenseSession` request ended: VERISENSE_RESULT's.
public struct VerisenseSessionResult: Equatable, Sendable {
    public var request: VerisenseSessionRequest
    public var complete: Bool
    public var message: String
}

/// How the logged data's transfer ended: VERISENSE_SYNC_RESULT's.
public struct VerisenseSyncResult: Equatable, Sendable {
    public var complete: Bool
    /// The data responses handed over.
    public var payloads: Int
    public var message: String
}

extension Event {
    /// VERISENSE_RESULT's.
    public var verisenseResult: VerisenseSessionResult? {
        guard type == .verisenseResult, values.count >= 2,
            let request = VerisenseSessionRequest(rawValue: Int32(values[0]))
        else { return nil }
        return VerisenseSessionResult(request: request, complete: values[1] == 1, message: message ?? "")
    }

    /// VERISENSE_SYNC_RESULT's.
    public var verisenseSyncResult: VerisenseSyncResult? {
        guard type == .verisenseSyncResult, values.count >= 2 else { return nil }
        return VerisenseSyncResult(complete: values[0] == 1, payloads: Int(values[1]), message: message ?? "")
    }

    /// VERISENSE_SYNC_DATA's: the data response's index (its payload is `packet`).
    public var verisenseSyncIndex: Int? {
        type == .verisenseSyncData ? values.first.map { Int($0) } : nil
    }

    /// A Verisense session's ERROR's cause.
    public var verisenseCause: VerisenseCause? {
        type == .error ? values.first.flatMap { VerisenseCause(rawValue: Int32($0)) } : nil
    }
}

/// A Verisense on one link (its BLE link, or a USB serial port), as the shimmer-logandstream library
/// every platform uses runs it, here through its C ABI: its bootstrap, streaming, the operational
/// configuration's write and the logged data's transfer. Fed and drained as a
/// `LogAndStreamProtocol` is: `connect` once the link is open, `receive` with every notification,
/// `tick` at `nextDeadline`, `linkLost` when the link goes; each returns the writes to make, in
/// order (each with response where it says so), and the events.
///
/// Its states are a protocol's: `.connecting` the bootstrap, `.transferring` the transfer. Its
/// events are a protocol's where they are the same thing (`.stateChanged`, `.discarded`, `.error`
/// with its `verisenseCause`), and five of its own: `.verisenseReady` (then `production` and
/// `operational` give what the bootstrap read), `.verisenseResult`, `.verisenseStream` (a stream
/// payload, `packet`, to decode with a `VerisenseDataStream`), `.verisenseSyncData` (a data
/// response taken, `packet`) and `.verisenseSyncResult`.
///
/// Not thread-safe: one thread (or one actor) at a time.
public final class VerisenseSession {
    /// What one call produced: the writes to make, then the events, both in order.
    public struct Output: Equatable, Sendable {
        public var writes: [VerisenseWrite]
        public var events: [Event]

        public var isEmpty: Bool { writes.isEmpty && events.isEmpty }
    }

    private let s: OpaquePointer

    public init() {
        guard let s = shimmer_logandstream_verisense_session_new() else {
            preconditionFailure("the shimmer-logandstream library could not make a Verisense session")
        }
        self.s = s
    }

    deinit {
        shimmer_logandstream_verisense_session_free(s)
    }

    /// The link is open: the bootstrap reads the production configuration, then the operational one.
    public func connect(monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { shimmer_logandstream_verisense_session_connect($0, $1) }
    }

    /// Bytes from the link, in order, in chunks of any size (each notification as it arrived).
    public func receive(_ data: Data, monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { s, m in
            withBytes(data) { shimmer_logandstream_verisense_session_receive(s, $0, $1, m) }
        }
    }

    /// The deadline has come.
    public func tick(monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { shimmer_logandstream_verisense_session_tick($0, $1) }
    }

    /// The link went, not at the session's asking.
    public func linkLost(monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { shimmer_logandstream_verisense_session_link_lost($0, $1) }
    }

    /// Starts the stream, from READY: its ACK makes it STREAMING.
    public func startStreaming(monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { shimmer_logandstream_verisense_session_start_streaming($0, $1) }
    }

    /// Stops the stream: written with response, and READY at once, its ACK not waited for.
    public func stopStreaming(monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { shimmer_logandstream_verisense_session_stop_streaming($0, $1) }
    }

    /// Writes an operational configuration (`VerisenseOperationalConfig.bytes`), from READY, with the
    /// firmware's comms interlock and the Bluetooth-off guard applied to its bytes; the result's
    /// message names what they changed.
    public func writeOperationalConfig(_ config: Data, monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { s, m in
            withBytes(config) { shimmer_logandstream_verisense_session_write_operational_config(s, $0, $1, m) }
        }
    }

    /// Transfers the logged data, from READY: each data response handed over as it passes its CRC.
    public func sync(monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { shimmer_logandstream_verisense_session_sync($0, $1) }
    }

    public var state: State {
        get throws {
            let code = shimmer_logandstream_verisense_session_state(s)
            try check(code)
            guard let state = State(rawValue: code) else { throw LogAndStreamError.unknownState(code) }
            return state
        }
    }

    /// When to `tick`, on the monotonic clock; nil for no deadline.
    public var nextDeadline: UInt64? {
        let d = shimmer_logandstream_verisense_session_next_deadline(s)
        return d < 0 ? nil : UInt64(d)
    }

    /// The production configuration the device reported, as `VerisenseMessages.parsePayload` reads
    /// one; nil before the bootstrap has read it, or where it is erased.
    public var production: VerisenseRecord? {
        let count = shimmer_logandstream_verisense_session_production_field_count(s)
        if count == 0 { return nil }
        return verisenseRecord(
            count, key: { shimmer_logandstream_verisense_session_production_field_key(self.s, $0) },
            number: { shimmer_logandstream_verisense_session_production_field_number(self.s, $0) },
            text: { shimmer_logandstream_verisense_session_production_field_text(self.s, $0) })
    }

    /// The operational configuration as last read or written; nil before, or where it is erased.
    public var operational: Data? {
        var count: UInt32 = 0
        guard let bytes = shimmer_logandstream_verisense_session_operational(s, &count) else { return nil }
        return data(bytes, count)
    }

    private func call(_ monotonic: UInt64?, _ f: (OpaquePointer, UInt64) -> Int32) throws -> Output {
        try check(f(s, monotonic ?? monotonicMs()))
        var count: UInt32 = 0
        var writes: [VerisenseWrite] = []
        while let write = shimmer_logandstream_verisense_session_next_write(s, &count) {
            let bytes = data(write, count)
            writes.append(
                VerisenseWrite(bytes: bytes, withResponse: shimmer_logandstream_verisense_session_write_with_response(s) == 1))
        }
        var events: [Event] = []
        while case let kind = shimmer_logandstream_verisense_session_next_event(s), kind != SHIMMER_EVENT_NONE {
            guard let type = EventType(rawValue: kind) else { throw LogAndStreamError.unknownEvent(kind) }
            if type == .stateChanged {
                let code = shimmer_logandstream_verisense_session_event_state(s)
                guard let state = State(rawValue: code) else { throw LogAndStreamError.unknownState(code) }
                events.append(Event(type: type, state: state))
                continue
            }
            let values = doubles(shimmer_logandstream_verisense_session_event_values(s, &count), count)
            let packet = shimmer_logandstream_verisense_session_event_bytes(s, &count).map { data($0, count) }
            events.append(
                Event(
                    type: type, message: string(shimmer_logandstream_verisense_session_event_text(s)), values: values,
                    packet: packet))
        }
        return Output(writes: writes, events: events)
    }
}

/// Whether a host tries a Verisense connection again, across the `VerisenseSession` of each
/// attempt: after a timeout, a link lost or an unexpected reply during the bootstrap, the retries
/// given; never once the host itself disconnected while an attempt ran (`cancel`). `begin` starts a
/// fresh round, forgetting what came before.
///
/// Not thread-safe: one thread (or one actor) at a time.
public final class VerisenseConnectRetry {
    /// What to do after an attempt failed.
    public enum Decision: Equatable, Sendable {
        /// Try again: the retry about to be made, from 1, and why ("request-timeout",
        /// "gatt-disconnected", "unexpected-response-property").
        case again(retry: UInt32, reason: String)
        /// The host's own disconnect came while the attempt ran.
        case cancelled
        /// Not worth another, or none left.
        case giveUp
    }

    /// The retries a host makes by default.
    public static let defaultRetries = UInt32(SHIMMER_VERISENSE_CONNECT_RETRIES)

    private let r: OpaquePointer

    /// `retries` retries after the first attempt.
    public init(retries: UInt32 = VerisenseConnectRetry.defaultRetries) {
        guard let r = shimmer_logandstream_verisense_connect_retry_new(retries) else {
            preconditionFailure("the shimmer-logandstream library could not make a connection's retries")
        }
        self.r = r
    }

    deinit {
        shimmer_logandstream_verisense_connect_retry_free(r)
    }

    /// A fresh round of attempts.
    public func begin() throws {
        try check(shimmer_logandstream_verisense_connect_retry_begin(r))
    }

    /// The host disconnected: the attempt under way is the last.
    public func cancel() throws {
        try check(shimmer_logandstream_verisense_connect_retry_cancel(r))
    }

    /// The attempt failed: with the session's ERROR cause, or nil for any other failure (the link
    /// did not open, Bluetooth is off).
    public func failed(_ cause: VerisenseCause?) throws -> Decision {
        let code = shimmer_logandstream_verisense_connect_retry_failed(r, cause?.rawValue ?? -1)
        try check(code)
        switch code {
        case SHIMMER_VERISENSE_RETRY_AGAIN:
            return .again(
                retry: shimmer_logandstream_verisense_connect_retry_again(r),
                reason: string(shimmer_logandstream_verisense_connect_retry_reason(r)) ?? "")
        case SHIMMER_VERISENSE_RETRY_CANCELLED: return .cancelled
        default: return .giveUp
        }
    }
}

// MARK: - The firmware update

/// How a `VerisenseDfu` attempt, or buttonless entry, ended. One not complete is a result, not a
/// failure: its message says why.
public struct VerisenseDfuOutcome: Equatable, Sendable {
    /// Done: the bootloader executed the image's last object, or the unit is rebooting into its
    /// bootloader.
    public var complete: Bool
    /// The host stopped it.
    public var cancelled: Bool
    /// Worth another attempt: the link's trouble, not the bootloader's refusal.
    public var transient: Bool
    /// The bootloader's result code, when it refused a request.
    public var result: UInt8?
    /// Its extended error, when the result was 0x0B.
    public var extendedError: UInt8?
    /// The image's bytes the bootloader has executed.
    public var firmwareBytes: Int
    public var message: String

    public init(
        complete: Bool, cancelled: Bool, transient: Bool, result: UInt8? = nil, extendedError: UInt8? = nil,
        firmwareBytes: Int = 0, message: String = ""
    ) {
        self.complete = complete
        self.cancelled = cancelled
        self.transient = transient
        self.result = result
        self.extendedError = extendedError
        self.firmwareBytes = firmwareBytes
        self.message = message
    }
}

/// A Verisense's firmware update, as the shimmer-logandstream library runs it through its C ABI:
/// Nordic's Secure DFU against the Verisense bootloader, over its USB port or its BLE service
/// (`init(transport:initPacket:image:...)`), or the buttonless entry into the bootloader over BLE
/// (`buttonless()`). Fed what the link reports, it returns the steps the link is to take
/// (bindings/HOST.md); no I/O and no timers of its own: the host calls `tick` at `nextDeadline`.
/// Only an application-only package is sent: one whose init packet carries a SoftDevice or a
/// bootloader finishes at its start, nothing sent.
///
/// The way in: `VerisenseMessages.request(.writeDfuMode)`; over USB a unit on bootloader v2 NACKs it
/// (`usbDfuRefused(header:)`) and is updated over BLE.
///
/// Not thread-safe: one thread (or one actor) at a time.
public final class VerisenseDfu {
    /// The link an attempt runs over.
    public enum Transport: Equatable, Sendable {
        /// The v3 bootloader's USB port.
        case serial
        /// The bootloader's DFU service over BLE: `writeSize` bytes a packet write (the ATT MTU less
        /// 3), `packetGapMs` apart.
        case ble(writeSize: UInt32, packetGapMs: UInt32 = UInt32(SHIMMER_VERISENSE_DFU_BLE_PACKET_GAP_MS))
    }

    /// Where a write goes.
    public enum Channel: Int32, Sendable {
        case serial = 0
        /// The control point, with response.
        case controlPoint = 1
        /// The packet characteristic, without response.
        case packet = 2
        /// The application's buttonless DFU characteristic, with response.
        case buttonless = 3
    }

    /// What a transfer is sending.
    public enum Object: Int32, Sendable {
        case initPacket = 0
        case firmware = 1
    }

    /// What the link is to do, or to say, in order.
    public enum Step: Equatable, Sendable {
        /// Make this write, then `written(id:ok:)`. One at a time.
        case write(id: UInt32, channel: Channel, bytes: Data)
        case progress(object: Object, sent: Int, total: Int)
        /// For the person watching.
        case status(String)
        /// Protocol detail: an object sent again, a frame ignored.
        case log(String)
        case finished(VerisenseDfuOutcome)
    }

    private let d: OpaquePointer

    /// One attempt at sending a package's init packet and image. `pingId` is the PING's id over USB.
    /// `objectAttempts` (how often an object is sent before its CRC's failing ends the attempt) and
    /// `requestTimeoutMs` (how long a request may go unanswered) take the library's for 0.
    public init(
        transport: Transport, initPacket: Data, image: Data, pingId: UInt8 = 0, objectAttempts: UInt32 = 0,
        requestTimeoutMs: UInt32 = 0
    ) {
        let (kind, writeSize, gap): (Int32, UInt32, UInt32) =
            switch transport {
            case .serial: (SHIMMER_VERISENSE_DFU_SERIAL, 0, 0)
            case .ble(let writeSize, let packetGapMs): (SHIMMER_VERISENSE_DFU_BLE, writeSize, packetGapMs)
            }
        let handle = withBytes(initPacket) { ip, il in
            withBytes(image) { mp, ml in
                shimmer_logandstream_verisense_dfu_new(
                    kind, writeSize, gap, ip, il, mp, ml, UInt32(pingId), objectAttempts, requestTimeoutMs)
            }
        }
        guard let handle else {
            preconditionFailure("the shimmer-logandstream library could not make a firmware update")
        }
        d = handle
    }

    private init(handle: OpaquePointer) {
        d = handle
    }

    /// The buttonless entry into the bootloader over BLE: started once the buttonless characteristic
    /// is found and its indications are on; done when the unit answers Success, or drops the link
    /// after the write. `cancel` does nothing.
    public static func buttonless() -> VerisenseDfu {
        guard let handle = shimmer_logandstream_verisense_dfu_new_buttonless() else {
            preconditionFailure("the shimmer-logandstream library could not make a buttonless entry")
        }
        return VerisenseDfu(handle: handle)
    }

    deinit {
        shimmer_logandstream_verisense_dfu_free(d)
    }

    /// Whether this reply's header, to WRITE_DFU_MODE over USB, says the unit cannot take its update
    /// there (a NACK of DFU_MODE, from a unit on bootloader v2): it goes over BLE instead.
    public static func usbDfuRefused(header: UInt8) -> Bool {
        shimmer_logandstream_verisense_usb_dfu_refused(Int32(header)) == 1
    }

    /// The link is open: the attempt starts.
    public func start(_ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_logandstream_verisense_dfu_start(d, monotonicMs))
    }

    /// Bytes from the link: over USB, the port's bytes in any pieces; over BLE, one notification or
    /// indication.
    public func received(_ bytes: Data, _ monotonicMs: UInt64) throws -> [Step] {
        try steps(withBytes(bytes) { shimmer_logandstream_verisense_dfu_received(d, $0, $1, monotonicMs) })
    }

    /// The write `id` was made, or failed.
    public func written(id: UInt32, ok: Bool, _ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_logandstream_verisense_dfu_written(d, id, ok ? 1 : 0, monotonicMs))
    }

    /// The link went, not at the update's asking.
    public func linkLost(_ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_logandstream_verisense_dfu_link_lost(d, monotonicMs))
    }

    /// Stops the attempt; the bootloader keeps what it has executed.
    public func cancel(_ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_logandstream_verisense_dfu_cancel(d, monotonicMs))
    }

    /// The deadline has come.
    public func tick(_ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_logandstream_verisense_dfu_tick(d, monotonicMs))
    }

    /// When to `tick`, on the monotonic clock; nil for no deadline.
    public var nextDeadline: UInt64? {
        let t = shimmer_logandstream_verisense_dfu_next_deadline(d)
        return t < 0 ? nil : UInt64(t)
    }

    /// The most bytes in one write of an object's data; 0 before the bootloader's MTU over USB, and
    /// for the buttonless entry.
    public var writeSize: Int {
        Int(shimmer_logandstream_verisense_dfu_write_size(d))
    }

    private func steps(_ code: Int32) throws -> [Step] {
        try check(code)
        var out: [Step] = []
        var count: UInt32 = 0
        while case let kind = shimmer_logandstream_verisense_dfu_next_step(d), kind != SHIMMER_VERISENSE_DFU_STEP_NONE {
            let v = doubles(shimmer_logandstream_verisense_dfu_step_values(d, &count), count)
            let at = { (i: Int) -> Double in i < v.count ? v[i] : .nan }
            let text = string(shimmer_logandstream_verisense_dfu_step_text(d)) ?? ""
            switch kind {
            case SHIMMER_VERISENSE_DFU_STEP_WRITE:
                let bytes = data(shimmer_logandstream_verisense_dfu_step_bytes(d, &count), count)
                guard let channel = Channel(rawValue: Int32(at(1))) else { throw LogAndStreamError.unknownEvent(kind) }
                out.append(.write(id: UInt32(at(0)), channel: channel, bytes: bytes))
            case SHIMMER_VERISENSE_DFU_STEP_PROGRESS:
                guard let object = Object(rawValue: Int32(at(0))) else { throw LogAndStreamError.unknownEvent(kind) }
                out.append(.progress(object: object, sent: Int(at(1)), total: Int(at(2))))
            case SHIMMER_VERISENSE_DFU_STEP_STATUS: out.append(.status(text))
            case SHIMMER_VERISENSE_DFU_STEP_LOG: out.append(.log(text))
            case SHIMMER_VERISENSE_DFU_STEP_FINISHED:
                out.append(
                    .finished(
                        VerisenseDfuOutcome(
                            complete: at(0) == 1, cancelled: at(1) == 1, transient: at(2) == 1,
                            result: at(3) < 0 ? nil : UInt8(at(3)), extendedError: at(4) < 0 ? nil : UInt8(at(4)),
                            firmwareBytes: Int(at(5)), message: text)))
            default:
                throw LogAndStreamError.unknownEvent(kind)
            }
        }
        return out
    }
}

/// Whether to make another attempt at entering DFU mode or at a transfer, after one finishes: only
/// after one worth another (`VerisenseDfuOutcome.transient`), and only `total` times in all.
///
/// Not thread-safe: one thread (or one actor) at a time.
public final class VerisenseDfuAttempts {
    /// What a run of attempts is at.
    public enum Stage: Int32, Sendable {
        /// The buttonless entry: drop the link altogether and connect again before another.
        case enterDfuMode = 0
        /// A transfer: connect to the bootloader again, which resumes where it is.
        case transfer = 1
    }

    /// Another attempt to make.
    public struct Retry: Equatable, Sendable {
        /// The attempt about to be made: 2 after the first failed.
        public var attempt: UInt32
        public var delayMs: UInt64
        /// What a person watching is told.
        public var status: String
    }

    /// The attempts a host makes by default, the first included.
    public static let defaultTotal = UInt32(SHIMMER_VERISENSE_DFU_ATTEMPTS)

    private let a: OpaquePointer

    /// `total` attempts, the first included; at least 1.
    public init(stage: Stage, total: UInt32 = VerisenseDfuAttempts.defaultTotal) {
        guard let a = shimmer_logandstream_verisense_dfu_attempts_new(stage.rawValue, total) else {
            preconditionFailure("the shimmer-logandstream library could not make a run of attempts")
        }
        self.a = a
    }

    deinit {
        shimmer_logandstream_verisense_dfu_attempts_free(a)
    }

    public var total: UInt32 { shimmer_logandstream_verisense_dfu_attempts_total(a) }

    /// The attempt being made: 1 at first.
    public var attempt: UInt32 { shimmer_logandstream_verisense_dfu_attempts_attempt(a) }

    /// The attempt just made ended so: another to make, or nil.
    public func failed(_ outcome: VerisenseDfuOutcome) -> Retry? {
        let next = shimmer_logandstream_verisense_dfu_attempts_failed(
            a, outcome.complete ? 1 : 0, outcome.cancelled ? 1 : 0, outcome.transient ? 1 : 0)
        if next == 0 { return nil }
        return Retry(
            attempt: next, delayMs: UInt64(SHIMMER_VERISENSE_DFU_RETRY_DELAY_MS),
            status: string(shimmer_logandstream_verisense_dfu_attempts_status(a)) ?? "")
    }
}

// MARK: - The calibration blob

/// A Verisense's calibration blob: each inertial sensor's calibration at each of its ranges, as the
/// device holds it and gives it to a host (from firmware v2.00.004: `firmwareHasBlob`), read by the
/// shimmer-logandstream library through its C ABI. Read from the device's bytes (`init(_:)`), or the
/// one the firmware seeds for a board and firmware (`init(seedFor:)`). `bytes` are the same bytes it
/// was read from, to write back. Set on a `VerisenseDataStream` (`setCalibration`) or given to
/// `VerisenseDataFile.read`, it calibrates their inertial sensors' samples with the device's own
/// calibration, each sensor's default where it has no block at the sensor's range.
public final class VerisenseCalibration {
    /// The calibration sensors' IDs (SHIMMER_VERISENSE_CALIBRATION_*).
    public static let lsm6dsvAccel = UInt16(SHIMMER_VERISENSE_CALIBRATION_LSM6DSV_ACCEL)
    public static let lsm6dsvGyro = UInt16(SHIMMER_VERISENSE_CALIBRATION_LSM6DSV_GYRO)
    public static let lis2dw12Accel = UInt16(SHIMMER_VERISENSE_CALIBRATION_LIS2DW12_ACCEL)
    public static let lsm6ds3Accel = UInt16(SHIMMER_VERISENSE_CALIBRATION_LSM6DS3_ACCEL)
    public static let lsm6ds3Gyro = UInt16(SHIMMER_VERISENSE_CALIBRATION_LSM6DS3_GYRO)
    public static let lis2mdlMag = UInt16(SHIMMER_VERISENSE_CALIBRATION_LIS2MDL_MAG)

    /// The blob's header.
    public struct Header: Equatable, Sendable {
        public var formatVersion: Int
        /// The board and firmware that wrote it.
        public var board: VerisenseBoard
        public var reserved: Int
    }

    /// A calibration sensor's calibration at one range.
    public struct Block: Equatable, Sendable {
        public var sensorId: UInt16
        public var range: Int
        /// 0 unknown, 1 poor, 2 ok, 3 good.
        public var quality: Int
        /// When it was calibrated, seconds since 1970; 0 for a default the firmware seeded.
        public var timeS: UInt64
        /// An inertial sensor's 60 bytes, or any other kept as it is.
        public var data: Data
    }

    /// An inertial sensor's calibration at one range, each value the float32 the blob holds.
    public struct Imu: Equatable, Sendable {
        public var bias: [Double]
        public var sensitivity: [Double]
        /// Row by row: 9 values.
        public var alignment: [Double]
    }

    /// The core's handle, for a stream and files.
    let c: OpaquePointer

    private init() {
        guard let c = shimmer_logandstream_verisense_calibration_new() else {
            preconditionFailure("the shimmer-logandstream library could not make a calibration")
        }
        self.c = c
    }

    /// Reads a blob as the device gave it. Throws `LogAndStreamError.refused` with why where its
    /// lengths do not add up.
    public convenience init(_ blob: Data) throws {
        self.init()
        let code = withBytes(blob) { shimmer_logandstream_verisense_calibration_parse(c, $0, $1) }
        if code == SHIMMER_ERROR_REFUSED {
            throw LogAndStreamError.refused(string(shimmer_logandstream_verisense_calibration_refusal(c)) ?? "")
        }
        try check(code)
    }

    /// The blob the firmware seeds for this board and firmware where its EEPROM holds none. Throws
    /// `LogAndStreamError.refusedCall` for numbers past their fields.
    public convenience init(seedFor board: VerisenseBoard) throws {
        self.init()
        try check(
            shimmer_logandstream_verisense_calibration_seed(
                c, UInt32(clamping: board.hardwareMajor), UInt32(clamping: board.hardwareMinor),
                UInt32(clamping: board.firmwareMajor), UInt32(clamping: board.firmwareMinor),
                UInt32(clamping: board.firmwareInternal)))
    }

    deinit {
        shimmer_logandstream_verisense_calibration_free(c)
    }

    /// The blob's bytes, as the device holds them and takes them back.
    public var bytes: Data {
        var count: UInt32 = 0
        return data(shimmer_logandstream_verisense_calibration_bytes(c, &count), count)
    }

    public var header: Header {
        var count: UInt32 = 0
        let v = doubles(shimmer_logandstream_verisense_calibration_values(c, &count), count)
        let at = { (i: Int) -> Int in i < v.count ? Int(v[i]) : 0 }
        return Header(
            formatVersion: at(0),
            board: VerisenseBoard(
                hardwareMajor: at(1), hardwareMinor: at(2), firmwareMajor: at(3), firmwareMinor: at(4),
                firmwareInternal: at(5)),
            reserved: at(6))
    }

    public var blocks: [Block] {
        (0..<shimmer_logandstream_verisense_calibration_block_count(c)).map { i -> Block in
            var count: UInt32 = 0
            let v = doubles(shimmer_logandstream_verisense_calibration_block_values(c, i, &count), count)
            let bytes = data(shimmer_logandstream_verisense_calibration_block_data(c, i, &count), count)
            return Block(sensorId: UInt16(v[0]), range: Int(v[1]), quality: Int(v[2]), timeS: UInt64(v[3]), data: bytes)
        }
    }

    /// A calibration sensor's calibration at a range, as the firmware finds it; nil where the blob
    /// has none.
    public func imu(sensorId: UInt16, range: Int) -> Imu? {
        var count: UInt32 = 0
        guard range >= 0,
            let values = shimmer_logandstream_verisense_calibration_imu(c, UInt32(sensorId), UInt32(range), &count)
        else { return nil }
        let v = doubles(values, count)
        return Imu(bias: Array(v[0..<3]), sensitivity: Array(v[3..<6]), alignment: Array(v[6..<15]))
    }

    /// A blob's CRC-16/CCITT, all of its bytes: the calibration's version, which each payload the
    /// device logs carries.
    public static func crc(_ blob: Data) -> UInt16 {
        UInt16(truncatingIfNeeded: withBytes(blob) { shimmer_logandstream_verisense_calibration_crc($0, $1) })
    }

    /// The calibration sensors a board's blob holds, in the blob's order.
    public static func sensors(hardwareMajor: Int, hardwareMinor: Int) -> [UInt16] {
        let major = UInt32(clamping: hardwareMajor), minor = UInt32(clamping: hardwareMinor)
        return (0..<shimmer_logandstream_verisense_calibration_sensor_count(major, minor)).map {
            UInt16(shimmer_logandstream_verisense_calibration_sensor(major, minor, $0))
        }
    }

    /// Whether this firmware has the blob (from v2.00.004).
    public static func firmwareHasBlob(major: Int, minor: Int, internal: Int) -> Bool {
        shimmer_logandstream_verisense_calibration_firmware_has_blob(
            UInt32(clamping: major), UInt32(clamping: minor), UInt32(clamping: `internal`)) == 1
    }
}
