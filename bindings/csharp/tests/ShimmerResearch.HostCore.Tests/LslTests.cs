// The LSL stream's description, clock and outlet (C ABI 51) through the C# binding. The
// rules are the core's (tests/library/stream_clock.rs, tests/logandstream/lsl_stream.rs, tests/ffi/abi.rs); these hold the binding to carrying them out.
//
// The clock trace lsl_stream_clock is in conformance/library-traces until every binding replays it:
// the other bindings' replays assert on a header they do not know, so it cannot move to
// conformance/traces before they do.

using System;
using System.IO;
using System.Linq;
using ShimmerResearch.HostCore.LogAndStream;
using Xunit;

namespace ShimmerResearch.HostCore.Tests
{
    public class LslTests
    {
        private const string ClockHeader = "shimmer-host-core-stream-clock-trace\t1";

        private static string[] Lines(string path) =>
            File.ReadAllText(path).Replace("\r\n", "\n").Split('\n').Where(l => l.Length > 0).ToArray();

        /// <summary>A protocol taken through a recorded session's handshake, by the trace's own calls.</summary>
        private static LogAndStreamProtocol Connected(string name, string? macHex = null)
        {
            var lines = Lines(TraceReplayTests.TracePath(name));
            // macHex (12 hex digits) is the recorded unit's MAC in the configuration it reads.
            if (macHex != null) lines = lines.Select(l => l.Replace("e747aa7d2f31", macHex)).ToArray();
            var p = new LogAndStreamProtocol();
            foreach (var line in lines.Skip(1))
            {
                var call = line.Split('\t');
                if (call[0] != "call") continue;
                long m = long.Parse(call[2]), w = long.Parse(call[3]);
                switch (call[1])
                {
                    case "connect": p.Connect(m, w); break;
                    case "receive": p.Receive(TraceReplayTests.FromHex(call[4]), m, w); break;
                    case "tick": p.Tick(m, w); break;
                }
                if (p.Channels.Count > 0) return p;
            }
            p.Dispose();
            throw new InvalidOperationException(name + " never reached INITIALISED");
        }

        private static string Bits(double v) => BitConverter.DoubleToInt64Bits(v).ToString("x16");

        private static double FromBits(string h) => BitConverter.Int64BitsToDouble(Convert.ToInt64(h, 16));

        [Fact]
        public void AConnectedShimmer3RIsDescribedAsConsensysNamesItsStream()
        {
            using var p = Connected("shimmer3r_session");
            using (var d = LslStream.Describe(p))
            {
                Assert.Equal("Shimmer_2F31", d.Name);
                Assert.Equal("Sensor_Data", d.Type);
                Assert.Equal("E747AA7D2F31", d.SourceId);
                Assert.Equal(51.2, d.NominalRate);
                var want = new[]
                {
                    ("Clock 3_LSB", "Ticks", "Timestamp"),
                    ("Accel_LN_X", "m/(s^2)", "Low-Noise Accelerometer"), ("Accel_LN_Y", "m/(s^2)", "Low-Noise Accelerometer"), ("Accel_LN_Z", "m/(s^2)", "Low-Noise Accelerometer"),
                    ("Gyro_X", "deg/s", "Gyroscope"), ("Gyro_Y", "deg/s", "Gyroscope"), ("Gyro_Z", "deg/s", "Gyroscope"),
                    ("Mag_X", "local_flux", "Magnetometer"), ("Mag_Y", "local_flux", "Magnetometer"), ("Mag_Z", "local_flux", "Magnetometer"),
                    ("Battery", "mV", "Battery Voltage"), ("Batt_Percentage", "%", "Battery Voltage"),
                };
                Assert.Equal(want, d.Channels.Select(c => (c.Label, c.Unit, c.Type)).ToArray());
                // The stream's channel is the protocol's calibrated column of that name.
                foreach (var c in d.Channels) Assert.Equal(c.Label, p.Channels[c.Index].Name);
                Assert.Equal(
                    new[]
                    {
                        ("manufacturer", "Shimmer"), ("model", "Shimmer3R GSR+ (SR48-8-1)"),
                        ("serial_number", "E747AA7D2F31"), ("firmware", "LogAndStream v1.01.016"),
                    },
                    d.Acquisition.Select(kv => (kv.Key, kv.Value)).ToArray());
            }
            using var named = LslStream.Describe(p, "Lab", "EEG");
            Assert.Equal(("Lab", "EEG", "E747AA7D2F31"), (named.Name, named.Type, named.SourceId));
        }

