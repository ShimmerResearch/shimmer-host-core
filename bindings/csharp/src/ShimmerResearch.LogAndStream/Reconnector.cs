// Reconnecting after a lost link (C ABI 33): the library's Reconnector behind a handle, and
// plan_stream_resume, what to send once the link is back.

using System;
using System.Collections.Generic;
using ShimmerResearch.LogAndStream.Interop;

namespace ShimmerResearch.LogAndStream
{
    /// <summary>
    /// When to try reconnecting after a lost link, and when to stop. All times in milliseconds. A new
    /// one is the library's own policy (<see cref="Default"/>): tries at 1 s, then 2, 4, 8 and every
    /// 15 s after that, each allowed 30 s, a 5 s settle after an abandoned try, until cancelled.
    /// </summary>
    /// <remarks>
    /// The library takes it as the core's <c>ReconnectPolicy::sanitized</c> does: a
    /// <see cref="BackoffFactor"/> that is not finite or is below 1, and an
    /// <see cref="AttemptTimeoutMs"/> of 0, take the default's; a <see cref="MaxAttempts"/> or
    /// <see cref="MaxDurationMs"/> of 0 is no limit, as null is. A negative time or limit is refused
    /// by <see cref="Reconnector(ReconnectPolicy, long)"/>.
    /// </remarks>
    public sealed record ReconnectPolicy
    {
        /// <summary>The library's policy, the one <see cref="Reconnector(long)"/> uses.</summary>
        public static ReconnectPolicy Default { get; } = new ReconnectPolicy();

        /// <summary>The wait before the first try: a device that has just dropped the link takes a moment to advertise again (BLE) or to accept a new RFCOMM link.</summary>
        public long InitialDelayMs { get; init; } = 1000;

        /// <summary>The wait before the second try. Each later wait is this times <see cref="BackoffFactor"/>, to the power of the tries since the second.</summary>
        public long RetryDelayMs { get; init; } = 2000;

        /// <summary>How much longer each wait is than the one before; 1 keeps them equal.</summary>
        public double BackoffFactor { get; init; } = 2.0;

        /// <summary>The longest wait between tries.</summary>
        public long MaxDelayMs { get; init; } = 15000;

        /// <summary>How long one try may take before it is abandoned.</summary>
        public long AttemptTimeoutMs { get; init; } = 30000;

        /// <summary>After abandoning a try, how long to wait for the host to report it over before the next is due: a try that still holds the link would make the next fail.</summary>
        public long SettleMs { get; init; } = 5000;

        /// <summary>Stop after this many tries; null to go on until cancelled.</summary>
        public int? MaxAttempts { get; init; }

        /// <summary>Stop once the next try would start later than this after the link was lost; null for no limit.</summary>
        public long? MaxDurationMs { get; init; }
    }

    /// <summary>What a <see cref="ReconnectAction"/> asks of the host.</summary>
    public enum ReconnectActionKind
    {
        /// <summary>
        /// Start try <see cref="ReconnectAction.Attempt"/>: open a new link to the same device (over BLE
        /// by the platform's id for it, over Classic the same serial port, reopened) and run the
        /// handshake on a new protocol, then report it with <see cref="Reconnector.AttemptSucceeded"/>
        /// or <see cref="Reconnector.AttemptFailed"/>.
        /// </summary>
        StartAttempt = Abi.ReconnectActionStartAttempt,

        /// <summary>
        /// Stop try <see cref="ReconnectAction.Attempt"/> and release what it holds (for BLE, disconnect
        /// the device, which ends a connect still pending); <see cref="ReconnectAction.Reason"/> says
        /// why. Report it over with <see cref="Reconnector.AttemptFailed"/> once it has unwound.
        /// </summary>
        AbandonAttempt = Abi.ReconnectActionAbandonAttempt,

        /// <summary>
        /// Try <see cref="ReconnectAction.Attempt"/> failed: <see cref="ReconnectAction.TimedOut"/> if
        /// it was abandoned for overrunning, and <see cref="ReconnectAction.NextDelayMs"/> how long
        /// until the next try, null when giving up.
        /// </summary>
        AttemptFailed = Abi.ReconnectActionAttemptFailed,

        /// <summary>Try <see cref="ReconnectAction.Attempt"/>, already abandoned, connected anyway: close that link.</summary>
        CloseLateLink = Abi.ReconnectActionCloseLateLink,

        /// <summary>The reconnect is over: <see cref="ReconnectAction.Outcome"/> says how.</summary>
        Finished = Abi.ReconnectActionFinished,
    }

