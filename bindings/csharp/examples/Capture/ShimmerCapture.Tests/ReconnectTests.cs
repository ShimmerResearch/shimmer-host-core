// Reconnecting automatically (bindings/CAPTURE.md), with no hardware: the rules and the words, the
// run over the library's policy on a clock the test moves, and the app's own reconnect against the
// recorded sensor, whose link a test drops and whose next tries it has refused.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using ShimmerCapture;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.LogAndStream;
using Xunit;

namespace ShimmerCapture.Tests
{
    public class ReconnectTests
    {
        /// <summary>The library's policy with its waits shortened, so that a test need not sit through them.</summary>
        private static ReconnectPolicy Quick(long ms = 50) =>
            new ReconnectPolicy { InitialDelayMs = ms, RetryDelayMs = ms, BackoffFactor = 1, MaxDelayMs = ms };

        private static async Task<bool> Until(double seconds, Func<bool> condition)
        {
            var end = DateTime.UtcNow.AddSeconds(seconds);
            while (DateTime.UtcNow < end)
            {
                if (condition()) return true;
                await Task.Delay(10);
            }
            return condition();
        }

        private static string Folder() => Path.Combine(Path.GetTempPath(), "capture-reconnect-" + Guid.NewGuid());

        private static List<string> Lines(CaptureModel model) => model.Log.Select(e => e.Message).ToList();

        // READY shows a moment before the connect returns, and a link lost in between is a connect that
        // failed, not a drop to reconnect: a test drops the link only once the connect has finished.
        private static bool Connected(DeviceFigures f) => f.Ready && !f.Connecting;

        // --- The rules and the words --------------------------------------------------------------------

        [Fact]
        public void ABluetoothLinkIsReconnectedAndACableOrAModuleUpdatesDropIsNot()
        {
            var drop = new DropInfo("out of range", Streaming: true, SdLogging: false, Recording: false, ModuleUpdate: false);
            Assert.True(Reconnecting.Applies(true, Transport.Ble, drop));
            Assert.True(Reconnecting.Applies(true, Transport.Classic, drop));
            // The recorded sensor reconnects too, for trying it with nothing on the desk.
            Assert.True(Reconnecting.Applies(true, Transport.Recorded, drop));
            // The setting, off.
            Assert.False(Reconnecting.Applies(false, Transport.Ble, drop));
            // The link the Bluetooth module's update drops itself.
            Assert.False(Reconnecting.Applies(true, Transport.Ble, drop with { ModuleUpdate = true }));
            // Any other link, a cable among them (the app has no USB link yet), is not reconnected.
            Assert.False(Reconnecting.Reconnects((Transport)99));
            Assert.False(Reconnecting.Applies(true, (Transport)99, drop));
        }

        [Fact]
        public void TheSettingIsOnByDefaultAndRemembered()
        {
            Assert.Equal("Reconnect automatically if the link drops", Reconnecting.Setting);
            Assert.True(Reconnecting.SettingOn(null));
            Assert.True(Reconnecting.SettingOn(""));
            Assert.True(Reconnecting.SettingOn("on"));
            Assert.False(Reconnecting.SettingOn("off"));
            Assert.False(Reconnecting.SettingOn(" off\n"));

            var folder = Folder();
            var file = Path.Combine(folder, "settings", "reconnect.txt");
            Assert.True(new CaptureModel(folder, file).ReconnectAutomatically);
            new CaptureModel(folder, file).ReconnectAutomatically = false;
            Assert.Equal("off", File.ReadAllText(file));
            Assert.False(new CaptureModel(folder, file).ReconnectAutomatically);
            new CaptureModel(folder, file).ReconnectAutomatically = true;
            Assert.True(new CaptureModel(folder, file).ReconnectAutomatically);
            // With no file named (a test), on, and nothing written.
            Assert.True(new CaptureModel(folder).ReconnectAutomatically);
        }

