using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json.Nodes;
using ShimmerHil;
using ShimmerResearch.LogAndStream.Ble;
using Xunit;

namespace ShimmerHil.Tests
{
    public class OptionsTests
    {
        [Fact]
        public void ParsesEveryOption()
        {
            var o = Options.Parse(new[]
            {
                "--transport", "classic", "--unit", "Shimmer3R-2F31", "--write", "--long", "--items", "stream.rest, link.data_rate",
                "--accel-tolerance", "2.5", "--settle", "4", "--bench", "bench-a", "--out", "somewhere",
            });
            Assert.Equal("classic", o.Transport);
            Assert.Equal("Shimmer3R-2F31", o.Unit);
            Assert.True(o.Write);
            Assert.True(o.Long);
            Assert.Equal(new[] { "stream.rest", "link.data_rate" }, o.Items);
            Assert.Equal(2.5, o.AccelToleranceMs2);
            Assert.Equal(4, o.SettleS);
            Assert.Equal("bench-a", o.Bench);
            Assert.Equal("somewhere", o.Out);
        }

        [Fact]
        public void DefaultsAreTheRoutineRun()
        {
            var o = Options.Parse(new[] { "--transport", "ble", "--unit", "E8:CB:ED:5A:2F:31" });
            Assert.False(o.Write);
            Assert.False(o.Long);
            Assert.Null(o.Items);
            Assert.Equal(1.0, o.AccelToleranceMs2);
            Assert.Equal(8.0, o.SettleS);
            Assert.Equal("unnamed", o.Bench);
            Assert.Equal("E8CBED5A2F31", o.UnitMac);
        }

        [Theory]
        [InlineData("")]
        [InlineData("--unit x")]
        [InlineData("--transport ble")]
        [InlineData("--transport usb --unit x")]
        [InlineData("--transport ble --unit")]
        [InlineData("--transport ble --unit --write")]
        [InlineData("--transport ble --unit x --bogus")]
        [InlineData("--transport ble --unit x --items stream.nothing")]
        [InlineData("--transport ble --unit x --settle -1")]
        [InlineData("--transport ble --unit x --accel-tolerance lots")]
        public void RefusesWhatItCannotRun(string args) =>
            Assert.Throws<UsageException>(() => Options.Parse(args.Split(' ', StringSplitOptions.RemoveEmptyEntries)));

        [Theory]
        [InlineData("E8:CB:ED:5A:2F:31", "E8CBED5A2F31")]
        [InlineData("e8cbed5a2f31", "E8CBED5A2F31")]
        [InlineData("E8-CB-ED-5A-2F-31", "E8CBED5A2F31")]
        [InlineData("Shimmer3R-2F31", null)]
        [InlineData("COM7", null)]
        public void FindsAMac(string text, string? mac) => Assert.Equal(mac, Options.Mac(text));

        [Fact]
        public void ColonsAMac() => Assert.Equal("E8:CB:ED:5A:2F:31", Options.Colons("E8CBED5A2F31"));
    }

    public class ItemTests
    {
        private static Options Run(string transport, bool write = false, bool longRun = false) =>
            new Options(transport, "u", write, longRun);

        [Fact]
        public void HasThePythonHilsIds()
        {
            Assert.Equal(new[]
            {
                "smoke.quick", "stream.rest", "link.reconnect_loop", "stream.in_stream", "link.data_rate", "classic.idle_start",
                "config.sampling_rate", "stream.rollover", "stream.in_stream_overlap", "link.start_on_connected", "soak.config_sessions",
            }, Item.All.Select(i => i.Id));
        }

        [Fact]
        public void TheRoutineRunIsTheQuickItemsItsLinkAllows()
        {
            var ble = Item.All.Where(i => i.NotRunBecause(Run("ble")) == null).Select(i => i.Id);
            Assert.Equal(new[] { "smoke.quick", "stream.rest", "link.reconnect_loop", "stream.in_stream", "link.data_rate" }, ble);
            var classic = Item.All.Where(i => i.NotRunBecause(Run("classic")) == null).Select(i => i.Id);
            Assert.Contains("classic.idle_start", classic);
            Assert.All(Item.All.Where(i => i.NotRunBecause(Run("classic")) == null), i => Assert.Equal(ItemKind.Quick, i.Kind));
        }

        [Fact]
        public void WritesAndLongRunsAreOptIns()
        {
            var config = Item.All.Single(i => i.Id == "config.sampling_rate");
            var rollover = Item.All.Single(i => i.Id == "stream.rollover");
            Assert.Contains("--write", config.NotRunBecause(Run("ble")));
            Assert.Null(config.NotRunBecause(Run("ble", write: true)));
            Assert.Contains("--long", rollover.NotRunBecause(Run("classic")));
            Assert.Null(rollover.NotRunBecause(Run("classic", longRun: true)));
        }