    /// <summary>Why a try was abandoned.</summary>
    public enum AbandonReason
    {
        /// <summary>It overran the policy's <see cref="ReconnectPolicy.AttemptTimeoutMs"/>.</summary>
        Timeout = Abi.ReconnectAbandonedTimeout,
        /// <summary>The host cancelled the reconnect.</summary>
        Cancelled = Abi.ReconnectAbandonedCancelled,
    }

    /// <summary>How a reconnect ended.</summary>
    public enum ReconnectOutcome
    {
        /// <summary>A try connected and finished its handshake.</summary>
        Connected = Abi.ReconnectOutcomeConnected,
        /// <summary>The host cancelled it.</summary>
        Cancelled = Abi.ReconnectOutcomeCancelled,
        /// <summary>The policy's limit on tries or on time ran out.</summary>
        GaveUp = Abi.ReconnectOutcomeGaveUp,
    }

    /// <summary>What to send to a Shimmer3 or Shimmer3R once reconnected (<see cref="Reconnector.PlanStreamResume(bool, bool, bool?, bool?)"/>).</summary>
    public enum StreamResumeAction
    {
        /// <summary>Nothing: it was not streaming, or it still is.</summary>
        None = Abi.StreamResumeNone,
        /// <summary>Start streaming.</summary>
        StartStreaming = Abi.StreamResumeStartStreaming,
        /// <summary>Start streaming and logging: the log ended with the link.</summary>
        StartStreamingAndLogging = Abi.StreamResumeStartStreamingAndLogging,
    }

    /// <summary>One thing for the host to do, in the order a <see cref="Reconnector"/> call returns them. <see cref="Kind"/> says which properties it has.</summary>
    public sealed record ReconnectAction(ReconnectActionKind Kind)
    {
        /// <summary>The try it is about, from 1; 0 for <see cref="ReconnectActionKind.Finished"/>.</summary>
        public int Attempt { get; init; }

        /// <summary><see cref="ReconnectActionKind.AbandonAttempt"/>'s: why the try was abandoned.</summary>
        public AbandonReason? Reason { get; init; }

        /// <summary><see cref="ReconnectActionKind.AttemptFailed"/>'s: true for a try abandoned for overrunning, false for one the host reported failed.</summary>
        public bool TimedOut { get; init; }

        /// <summary><see cref="ReconnectActionKind.AttemptFailed"/>'s: how long until the next try is due; null when giving up, a <see cref="ReconnectOutcome.GaveUp"/> following.</summary>
        public long? NextDelayMs { get; init; }

        /// <summary><see cref="ReconnectActionKind.Finished"/>'s: how the reconnect ended.</summary>
        public ReconnectOutcome? Outcome { get; init; }
    }

    /// <summary>
    /// One reconnect after a lost link, from the loss to its outcome, as the library runs it: when to
    /// try, when a try has overrun, when to give up; and, once back, what to send
    /// (<see cref="PlanStreamResume(bool, bool, bool?, bool?)"/>).
    /// </summary>
    /// <remarks>
    /// Made when the link is lost: only a loss counts, never the host's own close. No I/O and no timers
    /// of its own: the host passes its monotonic time (<see cref="Library.MonotonicMs"/>) to every
    /// call, calls <see cref="Tick"/> at <see cref="NextDeadline"/>, reports how each try it started
    /// ended, and acts on the actions each call returns, in order. Each try is a new link, and a new
    /// protocol or session on it. A report about a try that is not the current one is ignored, except
    /// that an abandoned try connecting anyway is answered with
    /// <see cref="ReconnectActionKind.CloseLateLink"/>. Not thread-safe; dispose of it when done.
    /// </remarks>
    public sealed class Reconnector : IDisposable
    {
        private readonly ReconnectorHandle _r;

        /// <summary>A reconnect with the library's policy (<see cref="ReconnectPolicy.Default"/>), the link lost at <paramref name="nowMs"/>.</summary>
        public Reconnector(long nowMs)
        {
            Library.EnsureLoaded();
            _r = Native.shimmer_logandstream_reconnector_new((ulong)nowMs);
            if (_r.IsInvalid) throw new OutOfMemoryException("the shimmer-logandstream library could not make a reconnect");
        }