        [Fact]
        public void TheBannerAndTheLogSayWhatIsHappening()
        {
            Assert.Equal("BLE", Reconnecting.Label(Transport.Ble));
            Assert.Equal("Classic", Reconnecting.Label(Transport.Classic));
            Assert.Equal("Recorded", Reconnecting.Label(Transport.Recorded));
            Assert.Equal("The link dropped. Reconnecting over BLE…", Reconnecting.Banner("BLE"));
            Assert.Equal("The link dropped. Reconnecting over BLE (try 2)…", Reconnecting.BannerTry("BLE", 2));
            Assert.Equal("The link dropped. Try 2 failed; trying again in 4 s…", Reconnecting.BannerFailed(2, false, 4000));
            Assert.Equal("The link dropped. Try 3 took too long; trying again in 15 s…", Reconnecting.BannerFailed(3, true, 15000));
            Assert.Equal("the link dropped (out of range); reconnecting over Classic automatically, Cancel stops it", Reconnecting.Started("Classic", "out of range"));
            Assert.Equal("reconnect try 1 failed: no such device; next in 2 s", Reconnecting.TryFailed(1, "no such device", false, 2000));
            Assert.Equal("reconnect try 1 failed: no reason", Reconnecting.TryFailed(1, null, false, null));
            Assert.Equal("reconnect try 4 took too long; next in 8 s", Reconnecting.TryFailed(4, null, true, 8000));
            Assert.Equal("reconnected after 1 try, 1.2 s after the drop", Reconnecting.Reconnected(new ReconnectResult(ReconnectOutcome.Connected, 1, 1234, null)));
            Assert.Equal("reconnected after 3 tries, 7.0 s after the drop", Reconnecting.Reconnected(new ReconnectResult(ReconnectOutcome.Connected, 3, 7000, "x")));
            Assert.Equal("automatic reconnect gave up: no such device. The sensor did not come back: connect again by hand",
                Reconnecting.GaveUp(new ReconnectResult(ReconnectOutcome.GaveUp, 2, 3000, "no such device")));
            Assert.Equal("automatic reconnect gave up. The sensor did not come back: connect again by hand",
                Reconnecting.GaveUp(new ReconnectResult(ReconnectOutcome.GaveUp, 2, 3000, null)));
        }

        [Fact]
        public void WhatComesBackIsTheLibrarysPlanFromTheStatusReadOnceBack()
        {
            var streaming = new DropInfo("out of range", Streaming: true, SdLogging: false, Recording: false, ModuleUpdate: false);
            var both = streaming with { SdLogging = true };
            var logging = both with { Streaming = false };
            var idle = streaming with { Streaming = false };
            StreamResumeAction Plan(DropInfo before, bool? streamingNow, bool? loggingNow) =>
                Reconnector.PlanStreamResume(before.Streaming, before.SdLogging, streamingNow, loggingNow);

            // The firmware stops the stream on a lost link: it is started again.
            Assert.Equal(StreamResumeAction.StartStreaming, Plan(streaming, false, false));
            Assert.Equal("restarting the stream", Reconnecting.ResumeNote(streaming, StreamResumeAction.StartStreaming));
            // It leaves an SD log running: only the stream is started.
            Assert.Equal(StreamResumeAction.StartStreaming, Plan(both, false, true));
            Assert.Equal("restarting the stream; the SD log went on through the drop", Reconnecting.ResumeNote(both, StreamResumeAction.StartStreaming));
            // The log too, only if its status says it ended with the link.
            Assert.Equal(StreamResumeAction.StartStreamingAndLogging, Plan(both, false, false));
            Assert.Equal("restarting the stream and the SD log, which ended with the link", Reconnecting.ResumeNote(both, StreamResumeAction.StartStreamingAndLogging));
            // No status: a second log is never started on a guess.
            Assert.Equal(StreamResumeAction.StartStreaming, Plan(both, null, null));
            // A stream the sensor says it still runs is not started twice.
            Assert.Equal(StreamResumeAction.None, Plan(streaming, true, false));
            Assert.Equal("the sensor reports it is still streaming, so no start was sent", Reconnecting.ResumeNote(streaming, StreamResumeAction.None));
            // A log that was running on its own goes on; nothing was running, nothing is sent or said.
            Assert.Equal(StreamResumeAction.None, Plan(logging, false, true));
            Assert.Equal(StreamResumeAction.None, Plan(logging, false, false));
            Assert.Null(Reconnecting.ResumeNote(logging, StreamResumeAction.None));
            Assert.Equal(StreamResumeAction.None, Plan(idle, false, false));
            Assert.Null(Reconnecting.ResumeNote(idle, StreamResumeAction.None));
        }

