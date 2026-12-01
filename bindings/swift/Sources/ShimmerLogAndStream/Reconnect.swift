import CShimmerLogAndStream
import Foundation

/// When to try reconnecting, and when to stop (C ABI 30). Times in milliseconds; what is left out
/// is the library's default: tries at 1 s, then 2, 4, 8 and every 15 s after that, each allowed 30 s,
/// until cancelled.
public struct ReconnectPolicy: Equatable, Sendable {
    /// The wait before the first try: a device that has just dropped the link takes a moment to
    /// advertise again (BLE) or to accept a new RFCOMM link.
    public var initialDelayMs: UInt64 = UInt64(SHIMMER_RECONNECT_DEFAULT_INITIAL_DELAY_MS)
    /// The wait before the second try.
    public var retryDelayMs: UInt64 = UInt64(SHIMMER_RECONNECT_DEFAULT_RETRY_DELAY_MS)
    /// How much longer each later wait is than the one before; 1 keeps them equal.
    public var backoffFactor: Double = SHIMMER_RECONNECT_DEFAULT_BACKOFF_FACTOR
    /// The longest wait between tries.
    public var maxDelayMs: UInt64 = UInt64(SHIMMER_RECONNECT_DEFAULT_MAX_DELAY_MS)
    /// How long one try may take before it is abandoned.
    public var attemptTimeoutMs: UInt64 = UInt64(SHIMMER_RECONNECT_DEFAULT_ATTEMPT_TIMEOUT_MS)
    /// After abandoning a try, how long to wait for it to be reported over before the next is due.
    public var settleMs: UInt64 = UInt64(SHIMMER_RECONNECT_DEFAULT_SETTLE_MS)
    /// Stop after this many tries; 0 until cancelled.
    public var maxAttempts: UInt32 = 0
    /// Stop once the next try would start later than this after the link was lost; 0 for no limit.
    public var maxDurationMs: UInt64 = 0

    public init() {}
}

/// What to send once reconnected (`planStreamResume`).
public enum StreamResume: Equatable, Sendable {
    case none
    case startStreaming
    case startStreamingAndLogging
}

/// What the device was doing for the host when the link was lost. A Verisense has no SD log in this
/// sense: `sdLogging` false.
public struct ActivityAtDrop: Equatable, Sendable {
    public var streaming: Bool
    public var sdLogging: Bool

    public init(streaming: Bool, sdLogging: Bool) {
        self.streaming = streaming
        self.sdLogging = sdLogging
    }
}

private func flag(_ value: Bool?) -> Int32 {
    guard let value else { return -1 }
    return value ? 1 : 0
}

/// What to send to a Shimmer3 or Shimmer3R, once reconnected, to put back what was running when the
/// link was lost: the firmware stops the stream on a lost link and leaves an SD log running.
/// `streaming` and `sdLogging` are what the status read after the handshake says, nil for what it
/// does not say.
public func planStreamResume(
    _ before: ActivityAtDrop, streaming: Bool? = nil, sdLogging: Bool? = nil
) throws -> StreamResume {
    let code = shimmer_logandstream_reconnect_plan_resume(
        flag(before.streaming), flag(before.sdLogging), flag(streaming), flag(sdLogging))
    try check(code)
    switch code {
    case SHIMMER_RECONNECT_RESUME_NONE: return .none
    case SHIMMER_RECONNECT_RESUME_START_STREAMING: return .startStreaming
    default: return .startStreamingAndLogging
    }
}

/// One reconnect, from the lost link to its outcome, as the library plans it. Made when the link is
/// lost: its first try is due `initialDelayMs` later. No I/O and no timers of its own: the host
/// passes its monotonic time (milliseconds) to every call, calls `tick` at `nextDeadline`, and does
/// the steps each call returns, in order (bindings/HOST.md).
///
/// Not thread-safe: one thread (or one actor) at a time.
public final class Reconnector {
    /// Why a try was abandoned.
    public enum AbandonReason: Equatable, Sendable {
        case timeout, cancelled
    }

    /// How a reconnect ended.
    public enum Outcome: Equatable, Sendable {
        case connected, cancelled, gaveUp
    }