        [Fact]
        public void ADeviceBeforeItsHandshakeHasNoStream()
        {
            using var p = new LogAndStreamProtocol();
            var e = Assert.Throws<InvalidOperationException>(() => LslStream.Describe(p));
            Assert.Contains("no channels", e.Message);
        }

        [Theory]
        [InlineData("000000000000")]
        [InlineData("ffffffffffff")]
        public void ADeviceWithNoMacHasAStreamOnlyWhenNamed(string blank)
        {
            using var p = Connected("shimmer3r_session", blank);
            foreach (var name in new string?[] { null, "" })
            {
                var e = Assert.Throws<InvalidOperationException>(() => LslStream.Describe(p, name));
                Assert.Contains("MAC address is unknown", e.Message);
            }
            using var d = LslStream.Describe(p, "Lab");
            Assert.Equal(("Lab", "Lab"), (d.Name, d.SourceId));
            // A C string ends at a NUL: two names that differ only after one would become one stream.
            Assert.Contains("NUL character", Assert.Throws<ArgumentException>(() => LslStream.Describe(p, "bench\0A")).Message);
            Assert.Contains("NUL character", Assert.Throws<ArgumentException>(() => LslStream.Describe(p, "bench", "Sensor\0Data")).Message);
            // liblsl puts a name in quotes unescaped when it looks the stream up: an apostrophe breaks that.
            Assert.Contains("apostrophe or a line break", Assert.Throws<ArgumentException>(() => LslStream.Describe(p, "O'Brien")).Message);
            Assert.Contains("apostrophe or a line break", Assert.Throws<ArgumentException>(() => LslStream.Describe(p, "bench", "Sensor'Data")).Message);
            Assert.Contains("apostrophe or a line break", Assert.Throws<ArgumentException>(() => LslStream.Describe(p, "a\nb")).Message);
            Assert.Contains("apostrophe or a line break", Assert.Throws<ArgumentException>(() => LslStream.Describe(p, "bench", "a\rb")).Message);
        }

        [Fact]
        public void TheStreamClockTraceIsReplayedToTheLastBit()
        {
            var lines = Lines(Path.Combine(TraceReplayTests.Root, "conformance", "library-traces", "lsl_stream_clock.trace"));
            Assert.Equal(ClockHeader, lines[0]);
            StreamClock? clock = null;
            var stamps = 0;
            var i = 1;
            while (i < lines.Length)
            {
                var call = lines[i].Split('\t');
                Assert.Equal("call", call[0]);
                var op = call[1];
                if (op == "new" || op == "newparams")
                {
                    clock?.Dispose();
                    clock = op == "new"
                        ? new StreamClock()
                        : new StreamClock(FromBits(call[2]), FromBits(call[3]), FromBits(call[4]), FromBits(call[5]), FromBits(call[6]), FromBits(call[7]), FromBits(call[8]));
                    i++;
                    continue;
                }
                var want = lines[i + 1].Split('\t');
                var at = $" (line {i + 2})";
                if (op == "stamp")
                {
                    Assert.Equal("stamp", want[0]);
                    var got = clock!.Stamp(FromBits(call[2]), FromBits(call[3]));
                    Assert.Equal(want[1], Bits(got));
                    Assert.True(want[2] == Bits(clock.Offset), "offset" + at);
                    Assert.True(want[3] == Bits(clock.DriftPpm), "drift" + at);
                    Assert.True(want[4] == (clock.WarmedUp ? "1" : "0"), "warmed up" + at);
                    stamps++;
                }
                else if (op == "latency")
                {
                    Assert.Equal("latency", want[0]);
                    clock!.ClockOffsetMs = FromBits(call[2]);
                    Assert.True(want[1] == Bits(clock.ClockOffsetMs), "latency" + at);
                }
                else
                {
                    Assert.Equal("reset", op);
                    Assert.Equal("reset", want[0]);
                    clock!.Reset();
                    Assert.True(want[1] == Bits(clock.Offset), "offset" + at);
                    Assert.True(want[2] == Bits(clock.DriftPpm), "drift" + at);
                    Assert.True(want[3] == (clock.WarmedUp ? "1" : "0"), "warmed up" + at);
                }
                i += 2;
            }
            clock!.Dispose();
            Assert.Equal(1619, stamps);
        }

