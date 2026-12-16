// The items, with the Python HIL's ids, definitions and limits (hil/README.md, hil/test_*.py). Each
// opens its own links and closes them; the unit rests between links. An item's body returns its
// problems, in words: none is a pass. An exception is a failure, with its message.

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Threading.Tasks;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.Ble;
using ShimmerResearch.HostCore.LogAndStream;
using static System.FormattableString;

namespace ShimmerHil
{
    public enum ItemKind
    {
        /// <summary>The routine run: short, and writes nothing.</summary>
        Quick,
        /// <summary>Changes the unit's configuration, and restores it: only with --write.</summary>
        Write,
        /// <summary>Minutes long: only with --long.</summary>
        Long,
        /// <summary>Not in this runner: reported not_covered, with why.</summary>
        NotCovered,
    }

    /// <summary>A check failed: the item fails with this message.</summary>
    public sealed class HilFailure : Exception
    {
        public HilFailure(string message) : base(message) { }
    }

    /// <summary>One item's run on the unit: its links, its notes and its log.</summary>
    public sealed class Run
    {
        public Run(Options options, Target target, IBleCentral? ble, Action<string> say)
        {
            Options = options;
            Target = target;
            Ble = ble;
            Say = say;
        }

        public Options Options { get; }
        public Target Target { get; }
        public IBleCentral? Ble { get; }
        public Action<string> Say { get; }
        public List<string> Notes { get; } = new();

        /// <summary>What the unit said of itself on the last link that reached READY.</summary>
        public static string? Identity { get; private set; }
        public static string? Mac { get; private set; }
        public static string? Platform { get; private set; }

        /// <summary>What the last link's close said, if it did not close cleanly.</summary>
        public string? LastCloseProblem { get; private set; }

        public void Note(string text) => Notes.Add(text);

        /// <summary>Runs <paramref name="body"/> on a fresh link to the unit, closed whatever happens.</summary>
        public async Task<T> WithHost<T>(Func<Host, Task<T>> body)
        {
            var host = await Host.OpenAsync(Target, Ble, Say).ConfigureAwait(false);
            Identity = host.Session.Identity;
            Mac = host.Session.MacAddress;
            Platform = host.Platform;
            try
            {
                return await body(host).ConfigureAwait(false);
            }
            finally
            {
                await host.DisposeAsync().ConfigureAwait(false);
                LastCloseProblem = host.CloseProblem;
            }
        }

        /// <summary>A unit's rest between two links.</summary>
        public Task Settle() => Task.Delay(TimeSpan.FromSeconds(Options.SettleS));
    }

