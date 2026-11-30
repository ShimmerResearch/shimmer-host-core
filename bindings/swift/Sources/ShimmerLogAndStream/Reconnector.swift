import CShimmerLogAndStream
import Foundation

// Reconnecting after a lost link (C ABI 33): the core's reconnect, driven like the protocol, and
// what to send once the link is back.

/// One reconnect after a lost link, from the loss to its outcome, as the shimmer-logandstream
/// library runs it through its C ABI (the header's "Reconnecting after a lost link"). Made when the
/// link is lost; no I/O and no timers of its own: the host passes its monotonic time to every call,
/// calls `tick` at `nextDeadline`, reports how each try it started ended, and does each action the
/// calls return, in order. Each try is a new link and a new protocol. A report about a try that is
/// not the current one is ignored, but an abandoned try that connects anyway is answered with
/// `.closeLateLink`.
///
/// Not thread-safe: one thread (or one actor) at a time.
public final class Reconnector {
    /// When to try reconnecting, and when to stop. All times in milliseconds. The core replaces
    /// what it cannot use: a `backoffFactor` that is not finite or is below 1, and an
    /// `attemptTimeoutMs` of 0, take the default policy's (`init(_:)`).
    public struct Policy: Equatable, Sendable {
        /// Wait before the first try: a device that has just dropped the link takes a moment to
        /// advertise again (BLE) or to accept a new RFCOMM link.
        public var initialDelayMs: UInt64
        /// Wait before the second try. Each later wait is this times `backoffFactor`.
        public var retryDelayMs: UInt64
        /// How much longer each wait is than the one before. 1 keeps them equal.
        public var backoffFactor: Double
        /// The longest wait between tries.
        public var maxDelayMs: UInt64
        /// How long one try may take before it is abandoned.
        public var attemptTimeoutMs: UInt64
        /// After abandoning a try, how long to wait for the host to report it over before the next
        /// one is due. A try that still holds the link would make the next fail.
        public var settleMs: UInt64
        /// Stop after this many tries; nil (or 0) until cancelled.
        public var maxAttempts: UInt32?
        /// Stop once the next try would start later than this after the link was lost; nil (or 0)
        /// for no limit.
        public var maxDurationMs: UInt64?

        public init(
            initialDelayMs: UInt64, retryDelayMs: UInt64, backoffFactor: Double, maxDelayMs: UInt64,
            attemptTimeoutMs: UInt64, settleMs: UInt64, maxAttempts: UInt32? = nil, maxDurationMs: UInt64? = nil
        ) {
            self.initialDelayMs = initialDelayMs
            self.retryDelayMs = retryDelayMs
            self.backoffFactor = backoffFactor
            self.maxDelayMs = maxDelayMs
            self.attemptTimeoutMs = attemptTimeoutMs
            self.settleMs = settleMs
            self.maxAttempts = maxAttempts
            self.maxDurationMs = maxDurationMs
        }
    }

    /// Why a try was abandoned.
    public enum AbandonReason: Hashable, Sendable {
        /// It overran `Policy.attemptTimeoutMs`.
        case timeout
        /// The host cancelled the reconnect.
        case cancelled
    }

    /// How a reconnect ended.
    public enum Outcome: Hashable, Sendable {
        case connected, cancelled, gaveUp
    }

    /// What the host is to do, in order.
    public enum Action: Equatable, Sendable {
        /// Start this try: open a new link to the same device and run the handshake, then
        /// `attemptSucceeded` or `attemptFailed` with this attempt.
        case startAttempt(attempt: UInt32)
        /// Stop this try and release what it holds (for BLE, disconnect the device, which ends a
        /// connect still pending); then `attemptFailed` once it has unwound.
        case abandonAttempt(attempt: UInt32, reason: AbandonReason)
        /// This try failed: `timedOut` if it was abandoned for overrunning; `nextDelayMs` how long
        /// until the next try, nil when giving up.
        case attemptFailed(attempt: UInt32, timedOut: Bool, nextDelayMs: UInt64?)
        /// This try, already abandoned, connected anyway: close that link.
        case closeLateLink(attempt: UInt32)
        /// The reconnect is over.
        case finished(Outcome)
    }

    private let r: OpaquePointer

    /// A reconnect with the core's default policy, the link lost at `monotonicMs`: tries at 1 s,
    /// then 2, 4, 8 and every 15 s after that, each allowed 30 s, a 5 s settle after an abandoned
    /// try, until cancelled.
    public init(_ monotonicMs: UInt64) {
        guard let r = shimmer_logandstream_reconnector_new(monotonicMs) else {
            preconditionFailure("the shimmer-logandstream library could not make a reconnect")
        }
        self.r = r
    }

    /// A reconnect with `policy`, the link lost at `monotonicMs`.
    public init(policy: Policy, _ monotonicMs: UInt64) {
        guard
            let r = shimmer_logandstream_reconnector_new_with_policy(
                policy.initialDelayMs, policy.retryDelayMs, policy.backoffFactor, policy.maxDelayMs,
                policy.attemptTimeoutMs, policy.settleMs, policy.maxAttempts.map { Int64($0) } ?? -1,
                policy.maxDurationMs.map { Int64(clamping: $0) } ?? -1, monotonicMs)
        else {
            preconditionFailure("the shimmer-logandstream library could not make a reconnect")
        }
        self.r = r
    }