        // --- The run, on a clock the test moves ---------------------------------------------------------

        /// <summary>A clock that stands still until the test moves it; a timer due runs as the clock passes it.</summary>
        private sealed class TestClock : IReconnectClock
        {
            private readonly object _gate = new object();
            private readonly List<Timer> _timers = new List<Timer>();
            private long _now;

            public long NowMs { get { lock (_gate) return _now; } }

            public IDisposable After(long delayMs, Action run)
            {
                lock (_gate)
                {
                    var t = new Timer(this, _now + delayMs, run);
                    _timers.Add(t);
                    return t;
                }
            }

            public void Advance(long ms)
            {
                long end;
                lock (_gate) end = _now + ms;
                while (true)
                {
                    Timer? due;
                    lock (_gate)
                    {
                        due = _timers.Where(t => t.At <= end).OrderBy(t => t.At).FirstOrDefault();
                        if (due == null) { _now = end; return; }
                        _timers.Remove(due);
                        _now = Math.Max(_now, due.At);
                    }
                    due.Run();
                }
            }

            private sealed class Timer : IDisposable
            {
                private readonly TestClock _clock;
                public Timer(TestClock clock, long at, Action run) { _clock = clock; At = at; Run = run; }
                public long At { get; }
                public Action Run { get; }
                public void Dispose() { lock (_clock._gate) _clock._timers.Remove(this); }
            }
        }

        /// <summary>A run on a test's clock, its tries ended by the test, and everything it asked of the app, in order.</summary>
        private sealed class Driven
        {
            public readonly TestClock Clock = new TestClock();
            public readonly Dictionary<int, TaskCompletionSource<bool>> Tries = new Dictionary<int, TaskCompletionSource<bool>>();
            public readonly List<string> Events = new List<string>();
            public readonly AutoReconnect Run;

            public Driven(ReconnectPolicy? policy = null)
            {
                Run = new AutoReconnect(
                    attempt =>
                    {
                        var t = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
                        lock (Events) { Tries[attempt] = t; Events.Add($"try {attempt} at {Clock.NowMs}"); }
                        return t.Task;
                    },
                    (attempt, why, late) => { lock (Events) Events.Add($"abandon {attempt} {why}{(late ? " late" : "")}"); },
                    (attempt, error, timedOut, next) => { lock (Events) Events.Add($"failed {attempt} {(timedOut ? "timed out" : error)} next {next?.ToString() ?? "none"}"); },
                    policy, Clock);
            }

            public string[] Seen { get { lock (Events) return Events.ToArray(); } }

            public Task<bool> Sees(string what) => Until(10, () => Seen.Contains(what));

            public void Fail(int attempt, string why) { TaskCompletionSource<bool> t; lock (Events) t = Tries[attempt]; t.SetException(new IOException(why)); }

            public void Succeed(int attempt) { TaskCompletionSource<bool> t; lock (Events) t = Tries[attempt]; t.SetResult(true); }
        }