    public sealed record Item(string Id, ItemKind Kind, Func<Run, Task<List<string>>>? Body = null,
        string? Transport = null, string? Why = null)
    {
        public const double Volts0 = 3.0;
        public const double Volts1 = 4.5;

        /// <summary>Why this item does not run on <paramref name="options"/>' transport and opt-ins; null if it runs.</summary>
        public string? NotRunBecause(Options options) => Kind switch
        {
            ItemKind.NotCovered => Why,
            _ when Transport != null && Transport != options.Transport => $"a {Transport} item; this run is over {options.Transport}",
            ItemKind.Write when !options.Write => "it writes the unit's configuration: opt in with --write",
            ItemKind.Long when !options.Long => "it streams for minutes: opt in with --long",
            _ => null,
        };

        public static readonly IReadOnlyList<Item> All = new[]
        {
            new Item("smoke.quick", ItemKind.Quick, SmokeQuick),
            new Item("stream.rest", ItemKind.Quick, StreamRest),
            new Item("link.reconnect_loop", ItemKind.Quick, ReconnectLoop),
            new Item("stream.in_stream", ItemKind.Quick, InStream),
            new Item("link.data_rate", ItemKind.Quick, DataRate),
            new Item("classic.idle_start", ItemKind.Quick, ClassicIdleStart, Transport: "classic"),
            new Item("config.sampling_rate", ItemKind.Write, ConfigSamplingRate),
            new Item("stream.rollover", ItemKind.Long, StreamRollover),
            new Item("stream.in_stream_overlap", ItemKind.NotCovered,
                Why: "not in the C# runner yet: it needs each round's writes counted, below the session"),
            new Item("link.start_on_connected", ItemKind.NotCovered,
                Why: "not in the C# runner yet: the session completes its open after READY, not on the READY event itself"),
            new Item("soak.config_sessions", ItemKind.NotCovered,
                Why: "not in the C# runner yet: the Python HIL's opt-in soak (-m soak)"),
        };

        public static readonly IReadOnlySet<string> Ids = All.Select(i => i.Id).ToHashSet();

        private static string PlatformOf(Host h) => h.Platform;

        // --- smoke.quick: identity, battery, stream, stop, stream, disconnect (hil/test_quick_ble.py) ---

        public const double SmokeSeconds = 5;

        private static async Task<List<string>> SmokeQuick(Run run)
        {
            var (identity, volts, figures) = await run.WithHost(async h =>
            {
                Battery battery;
                try
                {
                    battery = await h.Session.ReadBatteryAsync().ConfigureAwait(false);
                }
                catch (ShimmerSessionException e)
                {
                    throw new HilFailure($"no battery reply ({e.Message})");
                }
                if (battery.Volts < Volts0 || battery.Volts > Volts1)
                    throw new HilFailure(Invariant($"battery {battery.Volts:F2} V outside 3.0-4.5 V"));
                run.Note(Invariant($"{h.Session.Identity}; battery {battery.Volts:F2} V"));
                var figures = new List<Figures>();
                foreach (var number in new[] { 1, 2 })
                {
                    try
                    {
                        figures.Add(Checks.Of(await h.StreamForAsync(SmokeSeconds).ConfigureAwait(false), PlatformOf(h)));
                    }
                    catch (Exception e)
                    {
                        var partial = h.PartialStream is { } s ? Checks.Of(s, PlatformOf(h)).Summary() : "no samples";
                        run.Note($"stream {number} did not stop cleanly: {e.Message}; received {partial}");
                        throw;
                    }
                }
                return (h.Session.Identity, battery.Volts, figures);
            }).ConfigureAwait(false);
            var problems = new List<string>();
            for (var i = 0; i < figures.Count; i++)
            {
                run.Note(Invariant($"{identity}; battery {volts:F2} V; stream {i + 1}: {figures[i].Summary()}; stop returned READY"));
                problems.AddRange(Checks.Failures(figures[i], maxLossPercent: 20, maxSilenceS: 2, accelToleranceMs2: null)
                    .Select(p => $"stream {i + 1}: {p}"));
            }
            return problems;
        }

        // --- stream.rest: 20 s at the unit's own configuration, lying still (hil/test_stream.py) ---

        public const double RestSeconds = 20;

        private static async Task<List<string>> StreamRest(Run run)
        {
            var (stream, platform) = await run.WithHost(async h => (await h.StreamForAsync(RestSeconds).ConfigureAwait(false), h.Platform)).ConfigureAwait(false);
            var f = Checks.Of(stream, platform);
            run.Note(f.Summary());
            return Checks.Failures(f, accelToleranceMs2: run.Options.AccelToleranceMs2);
        }

        // --- link.reconnect_loop: connect, stream 5 s and close, five times (hil/test_reconnect.py) ---

        public const int Cycles = 5;
        public const double CycleSeconds = 5;

        private static async Task<List<string>> ReconnectLoop(Run run)
        {
            var problems = new List<string>();
            for (var n = 1; n <= Cycles; n++)
            {
                StreamRecord stream;
                string platform;
                try
                {
                    (stream, platform) = await run.WithHost(async h => (await h.StreamForAsync(CycleSeconds).ConfigureAwait(false), h.Platform)).ConfigureAwait(false);
                }
                catch (Exception e)
                {
                    throw new HilFailure($"cycle {n} of {Cycles}: {e.Message}");
                }
                var f = Checks.Of(stream, platform);
                run.Say($"cycle {n}: {f.Summary()}");
                problems.AddRange(Checks.Failures(f, accelToleranceMs2: run.Options.AccelToleranceMs2).Select(p => $"cycle {n}: {p}"));
                if (run.LastCloseProblem != null) problems.Add($"cycle {n}: the link did not close cleanly ({run.LastCloseProblem})");
                if (n < Cycles) await run.Settle().ConfigureAwait(false);
            }
            run.Note(Invariant($"{Cycles} cycles connected, streamed {CycleSeconds:G} s and closed"));
            return problems;
        }

        // --- stream.in_stream: the battery and the status read halfway through 10 s (hil/test_in_stream.py) ---

        public const double InStreamSeconds = 10;

        private static async Task<List<string>> InStream(Run run)
        {
            Battery? battery = null;
            DeviceStatus? status = null;
            var replyProblems = new List<string>();
            var (stream, platform, during) = await run.WithHost(async h =>
            {
                var before = h.EventCount;
                var stream = await h.StreamForAsync(InStreamSeconds, async () =>
                {
                    // Both asked before either reply, as the Python host sends them.
                    var b = h.Session.ReadBatteryAsync();
                    var s = h.Session.ReadStatusAsync();
                    try { battery = await b.ConfigureAwait(false); }
                    catch (ShimmerSessionException e) { replyProblems.Add($"no battery reply while streaming ({e.Message})"); }
                    try { status = await s.ConfigureAwait(false); }
                    catch (ShimmerSessionException e) { replyProblems.Add($"no status reply while streaming ({e.Message})"); }
                }).ConfigureAwait(false);
                return (stream, h.Platform, h.EventsFrom(before));
            }).ConfigureAwait(false);

            var f = Checks.Of(stream, platform);
            run.Note(f.Summary());
            if (battery != null) run.Note(Invariant($"battery {battery.Volts:F2} V, {battery.Percent:F0} %"));
            if (status != null) run.Note($"status: {status}");
            var problems = Checks.Failures(f, accelToleranceMs2: run.Options.AccelToleranceMs2);
            problems.AddRange(replyProblems);
            if (battery != null && (battery.Volts < Volts0 || battery.Volts > Volts1))
                problems.Add(Invariant($"battery {battery.Volts:F2} V, outside {Volts0:F1}-{Volts1:F1} V"));
            if (status != null && !status.Streaming) problems.Add("the status read while streaming does not say streaming");
            var discarded = during.Where(e => e.Type == EventType.Discarded).Select(e => e.Message).ToList();
            if (discarded.Count > 0) problems.Add($"discarded while streaming: {string.Join("; ", discarded)}");
            return problems;
        }

        // --- link.data_rate: the firmware's data-rate test, 5 s (hil/test_data_rate.py) ---

        public const uint DataRateMs = 5000;

        private static async Task<List<string>> DataRate(Run run)
        {
            var result = await run.WithHost(h => h.Session.DataRateTestAsync(DataRateMs)).ConfigureAwait(false);
            run.Note(result.Message);
            var problems = new List<string>();
            if (!result.Figures.Complete) problems.Add(result.Message);
            else if (result.Figures.MissingPackets != 0 || result.Figures.DroppedBytes != 0) problems.Add(result.Message);
            return problems;
        }

        // --- classic.idle_start: 40 s connected and idle, then START_STREAMING (hil/test_idle.py) ---

        public const double IdleSeconds = 40;
        public const double IdleLimitS = 0.5;

        private static async Task<List<string>> ClassicIdleStart(Run run)
        {
            var (ok, took, why) = await run.WithHost(async h =>
            {
                await Task.Delay(TimeSpan.FromSeconds(IdleSeconds)).ConfigureAwait(false);
                var clock = Stopwatch.StartNew();
                try
                {
                    await h.Session.StartStreamingAsync().ConfigureAwait(false);
                }
                catch (ShimmerSessionException e)
                {
                    return (false, clock.Elapsed.TotalSeconds, e.Message);
                }
                var elapsed = clock.Elapsed.TotalSeconds;
                await h.Session.StopStreamingAsync().ConfigureAwait(false);
                return (true, elapsed, "");
            }).ConfigureAwait(false);
            run.Note(Invariant($"START_STREAMING after {IdleSeconds:G} s idle took {took * 1000:F0} ms"));
            if (!ok) return new List<string> { Invariant($"streaming did not start after {IdleSeconds:G} s idle ({why})") };
            return took < IdleLimitS
                ? new List<string>()
                : new List<string> { Invariant($"START_STREAMING took {took * 1000:F0} ms after {IdleSeconds:G} s idle") };
        }

        // --- config.sampling_rate (--write): write, disconnect, verify on a fresh link; restore the same way (hil/test_config.py) ---

        public static readonly double[] Rates = { 51.2, 256.0, 512.0 };

        private static async Task<(double Rate, List<string> Channels)> Configured(Run run) =>
            await run.WithHost(h => Task.FromResult((h.Session.SamplingRate, h.Session.Channels.Select(c => c.Name).ToList()))).ConfigureAwait(false);

        private static async Task<ConfigurationResult> WriteRate(Run run, double rate)
        {
            var result = await run.WithHost(h => h.Session.SetSamplingRateAsync(rate)).ConfigureAwait(false);
            await run.Settle().ConfigureAwait(false);
            return result;
        }

        /// <summary>Whether a rate is within 0.5 % of the one asked for, as the Python HIL allows.</summary>
        public static bool RateMatches(double asked, double got) => Math.Abs(got - asked) <= 0.005 * asked;

        private static async Task<List<string>> ConfigSamplingRate(Run run)
        {
            var (ownRate, ownChannels) = await Configured(run).ConfigureAwait(false);
            await run.Settle().ConfigureAwait(false);
            var problems = new List<string>();
            try
            {
                foreach (var rate in Rates)
                {
                    var written = await WriteRate(run, rate).ConfigureAwait(false);
                    run.Note(Invariant($"write {rate:G} Hz: {written.Message}"));
                    if (!written.Complete)
                    {
                        problems.Add(Invariant($"{rate:G} Hz not written: {written.Message}"));
                        continue;
                    }
                    if (!RateMatches(rate, written.SamplingRate))
                        problems.Add(Invariant($"asked {rate:G} Hz, write reported {written.SamplingRate:G} Hz"));
                    var (verified, channels) = await Configured(run).ConfigureAwait(false);
                    await run.Settle().ConfigureAwait(false);
                    run.Note(Invariant($"fresh verify {rate:G} Hz: {verified:G} Hz"));
                    if (!RateMatches(rate, verified)) problems.Add(Invariant($"asked {rate:G} Hz, fresh link has {verified:G} Hz"));
                    if (!channels.SequenceEqual(ownChannels)) problems.Add(Invariant($"{rate:G} Hz changed its channels"));
                }
            }
            finally
            {
                // Another complete write, disconnect and fresh verify. It runs even if a write failed: firmware
                // can apply a write before its ACK is lost.
                var restored = await WriteRate(run, ownRate).ConfigureAwait(false);
                var (finalRate, finalChannels) = await Configured(run).ConfigureAwait(false);
                run.Note(Invariant($"restore {ownRate:G} Hz: {restored.Message}; fresh verify {finalRate:G} Hz"));
                if (!restored.Complete) problems.Add(Invariant($"its own {ownRate:G} Hz was not restored: {restored.Message}"));
                if (!RateMatches(ownRate, finalRate)) problems.Add(Invariant($"fresh link has {finalRate:G} Hz after restoring {ownRate:G} Hz"));
                if (!finalChannels.SequenceEqual(ownChannels)) problems.Add("its channels changed after restoration");
            }
            return problems;
        }

        // --- stream.rollover (--long): 10 minutes, past the 512 s wrap of the 3-byte timestamp (hil/test_rollover.py) ---

        public const double RolloverSeconds = 600;

        private static async Task<List<string>> StreamRollover(Run run)
        {
            var (stream, platform) = await run.WithHost(async h => (await h.StreamForAsync(RolloverSeconds).ConfigureAwait(false), h.Platform)).ConfigureAwait(false);
            var f = Checks.Of(stream, platform);
            var wrapped = Checks.Wraps(stream.Ticks);
            var unstamped = stream.Ticks.Count(t => t == 0);
            run.Note($"{f.Summary()}; the unit's counter wrapped {wrapped} time(s)");
            if (unstamped > 0) run.Note($"{unstamped} record(s) the firmware never stamped (DEV-1023), held at the last time");
            var problems = Checks.Failures(f, accelToleranceMs2: run.Options.AccelToleranceMs2);
            if (wrapped == 0) problems.Add(Invariant($"the unit's counter never wrapped in {RolloverSeconds:G} s"));
            problems.AddRange(Checks.TimelineFaults(stream));
            return problems;
        }
    }
}