    /// What the host does next.
    public enum Step: Equatable, Sendable {
        /// Open a new link to the same device and run the handshake, then `attemptSucceeded` or
        /// `attemptFailed`.
        case start(attempt: UInt32)
        /// Stop this try and release what it holds, then report it over with `attemptFailed`.
        case abandon(attempt: UInt32, reason: AbandonReason)
        /// This try failed. `nextDelayMs` is the wait until the next; nil when giving up.
        case failed(attempt: UInt32, timedOut: Bool, nextDelayMs: UInt64?)
        /// This try, already abandoned, connected anyway: close that link.
        case closeLateLink(attempt: UInt32)
        /// The reconnect is over.
        case finished(Outcome)
    }

    private let r: OpaquePointer

    /// The link was lost at `nowMs`, on the monotonic clock.
    public init(nowMs: UInt64, policy: ReconnectPolicy = ReconnectPolicy()) {
        guard
            let r = shimmer_logandstream_reconnect_new(
                nowMs, policy.initialDelayMs, policy.retryDelayMs, policy.backoffFactor, policy.maxDelayMs,
                policy.attemptTimeoutMs, policy.settleMs, policy.maxAttempts, policy.maxDurationMs)
        else {
            preconditionFailure("the shimmer-logandstream library could not make a reconnect")
        }
        self.r = r
    }

    deinit {
        shimmer_logandstream_reconnect_free(r)
    }

    /// The deadline has come.
    public func tick(_ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_logandstream_reconnect_tick(r, monotonicMs))
    }

    /// Try `attempt` connected and its handshake is done.
    public func attemptSucceeded(_ attempt: UInt32, _ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_logandstream_reconnect_attempt_succeeded(r, attempt, monotonicMs))
    }

    /// Try `attempt` failed, or an abandoned try has unwound.
    public func attemptFailed(_ attempt: UInt32, _ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_logandstream_reconnect_attempt_failed(r, attempt, monotonicMs))
    }

    /// Stops now: a try in progress is abandoned, and the host releases it.
    public func cancel() throws -> [Step] {
        try steps(shimmer_logandstream_reconnect_cancel(r))
    }

    /// When to `tick`, on the monotonic clock; nil once it has ended.
    public var nextDeadline: UInt64? {
        let d = shimmer_logandstream_reconnect_next_deadline(r)
        return d < 0 ? nil : UInt64(d)
    }

    /// Tries started so far.
    public var attempts: UInt32 {
        shimmer_logandstream_reconnect_attempts(r)
    }

    /// How it ended; nil while it is active.
    public var outcome: Outcome? {
        Reconnector.outcome(shimmer_logandstream_reconnect_outcome(r))
    }

    private static func outcome(_ code: Int32) -> Outcome? {
        switch code {
        case SHIMMER_RECONNECT_OUTCOME_CONNECTED: return .connected
        case SHIMMER_RECONNECT_OUTCOME_CANCELLED: return .cancelled
        case SHIMMER_RECONNECT_OUTCOME_GAVE_UP: return .gaveUp
        default: return nil
        }
    }

    private func steps(_ code: Int32) throws -> [Step] {
        try check(code)
        var out: [Step] = []
        while true {
            let kind = shimmer_logandstream_reconnect_next_step(r)
            if kind == SHIMMER_RECONNECT_STEP_NONE { break }
            let attempt = shimmer_logandstream_reconnect_step_attempt(r)
            let stepCode = shimmer_logandstream_reconnect_step_code(r)
            switch kind {
            case SHIMMER_RECONNECT_STEP_START:
                out.append(.start(attempt: attempt))
            case SHIMMER_RECONNECT_STEP_ABANDON:
                out.append(
                    .abandon(
                        attempt: attempt,
                        reason: stepCode == SHIMMER_RECONNECT_ABANDON_TIMEOUT ? .timeout : .cancelled))
            case SHIMMER_RECONNECT_STEP_FAILED:
                let delay = shimmer_logandstream_reconnect_step_delay_ms(r)
                out.append(
                    .failed(attempt: attempt, timedOut: stepCode == 1, nextDelayMs: delay < 0 ? nil : UInt64(delay)))
            case SHIMMER_RECONNECT_STEP_CLOSE_LATE_LINK:
                out.append(.closeLateLink(attempt: attempt))
            case SHIMMER_RECONNECT_STEP_FINISHED:
                out.append(.finished(Reconnector.outcome(stepCode) ?? .gaveUp))
            default:
                break
            }
        }
        return out
    }
}
