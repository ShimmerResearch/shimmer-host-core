// Reconnecting automatically (bindings/CAPTURE.md): when a Bluetooth link drops without the user
// asking, the app connects to the same sensor again by itself and puts back what was running.
//
// The policy is the library's (the binding's Reconnector, C ABI 33; bindings/HOST.md, reconnecting):
// when each try starts, when one has overrun, when to give up. AutoReconnect waits on timers, makes
// each try through the app's own connect, and reports how it ended. Reconnecting holds the app's
// rules and words, with no UI: which drops are reconnected, and what the banner and the log say.

using System;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.LogAndStream;

namespace ShimmerCapture
{
    /// <summary>What a device was doing when its link dropped, for the reconnect to put back.</summary>
    /// <param name="Reason">Why the link dropped, in the link's words.</param>
    /// <param name="Streaming">It was streaming to this app.</param>
    /// <param name="SdLogging">Its status last said it was logging to its SD card.</param>
    /// <param name="Recording">A recording of its stream was open; it was saved with the drop.</param>
    /// <param name="ModuleUpdate">The Bluetooth module's update dropped the link itself, or its restart did.</param>
    public sealed record DropInfo(string Reason, bool Streaming, bool SdLogging, bool Recording, bool ModuleUpdate);

    /// <summary>How a reconnect ended.</summary>
    /// <param name="Attempts">The tries started.</param>
    /// <param name="ElapsedMs">From the drop to the end.</param>
    /// <param name="LastError">Why the last try that failed did; null if none failed.</param>
    public sealed record ReconnectResult(ReconnectOutcome Outcome, int Attempts, long ElapsedMs, string? LastError);

    /// <summary>The clock and the timers a reconnect runs on: the platform's, or a test's.</summary>
    public interface IReconnectClock
    {
        /// <summary>Monotonic milliseconds.</summary>
        long NowMs { get; }

        /// <summary>Runs <paramref name="run"/> once, <paramref name="delayMs"/> from now, unless disposed of first.</summary>
        IDisposable After(long delayMs, Action run);
    }

    /// <summary>The rules and the words of the automatic reconnect, the same in every Capture app.</summary>
    public static class Reconnecting
    {
        /// <summary>The setting's name.</summary>
        public const string Setting = "Reconnect automatically if the link drops";

        /// <summary>
        /// Whether a link is reconnected: a Bluetooth link (BLE or Classic), and the recorded sensor,
        /// for trying it with nothing on the desk. A cable (USB, a dock) does not go out of range and
        /// is not.
        /// </summary>
        public static bool Reconnects(Transport transport) =>
            transport == Transport.Ble || transport == Transport.Classic || transport == Transport.Recorded;

        /// <summary>
        /// Whether a drop starts a reconnect: the setting is on, the link is one that is reconnected,
        /// and the Bluetooth module's update did not drop it itself. (A drop the user asked for, and a
        /// connect that never finished, are not drops: the device does not report them.)
        /// </summary>
        public static bool Applies(bool setting, Transport transport, DropInfo drop) =>
            setting && Reconnects(transport) && !drop.ModuleUpdate;

        /// <summary>The link in the banner's words: "BLE", "Classic", "Recorded".</summary>
        public static string Label(Transport transport) => transport == Transport.Ble ? "BLE" : transport.ToString();

        /// <summary>The log's line when a reconnect starts.</summary>
        public static string Started(string label, string reason) =>
            $"the link dropped ({reason}); reconnecting over {label} automatically, Cancel stops it";

        /// <summary>The banner before the first try.</summary>
        public static string Banner(string label) => $"The link dropped. Reconnecting over {label}…";

        /// <summary>The banner while a try runs.</summary>
        public static string BannerTry(string label, int attempt) => $"The link dropped. Reconnecting over {label} (try {attempt})…";

        /// <summary>The banner after a failed try, with the wait before the next.</summary>
        public static string BannerFailed(int attempt, bool timedOut, long nextDelayMs) =>
            $"The link dropped. Try {attempt} {(timedOut ? "took too long" : "failed")}; trying again in {Seconds(nextDelayMs)} s…";