        /// <summary>A reconnect with the host's policy, the link lost at <paramref name="nowMs"/>.</summary>
        /// <exception cref="ArgumentOutOfRangeException">A time or limit in the policy is negative.</exception>
        public Reconnector(ReconnectPolicy policy, long nowMs)
        {
            if (policy == null) throw new ArgumentNullException(nameof(policy));
            var initial = Ms(policy.InitialDelayMs, nameof(ReconnectPolicy.InitialDelayMs));
            var retry = Ms(policy.RetryDelayMs, nameof(ReconnectPolicy.RetryDelayMs));
            var maxDelay = Ms(policy.MaxDelayMs, nameof(ReconnectPolicy.MaxDelayMs));
            var timeout = Ms(policy.AttemptTimeoutMs, nameof(ReconnectPolicy.AttemptTimeoutMs));
            var settle = Ms(policy.SettleMs, nameof(ReconnectPolicy.SettleMs));
            if (policy.MaxAttempts < 0)
                throw new ArgumentOutOfRangeException(nameof(policy), $"a MaxAttempts of {policy.MaxAttempts} is negative; null is no limit");
            if (policy.MaxDurationMs < 0)
                throw new ArgumentOutOfRangeException(nameof(policy), $"a MaxDurationMs of {policy.MaxDurationMs} is negative; null is no limit");
            Library.EnsureLoaded();
            _r = Native.shimmer_logandstream_reconnector_new_with_policy(initial, retry, policy.BackoffFactor, maxDelay, timeout, settle,
                policy.MaxAttempts ?? -1, policy.MaxDurationMs ?? -1, (ulong)nowMs);
            if (_r.IsInvalid) throw new OutOfMemoryException("the shimmer-logandstream library could not make a reconnect");
        }

        /// <summary>When to <see cref="Tick"/> next, on the monotonic clock; null when nothing is due: once the reconnect is over.</summary>
        public long? NextDeadline
        {
            get
            {
                var d = Native.shimmer_logandstream_reconnector_next_deadline(Handle);
                return d < 0 ? (long?)null : d;
            }
        }

        /// <summary>The time has reached <see cref="NextDeadline"/>: a try due starts, one that overran is abandoned, and one abandoned that never reported back is taken as failed.</summary>
        public IReadOnlyList<ReconnectAction> Tick(long nowMs) =>
            Actions(Native.shimmer_logandstream_reconnector_tick(Handle, (ulong)nowMs));

        /// <summary>Try <paramref name="attempt"/> connected and finished its handshake.</summary>
        public IReadOnlyList<ReconnectAction> AttemptSucceeded(int attempt, long nowMs) =>
            Actions(Native.shimmer_logandstream_reconnector_attempt_succeeded(Handle, Attempt(attempt), (ulong)nowMs));

        /// <summary>Try <paramref name="attempt"/> failed, or, once abandoned, has unwound.</summary>
        public IReadOnlyList<ReconnectAction> AttemptFailed(int attempt, long nowMs) =>
            Actions(Native.shimmer_logandstream_reconnector_attempt_failed(Handle, Attempt(attempt), (ulong)nowMs));

        /// <summary>The host stops reconnecting: a try under way is abandoned, and the reconnect ends cancelled. Nothing once it is over.</summary>
        public IReadOnlyList<ReconnectAction> Cancel() =>
            Actions(Native.shimmer_logandstream_reconnector_cancel(Handle));

        /// <summary>
        /// What to send to a Shimmer3 or Shimmer3R once reconnected, to put back what was running when
        /// the link was lost.
        /// </summary>
        /// <param name="streamingBefore">It was streaming to this host when the link was lost.</param>
        /// <param name="sdLoggingBefore">It was logging to its SD card then. A Verisense has no SD log in this sense: false.</param>
        /// <param name="streamingAfter">Whether it is streaming, as the status read once the link is back says; null if unknown.</param>
        /// <param name="sdLoggingAfter">Whether it is logging, as that status says; null if unknown. Both null: no status.</param>
        /// <remarks>
        /// The firmware stops the stream on a lost link and leaves an SD log running
        /// (log-and-stream-common <c>Comms/shimmer_bt_uart.c</c>, <c>Sensing/shimmer_sensing.c</c>), so a
        /// stream comes back as a stream, and as stream and log only when the status says the log ended
        /// too. A log running on its own goes on without the link, and one that ended is not restarted;
        /// without a status a second log is never started on a guess.
        /// </remarks>
        public static StreamResumeAction PlanStreamResume(bool streamingBefore, bool sdLoggingBefore, bool? streamingAfter, bool? sdLoggingAfter)
        {
            Library.EnsureLoaded();
            var action = Native.shimmer_logandstream_plan_stream_resume(streamingBefore ? 1 : 0, sdLoggingBefore ? 1 : 0,
                Known(streamingAfter), Known(sdLoggingAfter));
            return action switch
            {
                Abi.StreamResumeNone => StreamResumeAction.None,
                Abi.StreamResumeStartStreaming => StreamResumeAction.StartStreaming,
                Abi.StreamResumeStartStreamingAndLogging => StreamResumeAction.StartStreamingAndLogging,
                _ => throw new ShimmerLibraryException($"unknown stream resume {action} from the shimmer-logandstream library"),
            };
        }