        [Fact]
        public async Task TheTriesComeAtOneSecondThenTwoFourEightAndEveryFifteen()
        {
            var d = new Driven();
            d.Clock.Advance(999);
            Assert.Empty(d.Seen);
            d.Clock.Advance(1);
            Assert.Equal(new[] { "try 1 at 1000" }, d.Seen);
            var at = 1000L;
            var waits = new long[] { 2000, 4000, 8000, 15000, 15000 };
            for (var i = 0; i < waits.Length; i++)
            {
                d.Fail(i + 1, "no such device");
                Assert.True(await d.Sees($"failed {i + 1} no such device next {waits[i]}"), string.Join("; ", d.Seen));
                d.Clock.Advance(waits[i] - 1);
                Assert.DoesNotContain(d.Seen, e => e.StartsWith($"try {i + 2} ", StringComparison.Ordinal));
                d.Clock.Advance(1);
                at += waits[i];
                Assert.Contains($"try {i + 2} at {at}", d.Seen);
            }
            Assert.False(d.Run.Done.IsCompleted);
            d.Clock.Advance(1500);
            d.Succeed(6);
            var result = await d.Run.Done;
            Assert.Equal(ReconnectOutcome.Connected, result.Outcome);
            Assert.Equal(6, result.Attempts);
            Assert.Equal(at + 1500, result.ElapsedMs);
            Assert.Equal("no such device", result.LastError);
            Assert.DoesNotContain(d.Seen, e => e.StartsWith("abandon", StringComparison.Ordinal));
        }

        [Fact]
        public async Task ATryThatOverrunsIsReleasedAndTheLinkItMakesAfterThatIsClosed()
        {
            var d = new Driven();
            d.Clock.Advance(1000);
            // Each try is allowed 30 s.
            d.Clock.Advance(29999);
            Assert.Equal(new[] { "try 1 at 1000" }, d.Seen);
            d.Clock.Advance(1);
            Assert.Equal(new[] { "try 1 at 1000", "abandon 1 Timeout" }, d.Seen);
            // It never reports back: after the settle it is taken as failed, and the next try is made.
            d.Clock.Advance(5000);
            Assert.Equal("failed 1 timed out next 2000", d.Seen[2]);
            d.Clock.Advance(2000);
            Assert.Equal("try 2 at 38000", d.Seen[3]);
            // The abandoned try connects after all: that link is closed, and try 2 goes on.
            d.Succeed(1);
            Assert.True(await d.Sees("abandon 1 Timeout late"), string.Join("; ", d.Seen));
            Assert.False(d.Run.Done.IsCompleted);
            d.Succeed(2);
            var result = await d.Run.Done;
            Assert.Equal((ReconnectOutcome.Connected, 2), (result.Outcome, result.Attempts));
            Assert.Null(result.LastError);
        }

        [Fact]
        public async Task CancelEndsItForGoodAndTheLinkACancelledTryMakesAfterThatIsClosed()
        {
            var d = new Driven();
            d.Clock.Advance(1000);
            d.Run.Cancel();
            Assert.Equal(new[] { "try 1 at 1000", "abandon 1 Cancelled" }, d.Seen);
            var result = await d.Run.Done;
            Assert.Equal((ReconnectOutcome.Cancelled, 1), (result.Outcome, result.Attempts));
            // The cancelled try connects after that: its link is closed.
            d.Succeed(1);
            Assert.True(await d.Sees("abandon 1 Cancelled late"), string.Join("; ", d.Seen));
            // No more tries, however long.
            d.Clock.Advance(120000);
            d.Run.Cancel();
            Assert.Equal(3, d.Seen.Length);

            // Cancelled between tries: nothing to release.
            var waiting = new Driven();
            waiting.Clock.Advance(500);
            waiting.Run.Cancel();
            Assert.Equal(ReconnectOutcome.Cancelled, (await waiting.Run.Done).Outcome);
            waiting.Clock.Advance(120000);
            Assert.Empty(waiting.Seen);
        }

