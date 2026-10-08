import CShimmerLogAndStream
import Dispatch
import Foundation

/// The Shimmer LogAndStream protocol (Shimmer3 from LogAndStream v1.01.003, and Shimmer3R) and the
/// device model behind it, from the shimmer-logandstream library: the same implementation every
/// platform uses, here through its C interface.
///
/// The host owns the transport and the clocks. It calls `connect` once the link is open, passes
/// every received chunk to `receive`, and calls `tick` when `nextDeadline` is due. Each call returns
/// what to write to the device and the events to deliver. Nothing here blocks, starts a thread or
/// calls back into the host.
///
/// Every call takes the time on two clocks: `monotonicMs` from a clock that never jumps
/// (`monotonicNowMs()`), which the timeouts use, and `wallMs` from the wall clock (`wallNowMs()`),
/// which sets the device's clock and stamps each sample.
///
/// Not thread-safe: one thread at a time. One object serves one link; the library's protocol is
/// freed with it.
public final class LogAndStreamProtocol {

    public enum State: Int32, CustomStringConvertible {
        case disconnected = 0
        case connecting = 1
        case ready = 2
        case starting = 3
        case streaming = 4
        case stopping = 5
        case failed = 6
        /// The data-rate test is running (`startDataRateTest`).
        case testing = 7

        /// The name the C interface and the conformance traces use, e.g. "READY".
        public var description: String {
            switch self {
            case .disconnected: return "DISCONNECTED"
            case .connecting: return "CONNECTING"
            case .ready: return "READY"
            case .starting: return "STARTING"
            case .streaming: return "STREAMING"
            case .stopping: return "STOPPING"
            case .failed: return "FAILED"
            case .testing: return "TESTING"
            }
        }
    }

    /// The version of the C interface this binding is written for.
    public static let abiVersion: UInt32 = 2

    /// The version of the C interface of the library linked in.
    public static var libraryAbiVersion: UInt32 {
        shimmer_logandstream_abi_version()
    }

    /// The core library's version, e.g. "0.1.0".
    public static var libraryVersion: String {
        String(cString: shimmer_logandstream_version())
    }

    /// Milliseconds on a clock that never jumps, for the `monotonicMs` arguments.
    public static func monotonicNowMs() -> UInt64 {
        DispatchTime.now().uptimeNanoseconds / 1_000_000
    }

    /// Milliseconds since the Unix epoch, for the `wallMs` arguments.
    public static func wallNowMs() -> UInt64 {
        UInt64(Date().timeIntervalSince1970 * 1000)
    }

    private let handle: OpaquePointer
    /// The columns of every sample, in the order of a sample's values; known from the INITIALISED
    /// event on, and fixed from then on. Empty before.
    public private(set) var channels: [Channel] = []

    public init() {
        handle = shimmer_logandstream_new()
    }

    deinit {
        shimmer_logandstream_free(handle)
    }

    // MARK: Calls from the host

    /// Call once the link is open. The handshake starts from `tick` once the link is quiet.
    @discardableResult
    public func connect(monotonicMs: UInt64, wallMs: UInt64) throws -> Output {
        try check(shimmer_logandstream_connect(handle, monotonicMs, wallMs))
        return try drain()
    }

    /// Bytes received from the device, in the order they arrived.
    @discardableResult
    public func receive(_ bytes: [UInt8], monotonicMs: UInt64, wallMs: UInt64) throws -> Output {
        let code = bytes.withUnsafeBufferPointer {
            shimmer_logandstream_receive(handle, $0.baseAddress, UInt32($0.count), monotonicMs, wallMs)
        }
        try check(code)
        return try drain()
    }

    /// Starts the handshake once the link is quiet, and fires a command timeout if one is due.
    @discardableResult
    public func tick(monotonicMs: UInt64, wallMs: UInt64) throws -> Output {
        try check(shimmer_logandstream_tick(handle, monotonicMs, wallMs))
        return try drain()
    }

    @discardableResult
    public func startStreaming(monotonicMs: UInt64, wallMs: UInt64) throws -> Output {
        try check(shimmer_logandstream_start_streaming(handle, monotonicMs, wallMs))
        return try drain()
    }

    @discardableResult
    public func stopStreaming(monotonicMs: UInt64, wallMs: UInt64) throws -> Output {
        try check(shimmer_logandstream_stop_streaming(handle, monotonicMs, wallMs))
        return try drain()
    }

    /// Runs the firmware's data-rate test for `durationMs`, from `ready`: the device sends test
    /// packets as fast as the link carries them, and the core counts what arrives, to measure the
    /// link itself. The state is `testing` meanwhile. `dataRateProgress` events come every 250 ms,
    /// then exactly one `dataRateResult`, and the state is `ready` again. The device refuses the
    /// test while it is logging to its SD card: a result that is not complete.
    @discardableResult
    public func startDataRateTest(durationMs: UInt32, monotonicMs: UInt64, wallMs: UInt64) throws -> Output {
        try check(shimmer_logandstream_start_data_rate_test(handle, durationMs, monotonicMs, wallMs))
        return try drain()
    }

    /// The host lost the link. The protocol then stays `disconnected`.
    @discardableResult
    public func linkLost(_ reason: String, monotonicMs: UInt64, wallMs: UInt64) throws -> Output {
        try check(shimmer_logandstream_link_lost(handle, reason, monotonicMs, wallMs))
        return try drain()
    }