        [Fact]
        public void EveryItemNotRunSaysWhy()
        {
            foreach (var o in new[] { Run("ble"), Run("classic"), Run("ble", true, true) })
                foreach (var item in Item.All)
                {
                    var why = item.NotRunBecause(o);
                    Assert.True(why == null ? item.Body != null : why.Length > 0, item.Id);
                }
            Assert.Contains("classic", Item.All.Single(i => i.Id == "classic.idle_start").NotRunBecause(Run("ble")));
        }

        [Theory]
        [InlineData(51.2, 51.2, true)]
        [InlineData(512, 514.5, true)]
        [InlineData(512, 515, false)]
        [InlineData(256, 51.2, false)]
        public void MatchesARateWithinHalfAPercent(double asked, double got, bool matches) =>
            Assert.Equal(matches, Item.RateMatches(asked, got));
    }

    public class ChecksTests
    {
        private const double Wrap = 1 << 24;

        /// <summary>A stream at <paramref name="rateHz"/>, from <paramref name="firstTick"/>, without the samples in <paramref name="skip"/>.</summary>
        private static StreamRecord Stream(double rateHz, int count, double firstTick = 1000, ISet<int>? skip = null,
            double accel = 9.81, double tickHz = 32768)
        {
            var s = new StreamRecord(rateHz);
            var period = Math.Round(tickHz / rateHz);
            for (var i = 0; i < count; i++)
            {
                if (skip?.Contains(i) == true) continue;
                var tick = (firstTick + i * period) % Wrap;
                s.Ticks.Add(tick);
                s.Arrived.Add(i / rateHz);
                s.Accel.Add((0, 0, accel));
                s.CalibratedMs.Add((firstTick + i * period) * 1000 / 32768);
            }
            return s;
        }

        [Theory]
        [InlineData("shimmer3", 51.2, 51.2)]
        [InlineData("shimmer3r", 51.2, 51.2)]
        [InlineData("shimmer3", 1000, 32768.0 / 33)]
        [InlineData("shimmer3r", 1000, 1024)]
        [InlineData("shimmer3r", 512, 512)]
        public void TheEffectiveRateIsAShimmer3RsEvenDivider(string platform, double rate, double effective) =>
            Assert.Equal(effective, Checks.EffectiveRateHz(platform, rate), 6);

        [Fact]
        public void AWholeStreamPasses()
        {
            var f = Checks.Of(Stream(51.2, 1024), "shimmer3r");
            Assert.Equal(1024, f.Samples);
            Assert.Equal(0, f.Missing);
            Assert.Equal(0, f.Repeated);
            Assert.Equal(51.2, f.MeasuredHz, 6);
            Assert.Equal(1 / 51.2, f.LongestSilenceS, 6);
            Assert.Equal(9.81, f.AccelMs2!.Value, 6);
            Assert.Empty(Checks.Failures(f));
            Assert.Equal("1024 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 20 ms, accel 9.81 m/s^2", f.Summary());
        }

        [Fact]
        public void LossIsAGapInTheUnitsOwnTimestamps()
        {
            var f = Checks.Of(Stream(51.2, 100, skip: new HashSet<int> { 10, 11 }), "shimmer3");
            Assert.Equal(98, f.Samples);
            Assert.Equal(2, f.Missing);
            Assert.Equal(2.0, f.LossPercent, 6);
            Assert.Contains("2 samples missing (2.00 %, over 1 %)", Checks.Failures(f));
            Assert.Empty(Checks.Failures(f, maxLossPercent: 20, maxSilenceS: 2, accelToleranceMs2: null));
        }

        [Fact]
        public void TheCounterWrapsWithoutLossOrAFaultInTheTimeline()
        {
            var s = Stream(51.2, 200, firstTick: Wrap - 640 * 50 + 100);
            var f = Checks.Of(s, "shimmer3");
            Assert.Equal(0, f.Missing);
            Assert.Equal(1, Checks.Wraps(s.Ticks));
            Assert.Empty(Checks.TimelineFaults(s));
        }

        [Fact]
        public void AWrongUnwrapIsATimelineFault()
        {
            var s = Stream(51.2, 200, firstTick: Wrap - 640 * 50 + 100);
            for (var i = 50; i < s.CalibratedMs.Count; i++) s.CalibratedMs[i] -= Wrap * 1000 / 32768;  // a 512 s step back
            var faults = Checks.TimelineFaults(s);
            Assert.Single(faults);
            Assert.StartsWith("sample 50: the timeline stepped -", faults[0]);
        }

        [Fact]
        public void AnUnstampedRecordIsNotComparedAndManyFaultsAreSummed()
        {
            var s = Stream(51.2, 20);
            s.Ticks[5] = 0;
            Assert.Empty(Checks.TimelineFaults(s));
            for (var i = 0; i < s.CalibratedMs.Count; i++) s.CalibratedMs[i] *= 2;
            var faults = Checks.TimelineFaults(s);
            Assert.Equal(4, faults.Count);
            Assert.Matches(@"^and \d+ more$", faults[3]);
        }