        [Fact]
        public async Task ItGivesUpOnlyWhenThePolicysLimitsRunOut()
        {
            var d = new Driven(new ReconnectPolicy { MaxAttempts = 2 });
            d.Clock.Advance(1000);
            d.Fail(1, "no such device");
            Assert.True(await d.Sees("failed 1 no such device next 2000"), string.Join("; ", d.Seen));
            d.Clock.Advance(2000);
            d.Fail(2, "still none");
            var result = await d.Run.Done;
            Assert.Equal((ReconnectOutcome.GaveUp, 2, "still none"), (result.Outcome, result.Attempts, result.LastError));
            Assert.Contains("failed 2 still none next none", d.Seen);
        }

        // --- The app's reconnect, against the recorded sensor -----------------------------------------

        [Fact]
        public async Task ADroppedLinkIsReconnectedAndTheStreamAndTheRecordingPutBack()
        {
            var folder = Folder();
            var model = new CaptureModel(folder) { ReconnectPolicy = Quick() };
            var first = model.Connect(Target.Recorded);
            Assert.True(await first.WaitAsync(30, Connected));
            Assert.True(await first.ReadStatusAsync());
            Assert.True(await first.StartStreamingAsync());
            model.StartRecording(first);
            Assert.True(await first.WaitAsync(10, f => f.RecordedRows > 5));
            var file = first.Figures().Recording!;

            Assert.True(model.DropRecorded());
            Assert.True(await Until(5, () => model.IsReconnecting(Target.Recorded.Id) || model.Selected != first));
            Assert.True(await Until(30, () => !model.IsReconnecting(Target.Recorded.Id) && model.Selected != first && model.Selected?.Figures().Streaming == true),
                string.Join("\n", Lines(model)));
            var again = model.Selected!;

            // The first device's row is the new one's; its recording was saved with the drop, whole.
            Assert.Single(model.Devices);
            var ended = first.Figures();
            Assert.True(ended.Ended);
            Assert.Equal(1, ended.LinkLost);
            Assert.False(ended.RecordingNow);
            Assert.True(Files.CsvIsWhole(file, ended.RecordedRows), $"{file}, {ended.RecordedRows} rows");

            // It goes on in a new file once the stream is back.
            Assert.True(await again.WaitAsync(10, f => f.RecordingNow && f.RecordedRows > 5), string.Join("\n", Lines(model)));
            var next = again.Figures().Recording!;
            Assert.NotEqual(file, next);
            Assert.Null(model.ReconnectBanner(Target.Recorded.Id));

            var lines = Lines(model);
            Assert.Contains("the link dropped (out of range); reconnecting over Recorded automatically, Cancel stops it", lines);
            Assert.Contains(lines, l => l.StartsWith("reconnected after 1 try, ", StringComparison.Ordinal));
            Assert.Contains("restarting the stream", lines);
            Assert.Contains("reconnected and streaming again", lines);

            // The link that came back is reconnected in its turn; nothing was recording, so nothing records.
            again.StopRecording();
            Assert.True(Files.CsvIsWhole(next, again.Figures().RecordedRows));
            Assert.True(model.DropRecorded("out of range again"));
            Assert.True(await Until(30, () => !model.IsReconnecting(Target.Recorded.Id) && model.Selected != again && model.Selected?.Figures().Streaming == true),
                string.Join("\n", Lines(model)));
            var third = model.Selected!;
            await Task.Delay(300);
            Assert.False(third.Figures().RecordingNow);
            await model.DisconnectAsync(third);
            Assert.Equal(2, Directory.GetFiles(folder, "*.csv").Length);
        }