        /// <summary>As <see cref="PlanStreamResume(bool, bool, bool?, bool?)"/>, with the status read once the link is back (<see cref="EventType.Status"/>); null for none.</summary>
        public static StreamResumeAction PlanStreamResume(bool streamingBefore, bool sdLoggingBefore, DeviceStatus? statusAfter) =>
            PlanStreamResume(streamingBefore, sdLoggingBefore, statusAfter?.Streaming, statusAfter?.SdLogging);

        public void Dispose() => _r.Dispose();

        private ReconnectorHandle Handle
        {
            get
            {
                if (_r.IsClosed) throw new ObjectDisposedException(nameof(Reconnector));
                return _r;
            }
        }

        private static ulong Ms(long ms, string name) =>
            ms >= 0 ? (ulong)ms : throw new ArgumentOutOfRangeException("policy", $"a {name} of {ms} ms is negative");

        private static uint Attempt(int attempt) =>
            attempt >= 0 ? (uint)attempt : throw new ArgumentOutOfRangeException(nameof(attempt), $"try {attempt} is not a try the reconnect started");

        private static int Known(bool? value) => value == null ? -1 : value.Value ? 1 : 0;

        private unsafe IReadOnlyList<ReconnectAction> Actions(int code)
        {
            Library.Check(code, "Reconnector");
            var r = _r;
            var actions = new List<ReconnectAction>();
            while (true)
            {
                var kind = Native.shimmer_logandstream_reconnector_next_action(r);
                if (kind == Abi.ReconnectActionNone) return actions;
                var v = Utf8.Doubles(Native.shimmer_logandstream_reconnector_action_values(r, out var count), count);
                if (v.Length != 3)
                    throw new ShimmerLibraryException($"a reconnect action with {v.Length} values from the shimmer-logandstream library; 3 expected");
                var attempt = (int)v[0];
                switch (kind)
                {
                    case Abi.ReconnectActionStartAttempt:
                        actions.Add(new ReconnectAction(ReconnectActionKind.StartAttempt) { Attempt = attempt });
                        break;
                    case Abi.ReconnectActionAbandonAttempt:
                        actions.Add(new ReconnectAction(ReconnectActionKind.AbandonAttempt) { Attempt = attempt, Reason = Reason((int)v[1]) });
                        break;
                    case Abi.ReconnectActionAttemptFailed:
                        actions.Add(new ReconnectAction(ReconnectActionKind.AttemptFailed)
                        {
                            Attempt = attempt,
                            TimedOut = v[1] == 1,
                            NextDelayMs = v[2] < 0 ? (long?)null : (long)v[2],
                        });
                        break;
                    case Abi.ReconnectActionCloseLateLink:
                        actions.Add(new ReconnectAction(ReconnectActionKind.CloseLateLink) { Attempt = attempt });
                        break;
                    case Abi.ReconnectActionFinished:
                        actions.Add(new ReconnectAction(ReconnectActionKind.Finished) { Outcome = Outcome((int)v[1]) });
                        break;
                    default:
                        throw new ShimmerLibraryException($"unknown reconnect action {kind} from the shimmer-logandstream library");
                }
            }
        }

        private static AbandonReason Reason(int why) => why switch
        {
            Abi.ReconnectAbandonedTimeout => AbandonReason.Timeout,
            Abi.ReconnectAbandonedCancelled => AbandonReason.Cancelled,
            _ => throw new ShimmerLibraryException($"unknown reason {why} for an abandoned try from the shimmer-logandstream library"),
        };

        private static ReconnectOutcome Outcome(int how) => how switch
        {
            Abi.ReconnectOutcomeConnected => ReconnectOutcome.Connected,
            Abi.ReconnectOutcomeCancelled => ReconnectOutcome.Cancelled,
            Abi.ReconnectOutcomeGaveUp => ReconnectOutcome.GaveUp,
            _ => throw new ShimmerLibraryException($"unknown reconnect outcome {how} from the shimmer-logandstream library"),
        };
    }
}
