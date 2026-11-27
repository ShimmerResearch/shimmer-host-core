using System;
using System.Collections.Generic;
using ShimmerResearch.LogAndStream.Interop;

namespace ShimmerResearch.LogAndStream
{
    /// <summary>
    /// When to try reconnecting, and when to stop (milliseconds). The defaults are the library's: tries at 1 s,
    /// then 2, 4, 8 and every 15 s after that, each allowed 30 s, until cancelled.
    /// </summary>
    /// <param name="InitialDelayMs">The wait before the first try.</param>
    /// <param name="RetryDelayMs">The wait before the second try.</param>
    /// <param name="BackoffFactor">How much longer each later wait is than the one before; 1 keeps them equal.</param>
    /// <param name="MaxDelayMs">The longest wait between tries.</param>
    /// <param name="AttemptTimeoutMs">How long one try may take before it is abandoned.</param>
    /// <param name="SettleMs">After abandoning a try, how long to wait for it to be reported over.</param>
    /// <param name="MaxAttempts">Stop after this many tries; 0: until cancelled.</param>
    /// <param name="MaxDurationMs">Stop once the next try would start later than this after the link was lost; 0: no limit.</param>
    public sealed record ReconnectPolicy(
        long InitialDelayMs = Abi.ReconnectDefaultInitialDelayMs,
        long RetryDelayMs = Abi.ReconnectDefaultRetryDelayMs,
        double BackoffFactor = Abi.ReconnectDefaultBackoffFactor,
        long MaxDelayMs = Abi.ReconnectDefaultMaxDelayMs,
        long AttemptTimeoutMs = Abi.ReconnectDefaultAttemptTimeoutMs,
        long SettleMs = Abi.ReconnectDefaultSettleMs,
        int MaxAttempts = 0,
        long MaxDurationMs = 0);

    /// <summary>What a reconnect step asks the host to do.</summary>
    public enum ReconnectStepKind
    {
        /// <summary>Open a new link to the same device and run the handshake, then AttemptSucceeded or AttemptFailed.</summary>
        Start = Abi.ReconnectStepStart,
        /// <summary>Stop this try and release what it holds, then report it with AttemptFailed.</summary>
        Abandon = Abi.ReconnectStepAbandon,
        /// <summary>This try failed; NextDelayMs is the wait until the next, null when giving up.</summary>
        Failed = Abi.ReconnectStepFailed,
        /// <summary>This try, already abandoned, connected anyway: close that link.</summary>
        CloseLateLink = Abi.ReconnectStepCloseLateLink,
        /// <summary>The reconnect is over.</summary>
        Finished = Abi.ReconnectStepFinished,
    }

    /// <summary>Why a try was abandoned.</summary>
    public enum AbandonReason
    {
        Timeout = Abi.ReconnectAbandonTimeout,
        Cancelled = Abi.ReconnectAbandonCancelled,
    }

    /// <summary>How a reconnect ended.</summary>
    public enum ReconnectOutcome
    {
        Connected = Abi.ReconnectOutcomeConnected,
        Cancelled = Abi.ReconnectOutcomeCancelled,
        GaveUp = Abi.ReconnectOutcomeGaveUp,
    }

    /// <summary>What to send once reconnected.</summary>
    public enum StreamResume
    {
        None = Abi.ReconnectResumeNone,
        StartStreaming = Abi.ReconnectResumeStartStreaming,
        StartStreamingAndLogging = Abi.ReconnectResumeStartStreamingAndLogging,
    }

    /// <summary>What the device was doing for the host when the link was lost.</summary>
    /// <param name="Streaming">Streaming to this host.</param>
    /// <param name="SdLogging">Logging to its SD card; a Verisense has none in this sense: false.</param>
    public readonly record struct ActivityAtDrop(bool Streaming, bool SdLogging);

    /// <summary>One thing the host does next. Attempt is 0 for Finished; the other fields are null where they do not apply.</summary>
    public sealed record ReconnectStep(ReconnectStepKind Kind, int Attempt, AbandonReason? Reason = null,
        bool TimedOut = false, long? NextDelayMs = null, ReconnectOutcome? Outcome = null);

    /// <summary>
    /// One reconnect, from the lost link to its outcome, as the library plans it. Created when the link is lost: the first
    /// try is due InitialDelayMs later. The host passes its monotonic time (milliseconds) to every call, calls Tick when
    /// NextDeadline is due, and acts on the steps each call returns, in order. Not thread-safe; dispose of it when done.
    /// </summary>
    public sealed class Reconnector : IDisposable
    {
        private readonly ReconnectHandle _r;

        public Reconnector(long nowMs, ReconnectPolicy? policy = null)
        {
            policy ??= new ReconnectPolicy();
            if (nowMs < 0) throw new ArgumentOutOfRangeException(nameof(nowMs));
            if (policy.InitialDelayMs < 0 || policy.RetryDelayMs < 0 || policy.MaxDelayMs < 0 || policy.AttemptTimeoutMs < 0
                || policy.SettleMs < 0 || policy.MaxDurationMs < 0 || policy.MaxAttempts < 0 || double.IsNaN(policy.BackoffFactor))
                throw new ArgumentOutOfRangeException(nameof(policy));
            Library.EnsureLoaded();
            _r = Native.shimmer_logandstream_reconnect_new((ulong)nowMs, (ulong)policy.InitialDelayMs, (ulong)policy.RetryDelayMs,
                policy.BackoffFactor, (ulong)policy.MaxDelayMs, (ulong)policy.AttemptTimeoutMs, (ulong)policy.SettleMs,
                (uint)policy.MaxAttempts, (ulong)policy.MaxDurationMs);
            if (_r.IsInvalid) throw new OutOfMemoryException("the shimmer-logandstream library could not make a reconnect");
        }