        [Fact]
        public void RepeatsRateSilenceAndAccelEachFail()
        {
            var s = Stream(51.2, 100, accel: 11.5);
            s.Ticks[50] = s.Ticks[49];
            s.Arrived[60] += 3;
            var problems = Checks.Failures(Checks.Of(s, "shimmer3"));
            Assert.Contains(problems, p => p.StartsWith("a timestamp repeated 1 time(s)"));
            Assert.Contains(problems, p => p.StartsWith("the stream went silent for "));
            Assert.Contains("accel at rest is 11.50 m/s^2, more than 1 from 9.81", problems);
        }

        [Fact]
        public void AStreamAtAnotherRateFails()
        {
            var problems = Checks.Failures(Checks.Of(Restamp(Stream(51.2, 100), 102.4), "shimmer3"));
            Assert.Contains(problems, p => p.StartsWith("the rate is 51.200 Hz, not 102.400"));
        }

        private static StreamRecord Restamp(StreamRecord s, double rateHz)
        {
            var other = new StreamRecord(rateHz);
            other.Ticks.AddRange(s.Ticks);
            other.Arrived.AddRange(s.Arrived);
            return other;
        }

        [Fact]
        public void TooFewSamplesSaySo() =>
            Assert.Equal(new[] { "only 1 sample(s) arrived" }, Checks.Failures(Checks.Of(Stream(51.2, 1), "shimmer3")));
    }

    public class ReportTests
    {
        private static readonly UnitInfo Unit = new("Shimmer3R-2F31", "shimmer3r", "E8CBED5A2F31", "ble", "Shimmer3R, LogAndStream v1.01.022");

        [Fact]
        public void AnItemIsTheWorstOfItsRuns()
        {
            var r = new Report();
            r.Record("stream.rest", Status.Pass, "a");
            r.Record("stream.rest", Status.Fail, "b");
            r.Record("stream.rest", Status.NotCovered, "c");
            r.Record("link.data_rate", Status.Pass, "d");
            r.Record("link.data_rate", Status.NotCovered, "e");
            Assert.Equal(new[] { ("link.data_rate", "not_covered", 2), ("stream.rest", "fail", 3) }, r.Results);
            Assert.True(r.Failed);
        }

        [Fact]
        public void WritesThePythonHilsSchema()
        {
            var r = new Report();
            r.Record("stream.rest", Status.Pass, "x");
            r.Record("stream.rest", Status.Pass, "y");
            r.Record("smoke.quick", Status.Pass, new string('n', 2500));
            var json = r.ToJson("abc+dirty", "0.1.0", 19, null, "bench-a", "Microsoft Windows 10.0.26200", new DateTimeOffset(2026, 11, 6, 9, 30, 15, 123, TimeSpan.Zero), 61.6, Unit);
            Assert.Equal("shimmer-logandstream-hil-report/1", (string?)json["schema"]);
            Assert.Equal("automated", (string?)json["kind"]);
            Assert.Equal("shimmer-logandstream", (string?)json["subject"]);
            Assert.Equal("csharp", (string?)json["binding"]);
            Assert.Equal("Microsoft Windows 10.0.26200", (string?)json["os"]);
            Assert.Equal("", (string?)json["operator"]);
            Assert.Equal("abc+dirty", (string?)json["commit"]);
            Assert.Equal(19u, (uint?)json["library"]!["abi"]);
            Assert.Equal("csharp", (string?)json["library"]!["binding"]);
            Assert.Equal("2026-11-06T09:30:15Z", (string?)json["created"]);
            Assert.Equal(62, (long?)json["duration_s"]);
            var unit = json["units"]![0]!;
            Assert.Equal("E8CBED5A2F31", (string?)unit["mac"]);
            Assert.Equal("ble", (string?)unit["transports"]![0]);
            Assert.Equal("Shimmer3R, LogAndStream v1.01.022", (string?)unit["identity"]);
            var results = json["results"]!.AsArray();
            Assert.Equal(new[] { "smoke.quick", "stream.rest" }, results.Select(x => (string?)x!["id"]));
            Assert.Equal(2000, ((string?)results[0]!["note"])!.Length);
            Assert.Equal("x; y", (string?)results[1]!["note"]);
            Assert.Equal(2, (int?)results[1]!["runs"]);
            Assert.Equal(new[] { "id", "status", "runs", "note" }, results[1]!.AsObject().Select(p => p.Key));
        }