        /// <summary>The log's line after a failed try; no wait named when there is no next one.</summary>
        public static string TryFailed(int attempt, string? error, bool timedOut, long? nextDelayMs) =>
            $"reconnect try {attempt} {(timedOut ? "took too long" : $"failed: {error ?? "no reason"}")}" +
            (nextDelayMs == null ? "" : $"; next in {Seconds(nextDelayMs.Value)} s");

        /// <summary>The log's line when the sensor is back.</summary>
        public static string Reconnected(ReconnectResult r) =>
            $"reconnected after {r.Attempts} {(r.Attempts == 1 ? "try" : "tries")}, {(r.ElapsedMs / 1000.0).ToString("F1", System.Globalization.CultureInfo.InvariantCulture)} s after the drop";

        /// <summary>The log's line when the policy's limits ran out.</summary>
        public static string GaveUp(ReconnectResult r) =>
            "automatic reconnect gave up" + (string.IsNullOrEmpty(r.LastError) ? "" : $": {r.LastError}") +
            ". The sensor did not come back: connect again by hand";

        /// <summary>
        /// What the app says of the library's plan (<see cref="Reconnector.PlanStreamResume(bool, bool, bool?, bool?)"/>)
        /// before acting on it; null when there is nothing to say. The firmware stops the stream on a
        /// lost link and leaves an SD log running, so a stream is started again, and the log too only
        /// if the status says it ended with the link.
        /// </summary>
        public static string? ResumeNote(DropInfo before, StreamResumeAction action) => action switch
        {
            StreamResumeAction.StartStreamingAndLogging => "restarting the stream and the SD log, which ended with the link",
            StreamResumeAction.StartStreaming => before.SdLogging ? "restarting the stream; the SD log went on through the drop" : "restarting the stream",
            _ => before.Streaming ? "the sensor reports it is still streaming, so no start was sent" : null,
        };

        /// <summary>Whether a setting's stored text is on: anything but "off", so it is on by default.</summary>
        public static bool SettingOn(string? stored) => (stored ?? "").Trim() != "off";

        /// <summary>The setting's stored text.</summary>
        public static string SettingText(bool on) => on ? "on" : "off";

        private static long Seconds(long ms) => (long)Math.Round(ms / 1000.0, MidpointRounding.AwayFromZero);
    }

    /// <summary>
    /// One reconnect run over timers: the library's <see cref="Reconnector"/> decides when each try
    /// starts, when one that overran is given up and when to stop; this waits, calls the app's
    /// <c>attempt</c> for each try, and reports how it ended. It ends when a try connects,
    /// <see cref="Cancel"/> is called, or the policy gives up.
    /// </summary>
    /// <remarks>
    /// The callbacks are made one at a time, under this run's own lock, from the timer's thread or a
    /// try's: they must not wait on the run.
    /// </remarks>
    public sealed class AutoReconnect
    {
        private readonly object _gate = new object();
        private readonly Reconnector _reconnector;
        private readonly IReconnectClock _clock;
        private readonly Func<int, Task> _attempt;
        private readonly Action<int, AbandonReason, bool>? _abandon;
        private readonly Action<int, string?, bool, long?>? _failed;
        private readonly Dictionary<int, string> _errors = new Dictionary<int, string>();
        private readonly TaskCompletionSource<ReconnectResult> _done =
            new TaskCompletionSource<ReconnectResult>(TaskCreationOptions.RunContinuationsAsynchronously);
        private readonly long _startedMs;
        private IDisposable? _timer;
        private bool _ended;
        private int _attempts;
        private string? _lastError;

        /// <summary>Starts a reconnect for a link lost now: the first try comes after the policy's first wait.</summary>
        /// <param name="attempt">One try, from 1: completes once connected, fails with why it did not.</param>
        /// <param name="abandon">
        /// Release a try: it overran its time or the reconnect was cancelled (late false: stop it, which
        /// should make its <paramref name="attempt"/> fail), or it connected after it was given up on or
        /// after the reconnect ended (late true: close what it opened).
        /// </param>
        /// <param name="onAttemptFailed">A try failed: why (null for one that overran), whether it overran, and the wait before the next, null for none.</param>
        /// <param name="policy">The tries' policy; the library's own if null.</param>
        /// <param name="clock">The clock and timers, for a test; the platform's if null.</param>
        public AutoReconnect(Func<int, Task> attempt, Action<int, AbandonReason, bool>? abandon = null,
            Action<int, string?, bool, long?>? onAttemptFailed = null, ReconnectPolicy? policy = null, IReconnectClock? clock = null)
        {
            _attempt = attempt ?? throw new ArgumentNullException(nameof(attempt));
            _abandon = abandon;
            _failed = onAttemptFailed;
            _clock = clock ?? PlatformClock.Instance;
            _startedMs = _clock.NowMs;
            _reconnector = policy == null ? new Reconnector(_startedMs) : new Reconnector(policy, _startedMs);
            lock (_gate) Schedule();
        }

