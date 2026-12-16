// The LSL stream's description, clock and outlet (C ABI 45) through the C# binding. The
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
        private static LogAndStreamProtocol Connected(string name)
        {
            var lines = Lines(TraceReplayTests.TracePath(name));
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
            Assert.Equal(1613, stamps);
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
            }
            finally { o.Dispose(); }
            Assert.Throws<ObjectDisposedException>(() => o.Push(sample));
        }
    }
}