        [Fact]
        public void AReportedPathNamesNoUser()
        {
            var root = Path.Combine(Path.GetTempPath(), "checkout");
            var home = Path.Combine(Path.GetTempPath(), "home");
            Assert.Null(Report.ReportedPath(null, root, home));
            Assert.Equal("target/release/x.dll", Report.ReportedPath(Path.Combine(root, "target", "release", "x.dll"), root, home));
            Assert.Equal("~/build/x.dll", Report.ReportedPath(Path.Combine(home, "build", "x.dll"), root, home));
            var elsewhere = Path.Combine(Path.GetTempPath(), "elsewhere.dll");
            Assert.Equal(elsewhere, Report.ReportedPath(elsewhere, root, home));
        }

        [Fact]
        public void TheTextIsIndentedLfWithAFinalNewline()
        {
            var text = Report.Text(new JsonObject { ["a"] = 1, ["b"] = new JsonArray(1, 2) });
            Assert.DoesNotContain("\r", text);
            Assert.EndsWith("}\n", text);
            Assert.StartsWith("{\n  \"a\": 1,", text);
        }

        [Fact]
        public void TheOutputGoesInHilOutWithTheBinding() =>
            Assert.Equal(System.IO.Path.Combine("repo", "hil", "out", "20261106-093015-csharp"),
                Report.OutDirectory("repo", new DateTime(2026, 11, 6, 9, 30, 15)));

        [Fact]
        public void FindsTheCheckoutFromTheBuild()
        {
            var checkout = Report.Checkout(AppContext.BaseDirectory);
            Assert.NotNull(checkout);
            Assert.True(System.IO.File.Exists(System.IO.Path.Combine(checkout!, "hil", "README.md")));
        }
    }

    public class TargetTests
    {
        private static readonly PairedPort[] Paired =
        {
            new("COM7", "E8CBED5A2F31", "Shimmer3R-2F31"),
            new("COM9", "E8EB1B713E36", "Shimmer3-3E36"),
            new("COM12", "EC06D80D86F8", "Shimmer3R-86F8"),
        };

        [Theory]
        [InlineData("Shimmer3R-2F31", "COM7")]
        [InlineData("shimmer3-3e36", "COM9")]
        [InlineData("EC:06:D8:0D:86:F8", "COM12")]
        [InlineData("COM9", "COM9")]
        [InlineData("COM30", "COM30")]
        [InlineData("/dev/cu.Shimmer3R-2F31", "/dev/cu.Shimmer3R-2F31")]
        public void FindsAClassicPort(string unit, string port) => Assert.Equal(port, Targets.PickClassic(Paired, unit).Port);

        [Theory]
        [InlineData("Shimmer3R")]          // two of them
        [InlineData("Shimmer3R-0000")]     // none
        [InlineData("001122334455")]       // not paired
        public void RefusesAnUnclearClassicUnit(string unit) =>
            Assert.Throws<InvalidOperationException>(() => Targets.PickClassic(Paired, unit));

        [Theory]
        [InlineData(@"7&1C7C4A63&0&E8CBED5A2F31_C00000000", "E8CBED5A2F31")]
        [InlineData(@"7&1c7c4a63&0&e8cbed5a2f31_c00000003", "E8CBED5A2F31")]
        [InlineData(@"7&1C7C4A63&0&000000000000_00000002", null)]
        [InlineData(@"8&2a1&0&BluetoothDevice_E8CBED5A2F31", null)]
        public void ReadsTheMacOfAPortsDevice(string instance, string? mac) => Assert.Equal(mac, Targets.MacOfInstance(instance));

        [Fact]
        public void ReadsAPairedName()
        {
            Assert.Equal("Shimmer3R-2F31", Targets.PairedName(new byte[] { 0x53, 0x68, 0x69, 0x6D, 0x6D, 0x65, 0x72, 0x33, 0x52, 0x2D, 0x32, 0x46, 0x33, 0x31, 0, 0x41 }));
            Assert.Equal("", Targets.PairedName(null));
        }

        [Fact]
        public void PicksTheFirstBleDeviceWhoseNameStartsWithTheUnit()
        {
            var found = new[]
            {
                new BleDevice("S3BLE-3E36", "E8:EB:1B:71:3E:36", -50),
                new BleDevice("Shimmer3R-2F31-BLE", "E8:CB:ED:5A:2F:31", -60),
                new BleDevice("Shimmer3R-86F8-BLE", "EC:06:D8:0D:86:F8", -70),
            };
            Assert.Equal("E8:CB:ED:5A:2F:31", Targets.PickBle(found, "Shimmer3R-2F31")!.Address);
            Assert.Equal("E8:CB:ED:5A:2F:31", Targets.PickBle(found, "Shimmer3R")!.Address);
            Assert.Equal("E8:EB:1B:71:3E:36", Targets.PickBle(found, "s3ble-3e36")!.Address);
            Assert.Null(Targets.PickBle(found, "Shimmer3-3E36"));
        }
    }
}