        [Fact]
        public void AClockRefusesBadSettingsAndIsNotAClockOnceDisposed()
        {
            var e = Assert.Throws<ArgumentException>(() => new StreamClock(0.0, 1.0, 10.0, 30.0, 0.0, 0.0, 0.0));
            Assert.Contains("positive", e.Message);
            using (var c = new StreamClock(60.0, 1.0, 10.0, 30.0, 0.0, 0.0, 0.0)) Assert.True(double.IsNaN(c.Offset));
            var closed = new StreamClock();
            closed.Dispose();
            closed.Dispose();
            Assert.Throws<ObjectDisposedException>(() => closed.Stamp(1.0, 2.0));
        }

        [Fact]
        public void AClockIsWarmedUpAfterASecondOfDeviceTimeAndAgainAfterARestart()
        {
            using (var c = new StreamClock())
            {
                Assert.False(c.WarmedUp); // nothing stamped
                c.Stamp(10.0, 10.2);
                Assert.False(c.WarmedUp);
                c.Stamp(10.99, 11.2);
                Assert.False(c.WarmedUp);
                c.Stamp(11.0, 11.2);
                Assert.True(c.WarmedUp); // a second of device time
                c.Stamp(0.5, 11.5); // the device restarted
                Assert.False(c.WarmedUp);
            }
            var e = Assert.Throws<ArgumentException>(() => new StreamClock(60.0, 1.0, 10.0, 30.0, 0.0, 0.0, -1.0));
            Assert.Contains("positive", e.Message);
        }

        [Fact]
        public void AClockStampsNeverAfterArrivalToWithinRoundingAndIgnoresTimesThatAreNotNumbers()
        {
            using var c = new StreamClock();
            Assert.True(double.IsNaN(c.Stamp(double.NaN, 5.0)));
            Assert.True(double.IsNaN(c.Stamp(1.0, double.PositiveInfinity)));
            Assert.True(double.IsNaN(c.Offset)); // nothing was learned
            for (var k = 0; k < 100; k++)
            {
                var arrival = 100.0 + k / 50.0 + 0.03;
                Assert.True(c.Stamp(12.5 + k / 50.0, arrival) <= arrival + 1e-9);
            }
        }

        [Fact]
        public void TheClockOffsetTakesEveryStampEarlierAndIsChecked()
        {
            using (var plain = new StreamClock())
            using (var shifted = new StreamClock())
            {
                Assert.Equal(0.0, shifted.ClockOffsetMs);
                shifted.ClockOffsetMs = 16.9;
                Assert.Equal(16.9, shifted.ClockOffsetMs, 9);
                for (var k = 0; k < 3000; k++)
                {
                    var device = 100.0 + k / 100.0;
                    var arrival = device + 0.04 + 0.002 * (k % 7);
                    var a = plain.Stamp(device, arrival);
                    var b = shifted.Stamp(device, arrival);
                    Assert.True(b <= arrival + 1e-12);
                    Assert.Equal(0.0169, a - b, 9);
                }
                Assert.Equal(0.0169, plain.Offset - shifted.Offset, 9);
                Assert.Equal(plain.DriftPpm, shifted.DriftPpm);
                shifted.Reset();
                Assert.Equal(16.9, shifted.ClockOffsetMs, 9); // a reset keeps it
                foreach (var bad in new[] { -1.0, double.NaN, double.PositiveInfinity, 10001.0 })
                {
                    var e = Assert.Throws<ArgumentOutOfRangeException>(() => shifted.ClockOffsetMs = bad);
                    Assert.Contains("milliseconds", e.Message);
                }
                Assert.Equal(16.9, shifted.ClockOffsetMs, 9);
            }
        }