        /// <summary>The deadline has come.</summary>
        public IReadOnlyList<ReconnectStep> Tick(long monotonicMs) =>
            Steps(Native.shimmer_logandstream_reconnect_tick(Handle, (ulong)monotonicMs));

        /// <summary>Try <paramref name="attempt"/> connected and its handshake is done.</summary>
        public IReadOnlyList<ReconnectStep> AttemptSucceeded(int attempt, long monotonicMs) =>
            Steps(Native.shimmer_logandstream_reconnect_attempt_succeeded(Handle, (uint)attempt, (ulong)monotonicMs));

        /// <summary>Try <paramref name="attempt"/> failed, or an abandoned try has unwound.</summary>
        public IReadOnlyList<ReconnectStep> AttemptFailed(int attempt, long monotonicMs) =>
            Steps(Native.shimmer_logandstream_reconnect_attempt_failed(Handle, (uint)attempt, (ulong)monotonicMs));

        /// <summary>Stops now; a try in progress is abandoned and the host releases it.</summary>
        public IReadOnlyList<ReconnectStep> Cancel() => Steps(Native.shimmer_logandstream_reconnect_cancel(Handle));

        /// <summary>When to Tick, on the monotonic clock; null once it has ended.</summary>
        public long? NextDeadline
        {
            get
            {
                var d = Native.shimmer_logandstream_reconnect_next_deadline(Handle);
                return d < 0 ? (long?)null : d;
            }
        }

        /// <summary>Tries started so far.</summary>
        public int Attempts => (int)Native.shimmer_logandstream_reconnect_attempts(Handle);

        /// <summary>How it ended; null while it is active.</summary>
        public ReconnectOutcome? Outcome
        {
            get
            {
                var o = Native.shimmer_logandstream_reconnect_outcome(Handle);
                return o < 0 ? (ReconnectOutcome?)null : (ReconnectOutcome)o;
            }
        }

        /// <summary>
        /// What to send to a Shimmer3 or Shimmer3R, once reconnected, to put back what was running when the link was lost: the
        /// firmware stops the stream on a lost link and leaves an SD log running. <paramref name="streamingNow"/> and
        /// <paramref name="sdLoggingNow"/> are the status read after the handshake; null where it does not say.
        /// </summary>
        public static StreamResume PlanStreamResume(ActivityAtDrop before, bool? streamingNow, bool? sdLoggingNow)
        {
            static int Flag(bool? v) => v == null ? -1 : v.Value ? 1 : 0;
            Library.EnsureLoaded();
            var code = Native.shimmer_logandstream_reconnect_plan_resume(before.Streaming ? 1 : 0, before.SdLogging ? 1 : 0,
                Flag(streamingNow), Flag(sdLoggingNow));
            Library.Check(code, "Reconnector");
            return (StreamResume)code;
        }

        public void Dispose() => _r.Dispose();

        private ReconnectHandle Handle
        {
            get
            {
                if (_r.IsClosed) throw new ObjectDisposedException(nameof(Reconnector));
                return _r;
            }
        }

        private IReadOnlyList<ReconnectStep> Steps(int code)
        {
            Library.Check(code, "Reconnector");
            var r = _r;
            var steps = new List<ReconnectStep>();
            for (var kind = Native.shimmer_logandstream_reconnect_next_step(r); kind != Abi.ReconnectStepNone;
                 kind = Native.shimmer_logandstream_reconnect_next_step(r))
            {
                var attempt = (int)Native.shimmer_logandstream_reconnect_step_attempt(r);
                var stepCode = Native.shimmer_logandstream_reconnect_step_code(r);
                var delay = Native.shimmer_logandstream_reconnect_step_delay_ms(r);
                steps.Add(kind switch
                {
                    Abi.ReconnectStepStart => new ReconnectStep(ReconnectStepKind.Start, attempt),
                    Abi.ReconnectStepAbandon => new ReconnectStep(ReconnectStepKind.Abandon, attempt, Reason: (AbandonReason)stepCode),
                    Abi.ReconnectStepFailed => new ReconnectStep(ReconnectStepKind.Failed, attempt, TimedOut: stepCode == 1,
                        NextDelayMs: delay < 0 ? (long?)null : delay),
                    Abi.ReconnectStepCloseLateLink => new ReconnectStep(ReconnectStepKind.CloseLateLink, attempt),
                    Abi.ReconnectStepFinished => new ReconnectStep(ReconnectStepKind.Finished, 0, Outcome: (ReconnectOutcome)stepCode),
                    _ => throw new InvalidOperationException($"unknown reconnect step {kind}"),
                });
            }
            return steps;
        }
    }
}