        [Fact]
        public async Task ADeviceThatWasOnlyConnectedComesBackReadyWithNothingStarted()
        {
            var model = new CaptureModel(Folder()) { ReconnectPolicy = Quick() };
            var first = model.Connect(Target.Recorded);
            Assert.True(await first.WaitAsync(30, Connected));
            Assert.True(model.DropRecorded());
            Assert.True(await Until(30, () => !model.IsReconnecting(Target.Recorded.Id) && model.Selected != first && model.Selected?.Figures().Ready == true),
                string.Join("\n", Lines(model)));
            var again = model.Selected!;
            await Task.Delay(300);
            Assert.True(again.Figures().Ready);
            Assert.DoesNotContain("restarting the stream", Lines(model));
            await model.DisconnectAsync(again);
        }

        [Fact]
        public async Task ATryWhoseConnectNeverSettlesIsEndedWhenItIsGivenUpOn()
        {
            // A BLE connect to a sensor out of range goes on trying after its link is closed: the try's
            // own cancellation ends it, so it does not run on beside the next try.
            var model = new CaptureModel(Folder()) { ReconnectPolicy = new ReconnectPolicy { InitialDelayMs = 30, RetryDelayMs = 30, BackoffFactor = 1, MaxDelayMs = 30, AttemptTimeoutMs = 5000, SettleMs = 30 } };
            var first = model.Connect(Target.Recorded);
            Assert.True(await first.WaitAsync(30, Connected));
            model.StallRecorded(1);
            Assert.True(model.DropRecorded());
            Assert.True(await Until(30, () => !model.IsReconnecting(Target.Recorded.Id) && model.Selected != first && model.Selected?.Figures().Ready == true),
                string.Join("\n", Lines(model)));
            Assert.Contains("reconnect try 1 took too long; releasing it", Lines(model));
            Assert.True(await Until(5, () => model.StalledOpensEnded == 1), "the connect given up on still runs");
            await model.DisconnectAsync(model.Selected!);
        }

        [Fact]
        public async Task TriesTheSensorRefusesAreMadeAgainUntilItIsBack()
        {
            var model = new CaptureModel(Folder()) { ReconnectPolicy = Quick(300) };
            var first = model.Connect(Target.Recorded);
            Assert.True(await first.WaitAsync(30, Connected));
            model.RefuseRecorded(2);
            var banners = new List<string>();
            Assert.True(model.DropRecorded());
            Assert.True(await Until(30, () =>
            {
                var banner = model.ReconnectBanner(Target.Recorded.Id);
                if (banner != null && !banners.Contains(banner)) banners.Add(banner);
                // The line is logged just after the reconnect ends, so it is waited for too: a slow
                // machine can be seen between the two.
                return !model.IsReconnecting(Target.Recorded.Id) && model.Selected != first && model.Selected?.Figures().Ready == true
                    && Lines(model).Any(l => l.StartsWith("reconnected after ", StringComparison.Ordinal));
            }), string.Join("\n", Lines(model)));

            var lines = Lines(model);
            Assert.Contains("reconnect try 1 failed: the link did not open: the recorded sensor refused the link, as a test asked; next in 0 s", lines);
            Assert.Contains("reconnect try 2 failed: the link did not open: the recorded sensor refused the link, as a test asked; next in 0 s", lines);
            Assert.Contains(lines, l => l.StartsWith("reconnected after 3 tries, ", StringComparison.Ordinal));
            Assert.Equal("The link dropped. Reconnecting over Recorded…", banners[0]);
            Assert.Contains("The link dropped. Try 1 failed; trying again in 0 s…", banners);
            Assert.Contains("The link dropped. Try 2 failed; trying again in 0 s…", banners);
            Assert.Single(model.Devices);
            await model.DisconnectAsync(model.Selected!);
        }