    deinit {
        shimmer_logandstream_reconnector_free(r)
    }

    /// The monotonic time has reached `nextDeadline`: a try that is due starts, one that overran
    /// is abandoned.
    public func tick(_ monotonicMs: UInt64) throws -> [Action] {
        try actions(shimmer_logandstream_reconnector_tick(r, monotonicMs))
    }

    /// This try connected and finished its handshake.
    public func attemptSucceeded(attempt: UInt32, _ monotonicMs: UInt64) throws -> [Action] {
        try actions(shimmer_logandstream_reconnector_attempt_succeeded(r, attempt, monotonicMs))
    }

    /// This try failed, or, once abandoned, has unwound.
    public func attemptFailed(attempt: UInt32, _ monotonicMs: UInt64) throws -> [Action] {
        try actions(shimmer_logandstream_reconnector_attempt_failed(r, attempt, monotonicMs))
    }

    /// The host stops reconnecting: a try under way is abandoned, and the reconnect ends cancelled.
    public func cancel() throws -> [Action] {
        try actions(shimmer_logandstream_reconnector_cancel(r))
    }

    /// When to `tick`, on the monotonic clock; nil when nothing is due (a try under way that has
    /// not overrun, or the reconnect over).
    public var nextDeadline: UInt64? {
        let d = shimmer_logandstream_reconnector_next_deadline(r)
        return d < 0 ? nil : UInt64(d)
    }

    private func actions(_ code: Int32) throws -> [Action] {
        try check(code)
        var out: [Action] = []
        var count: UInt32 = 0
        while case let kind = shimmer_logandstream_reconnector_next_action(r), kind != SHIMMER_RECONNECT_ACTION_NONE {
            let v = doubles(shimmer_logandstream_reconnector_action_values(r, &count), count)
            let at = { (i: Int) -> Double in i < v.count && v[i].isFinite ? v[i] : 0 }
            let attempt = UInt32(at(0))
            switch kind {
            case SHIMMER_RECONNECT_ACTION_START_ATTEMPT: out.append(.startAttempt(attempt: attempt))
            case SHIMMER_RECONNECT_ACTION_ABANDON_ATTEMPT:
                let reason: AbandonReason
                switch Int32(at(1)) {
                case SHIMMER_RECONNECT_ABANDONED_TIMEOUT: reason = .timeout
                case SHIMMER_RECONNECT_ABANDONED_CANCELLED: reason = .cancelled
                case let other: throw LogAndStreamError.unknownEvent(other)
                }
                out.append(.abandonAttempt(attempt: attempt, reason: reason))
            case SHIMMER_RECONNECT_ACTION_ATTEMPT_FAILED:
                // -1 for none; NaN is not >= 0 either.
                let next: UInt64? = v.count > 2 && v[2] >= 0 ? UInt64(v[2]) : nil
                out.append(.attemptFailed(attempt: attempt, timedOut: at(1) == 1, nextDelayMs: next))
            case SHIMMER_RECONNECT_ACTION_CLOSE_LATE_LINK: out.append(.closeLateLink(attempt: attempt))
            case SHIMMER_RECONNECT_ACTION_FINISHED:
                let outcome: Outcome
                switch Int32(at(1)) {
                case SHIMMER_RECONNECT_OUTCOME_CONNECTED: outcome = .connected
                case SHIMMER_RECONNECT_OUTCOME_CANCELLED: outcome = .cancelled
                case SHIMMER_RECONNECT_OUTCOME_GAVE_UP: outcome = .gaveUp
                case let other: throw LogAndStreamError.unknownEvent(other)
                }
                out.append(.finished(outcome))
            default:
                throw LogAndStreamError.unknownEvent(kind)
            }
        }
        return out
    }
}

/// What to send once the link is back (`planStreamResume`).
public enum StreamResumeAction: Hashable, Sendable {
    /// Nothing: no stream to put back, or it never stopped.
    case none
    /// Start streaming: the log, if there was one, went on.
    case startStreaming
    /// Start streaming and logging: the log ended too.
    case startStreamingAndLogging
}

/// What to send to a Shimmer3 or Shimmer3R once reconnected, to put back what was running when the
/// link was lost (C ABI 33). The firmware stops the stream on a lost link and leaves an SD log
/// running, so a stream comes back as a stream, and as stream and log only when the status read
/// after the reconnect says the log ended too; with no status it never starts a second log.
/// Before: whether the device was streaming to this host and logging to its SD card. After, as the
/// status read once the link is back says: nil for unknown, and both nil for no status. A Verisense
/// has no SD log in this sense: pass false. Any answer this binding does not know is taken as
/// `.none`, which sends nothing.
public func planStreamResume(
    streamingBefore: Bool, sdLoggingBefore: Bool, streamingAfter: Bool? = nil, sdLoggingAfter: Bool? = nil
) -> StreamResumeAction {
    let after = { (known: Bool?) -> Int32 in known.map { $0 ? 1 : 0 } ?? -1 }
    switch shimmer_logandstream_plan_stream_resume(
        streamingBefore ? 1 : 0, sdLoggingBefore ? 1 : 0, after(streamingAfter), after(sdLoggingAfter))
    {
    case SHIMMER_STREAM_RESUME_START_STREAMING: return .startStreaming
    case SHIMMER_STREAM_RESUME_START_STREAMING_AND_LOGGING: return .startStreamingAndLogging
    default: return .none
    }
}