        /// <summary>How it ended; it never fails.</summary>
        public Task<ReconnectResult> Done => _done.Task;

        /// <summary>Stops it: the try under way is abandoned, and <see cref="Done"/> completes cancelled. Nothing once it is over.</summary>
        public void Cancel()
        {
            lock (_gate)
            {
                if (!_ended) Act(_reconnector.Cancel());
            }
        }

        private void Schedule()
        {
            _timer?.Dispose();
            _timer = null;
            if (_ended) return;
            var deadline = _reconnector.NextDeadline;
            if (deadline == null) return;
            IDisposable? mine = null;
            mine = _timer = _clock.After(Math.Max(0, deadline.Value - _clock.NowMs), () =>
            {
                lock (_gate)
                {
                    // A timer replaced since it fired is not this run's any more.
                    if (_ended || !ReferenceEquals(_timer, mine)) return;
                    _timer = null;
                    Act(_reconnector.Tick(_clock.NowMs));
                }
            });
        }

        private void Act(IReadOnlyList<ReconnectAction> actions)
        {
            foreach (var a in actions)
            {
                switch (a.Kind)
                {
                    case ReconnectActionKind.StartAttempt:
                    {
                        var attempt = a.Attempt;
                        _attempts = Math.Max(_attempts, attempt);
                        Task started;
                        try { started = _attempt(attempt); }
                        catch (Exception e) { started = Task.FromException(e); }
                        started.ContinueWith(t =>
                        {
                            lock (_gate)
                            {
                                if (t.Status == TaskStatus.RanToCompletion)
                                {
                                    if (!_ended) Act(_reconnector.AttemptSucceeded(attempt, _clock.NowMs));
                                    else _abandon?.Invoke(attempt, AbandonReason.Cancelled, true);
                                }
                                else
                                {
                                    _errors[attempt] = t.Exception?.GetBaseException().Message ?? "cancelled";
                                    if (!_ended) Act(_reconnector.AttemptFailed(attempt, _clock.NowMs));
                                }
                            }
                        }, CancellationToken.None, TaskContinuationOptions.None, TaskScheduler.Default);
                        break;
                    }
                    case ReconnectActionKind.AbandonAttempt:
                        _abandon?.Invoke(a.Attempt, a.Reason ?? AbandonReason.Timeout, false);
                        break;
                    case ReconnectActionKind.AttemptFailed:
                    {
                        var error = a.TimedOut ? null : _errors.TryGetValue(a.Attempt, out var why) ? why : null;
                        if (!a.TimedOut) _lastError = error;
                        _failed?.Invoke(a.Attempt, error, a.TimedOut, a.NextDelayMs);
                        break;
                    }
                    case ReconnectActionKind.CloseLateLink:
                        _abandon?.Invoke(a.Attempt, AbandonReason.Timeout, true);
                        break;
                    default:
                    {
                        _ended = true;
                        _timer?.Dispose();
                        _timer = null;
                        var result = new ReconnectResult(a.Outcome ?? ReconnectOutcome.GaveUp, _attempts, _clock.NowMs - _startedMs, _lastError);
                        _reconnector.Dispose();
                        _done.TrySetResult(result);
                        return;
                    }
                }
            }
            Schedule();
        }

        private sealed class PlatformClock : IReconnectClock
        {
            public static readonly PlatformClock Instance = new PlatformClock();

            public long NowMs => Library.MonotonicMs();

            public IDisposable After(long delayMs, Action run) => new Timer(_ => run(), null, delayMs, Timeout.Infinite);
        }
    }
}