        [Fact]
        public async Task DisconnectIsCancelForTheWholeReconnectAndTheConnectButtonsAreHeld()
        {
            var model = new CaptureModel(Folder()) { ReconnectPolicy = Quick(100) };
            var first = model.Connect(Target.Recorded);
            Assert.True(await first.WaitAsync(30, Connected));
            model.RefuseRecorded(1000);
            Assert.True(model.DropRecorded());
            Assert.True(await Until(10, () => Lines(model).Any(l => l.Contains("reconnect try 2 failed"))), string.Join("\n", Lines(model)));

            // Connect is held: it only says so, and starts no link of its own.
            var shown = model.Selected!;
            var held = model.Connect(Target.Recorded);
            Assert.True(model.IsReconnecting(Target.Recorded.Id));
            Assert.Contains("reconnecting: Cancel stops it", Lines(model));
            Assert.True(held.Figures().Ended || held.Figures().Connecting);
            Assert.Single(model.Devices);

            // Disconnect reads Cancel, and ends it for good.
            await model.DisconnectAsync(shown);
            Assert.True(await Until(10, () => !model.IsReconnecting(Target.Recorded.Id)));
            Assert.True(await Until(5, () => Lines(model).Contains("automatic reconnect cancelled")));
            Assert.Null(model.ReconnectBanner(Target.Recorded.Id));
            var tries = Lines(model).Count(l => l.Contains("reconnect try"));
            await Task.Delay(500);
            Assert.Equal(tries, Lines(model).Count(l => l.Contains("reconnect try")));
            Assert.True(model.Selected!.Figures().Ended);
            Assert.False(model.CancelReconnect(Target.Recorded.Id));

            // Connecting is the user's again.
            model.RefuseRecorded(0);
            var again = model.Connect(Target.Recorded);
            Assert.True(await again.WaitAsync(30, Connected));
            await model.DisconnectAsync(again);
        }

        [Fact]
        public async Task WithTheSettingOffOrADisconnectAskedForNothingIsReconnected()
        {
            var model = new CaptureModel(Folder()) { ReconnectPolicy = Quick() };
            // A disconnect the user asked for is not a drop.
            var asked = model.Connect(Target.Recorded);
            Assert.True(await asked.WaitAsync(30, Connected));
            await model.DisconnectAsync(asked);
            await Task.Delay(300);
            Assert.False(model.IsReconnecting(Target.Recorded.Id));
            Assert.Same(asked, model.Selected);

            // The setting off: the drop ends the device, as before.
            model.ReconnectAutomatically = false;
            var device = model.Connect(Target.Recorded);
            Assert.True(await device.WaitAsync(30, Connected));
            Assert.True(model.DropRecorded());
            Assert.True(await device.WaitAsync(5, f => f.Ended));
            await Task.Delay(300);
            Assert.False(model.IsReconnecting(Target.Recorded.Id));
            Assert.Same(device, model.Selected);
            Assert.DoesNotContain(Lines(model), l => l.Contains("reconnecting over"));

            // A connect that never finished is not a drop either: there is no session to come back to.
            model.ReconnectAutomatically = true;
            model.RefuseRecorded(1);
            var refused = model.Connect(Target.Recorded);
            Assert.True(await refused.WaitAsync(5, f => f.Ended));
            await Task.Delay(300);
            Assert.False(model.IsReconnecting(Target.Recorded.Id));
        }

        [Fact]
        public async Task TheLinkTheModuleUpdateDropsIsNotReconnected()
        {
            var model = new CaptureModel(Folder()) { ReconnectPolicy = Quick() };
            var device = model.Connect(Target.Recorded);
            Assert.True(await device.WaitAsync(30, f => f.Ready && f.Audio != null && f.EventChannel != null && !f.Busy));
            // The module takes the image and restarts, which drops the link.
            var result = await device.UpdateModuleAsync(Enumerable.Repeat((byte)0x5A, 1300).ToArray());
            Assert.True(result.Complete, result.Message);
            Assert.True(await device.WaitAsync(10, f => f.Ended));
            await Task.Delay(500);
            Assert.False(model.IsReconnecting(Target.Recorded.Id));
            Assert.Same(device, model.Selected);
            Assert.DoesNotContain(Lines(model), l => l.Contains("reconnecting over"));
        }
    }
}