    // MARK: Queries

    /// The state; `failed` also once the library has failed internally.
    public var state: State {
        State(rawValue: shimmer_logandstream_state(handle)) ?? .failed
    }

    /// When the host should next call `tick`, on the monotonic clock; nil if nothing is pending.
    public var nextDeadline: UInt64? {
        let deadline = shimmer_logandstream_next_deadline(handle)
        return deadline < 0 ? nil : UInt64(deadline)
    }

    /// The sampling rate in Hz, from the handshake; NaN before.
    public var samplingRate: Double {
        shimmer_logandstream_sampling_rate(handle)
    }

    /// Where a channel is in a sample's values, or nil.
    public func channelIndex(name: String, format: Channel.Format) -> Int? {
        channels.firstIndex { $0.name == name && $0.format == format }
    }

    // MARK: Internals

    // The C interface's codes (include/shimmer_logandstream.h).
    private static let errorInternal: Int32 = -2
    private static let eventNone: Int32 = 0
    private static let eventStateChanged: Int32 = 1
    private static let eventInitialised: Int32 = 2
    private static let eventSample: Int32 = 3
    private static let eventError: Int32 = 4
    private static let eventDiscarded: Int32 = 5
    private static let eventLinkLost: Int32 = 6
    private static let eventDataRateProgress: Int32 = 7
    private static let eventDataRateResult: Int32 = 8
    private static let formatCalibrated: Int32 = 0

    private func check(_ code: Int32) throws {
        if code == Self.errorInternal {
            throw LogAndStreamError.internalFailure
        }
        if code < 0 {
            throw LogAndStreamError.refused(code)
        }
    }

    /// Everything the last call produced: every write, then every event.
    private func drain() throws -> Output {
        var len: UInt32 = 0
        var writes: [[UInt8]] = []
        while let write = shimmer_logandstream_next_write(handle, &len) {
            writes.append(Self.copy(write, len))
        }
        var events: [Event] = []
        while true {
            let kind = shimmer_logandstream_next_event(handle)
            if kind == Self.eventNone {
                break
            }
            events.append(try event(kind))
        }
        return Output(writes: writes, events: events)
    }

    private func event(_ kind: Int32) throws -> Event {
        var len: UInt32 = 0
        switch kind {
        case Self.eventStateChanged:
            guard let state = State(rawValue: shimmer_logandstream_event_state(handle)) else {
                throw LogAndStreamError.internalFailure
            }
            return .stateChanged(state)
        case Self.eventInitialised:
            channels = readChannels()
            return .initialised(eventText())
        case Self.eventSample:
            let values = eventValues()
            let packet = shimmer_logandstream_event_packet(handle, &len)
            return .sample(values: values, packet: Self.copy(packet, len))
        case Self.eventError:
            return .error(eventText())
        case Self.eventDiscarded:
            return .discarded(eventText())
        case Self.eventLinkLost:
            return .linkLost(eventText())
        case Self.eventDataRateProgress:
            return .dataRateProgress(DataRate(values: eventValues()))
        case Self.eventDataRateResult:
            return .dataRateResult(DataRate(values: eventValues()), message: eventText())
        default:
            throw LogAndStreamError.unknownEvent(kind)
        }
    }

    private func readChannels() -> [Channel] {
        let count = shimmer_logandstream_channel_count(handle)
        return (0..<count).map { i in
            Channel(name: Self.text(shimmer_logandstream_channel_name(handle, i)),
                    format: shimmer_logandstream_channel_format(handle, i) == Self.formatCalibrated ? .calibrated : .raw,
                    units: Self.text(shimmer_logandstream_channel_units(handle, i)))
        }
    }

    private func eventText() -> String {
        Self.text(shimmer_logandstream_event_text(handle))
    }

    private func eventValues() -> [Double] {
        var count: UInt32 = 0
        let values = shimmer_logandstream_event_values(handle, &count)
        return Self.copy(values, count)
    }

    private static func text(_ p: UnsafePointer<CChar>?) -> String {
        p.map { String(cString: $0) } ?? ""
    }

    /// The library's memory is only valid until the next call: copy it.
    private static func copy<T>(_ p: UnsafePointer<T>?, _ count: UInt32) -> [T] {
        guard let p = p else {
            return []
        }
        return Array(UnsafeBufferPointer(start: p, count: Int(count)))
    }
}

/// Why a call into the library failed. A protocol failure (a timeout, an unsupported device) is
/// not one of these: it is an `error` event and the `failed` state.
public enum LogAndStreamError: Error, CustomStringConvertible {
    /// The library failed internally (a bug in the core); this protocol can no longer be used.
    case internalFailure
    /// The library refused the call, with this code.
    case refused(Int32)
    /// The library reported an event this binding does not know.
    case unknownEvent(Int32)

    public var description: String {
        switch self {
        case .internalFailure:
            return "the shimmer-logandstream library failed internally; this protocol can no longer be used"
        case .refused(let code):
            return "the shimmer-logandstream library refused the call (\(code))"
        case .unknownEvent(let kind):
            return "unknown event kind \(kind) from the shimmer-logandstream library"
        }
    }
}