        [Fact]
        public void AnOutletIsThereOnlyWhereTheLibraryHasLiblsl()
        {
            using var p = Connected("shimmer3r_session");
            using var d = LslStream.Describe(p, "CsOutlet_" + Environment.TickCount64);
            if (!LslOutlet.IsAvailable)
            {
                Assert.True(double.IsNaN(LslOutlet.LocalClock()));
                var e = Assert.Throws<NotSupportedException>(() => new LslOutlet(d));
                Assert.Contains("lsl-outlet", e.Message);
                return;
            }
            Assert.True(LslOutlet.LocalClock() > 0);
            var sample = Enumerable.Repeat(1.5, d.Channels.Count).ToArray();
            var o = new LslOutlet(d);
            try
            {
                Assert.False(o.HasConsumers);
                o.Push(sample, LslOutlet.LocalClock());
                var bad = Assert.Throws<ArgumentException>(() => o.Push(new double[11]));
                Assert.Contains("12 channels, not 11", bad.Message);
                // -1 is liblsl's "deduced from the last sample": not a time. Any other negative one is.
                foreach (var t in new[] { -1.0, double.NaN, double.PositiveInfinity })
                    Assert.Contains("not a finite number, or is -1", Assert.Throws<ArgumentException>(() => o.Push(sample, t)).Message);
                o.Push(sample, -2.0);
            }
            finally { o.Dispose(); }
            Assert.Throws<ObjectDisposedException>(() => o.Push(sample));
        }

        [Fact]
        public void OpeningAnOutletWaitsForAnotherCallOnTheSameDescription()
        {
            if (!LslOutlet.IsAvailable) return;
            using var p = Connected("shimmer3r_session");
            using var d = LslStream.Describe(p, "CsGate_" + Environment.TickCount64);
            var gate = typeof(StreamDescription).GetField("Gate", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic)!.GetValue(d)!;
            LslOutlet? opened = null;
            System.Threading.Tasks.Task open;
            lock (gate) // a call on the description is in progress
            {
                open = System.Threading.Tasks.Task.Run(() => opened = new LslOutlet(d));
                Assert.False(open.Wait(500), "the outlet was opened while another call held the description");
            }
            Assert.True(open.Wait(10000), "the outlet did not open once the description was free");
            opened!.Dispose();
            // And several threads opening from one description at once all succeed.
            var all = Enumerable.Range(0, 8).Select(_ => System.Threading.Tasks.Task.Run(() => { using var o = new LslOutlet(d); })).ToArray();
            Assert.True(System.Threading.Tasks.Task.WaitAll(all, 20000));
        }

        [Fact]
        public void ACloseDuringCallsOnOtherThreadsIsSafe()
        {
            if (!LslOutlet.IsAvailable) return;
            for (var round = 0; round < 20; round++)
            {
                using var p = Connected("shimmer3r_session");
                using var d = LslStream.Describe(p, "CsRace_" + Environment.TickCount64 + "_" + round);
                var clock = new StreamClock();
                var outlet = new LslOutlet(d);
                var sample = new double[d.Channels.Count];
                using var go = new System.Threading.ManualResetEventSlim(false);
                var failure = new System.Collections.Concurrent.ConcurrentQueue<Exception>();
                var tasks = Enumerable.Range(0, 4).Select(kind => System.Threading.Tasks.Task.Run(() =>
                {
                    go.Wait();
                    try
                    {
                        for (var i = 0; i < 20000; i++)
                        {
                            switch (kind)
                            {
                                case 0: outlet.Push(sample); break;
                                case 1: _ = outlet.HasConsumers; break;
                                case 2: clock.Stamp(i * 0.01, i * 0.01 + 0.02); break;
                                default: _ = clock.DriftPpm; break;
                            }
                        }
                    }
                    catch (ObjectDisposedException) { } // a late caller is told "closed", nothing else
                    catch (Exception e) { failure.Enqueue(e); }
                })).ToArray();
                go.Set();
                System.Threading.Thread.Sleep(5);
                outlet.Dispose();
                clock.Dispose();
                outlet.Dispose(); // twice is fine
                Assert.True(System.Threading.Tasks.Task.WaitAll(tasks, 10000), "a task did not finish");
                Assert.Empty(failure);
            }
        }
    }
}
