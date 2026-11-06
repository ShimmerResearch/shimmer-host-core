// The checks on a stream, as hil/checks.py makes them for the Python binding: loss and rate by the
// unit's own timestamps, so that a loss is a gap in its sequence rather than the PC's scheduling;
// silence on the link; the accel of a unit lying still; and the library's unwrap of the 3-byte
// counter. Ported line for line: the same arithmetic, the same limits, the same words.

using System;
using System.Collections.Generic;
using System.Linq;
using static System.FormattableString;

namespace ShimmerHil
{
    /// <summary>
    /// What a stream delivered: every sample's device timestamp (raw ticks), when each arrived
    /// (monotonic seconds), the calibrated accel where the configuration has one, and the library's
    /// calibrated timestamp (ms): its own unwrap of the raw ticks.
    /// </summary>
    public sealed class StreamRecord
    {
        public StreamRecord(double rateHz) { RateHz = rateHz; }

        public double RateHz { get; }
        public List<double> Ticks { get; } = new();
        public List<double> Arrived { get; } = new();
        public List<(double X, double Y, double Z)> Accel { get; } = new();
        public List<double> CalibratedMs { get; } = new();
    }

    public sealed record Figures(int Samples, long Missing, int Repeated, double ExpectedHz, double MeasuredHz,
        double LongestSilenceS, double? AccelMs2)
    {
        public double LossPercent
        {
            get
            {
                var total = Samples + Missing;
                return total > 0 ? 100.0 * Missing / total : 0.0;
            }
        }

        public string Summary()
        {
            var accel = AccelMs2 is { } a ? Invariant($", accel {a:F2} m/s^2") : "";
            return Invariant($"{Samples} samples, {Missing} missing ({LossPercent:F2} %), ") +
                Invariant($"{MeasuredHz:F3} Hz measured against {ExpectedHz:F3}, ") +
                Invariant($"longest silence {LongestSilenceS * 1000:F0} ms{accel}");
        }
    }

    public static class Checks
    {
        public const double TicksHz = 32768;
        public const int TimestampBits = 24;
        public const double GravityMs2 = 9.81;
        private const long Wrap = 1L << TimestampBits;

        /// <summary>
        /// The rate a unit samples at: on a Shimmer3R an odd divider samples one tick early, every
        /// 2 x floor(divider / 2) ticks (DEV-1238).
        /// </summary>
        public static double EffectiveRateHz(string platform, double rateHz)
        {
            var divider = (long)Math.Round(TicksHz / rateHz, MidpointRounding.ToEven);
            if (platform == "shimmer3r" && divider % 2 != 0) return TicksHz / (2 * (divider / 2));
            return TicksHz / divider;
        }

        /// <summary>A step between two ticks, the shorter way forward round the 3-byte counter.</summary>
        private static long Step(double a, double b) => Mod((long)b - (long)a, Wrap);

        private static long Mod(long x, long m) => ((x % m) + m) % m;

        private static double Median(IReadOnlyList<long> values)
        {
            var sorted = values.OrderBy(v => v).ToList();
            var mid = sorted.Count / 2;
            return sorted.Count % 2 == 1 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2.0;
        }

        public static Figures Of(StreamRecord stream, string platform)
        {
            var expected = EffectiveRateHz(platform, stream.RateHz);
            var period = TicksHz / expected;
            var steps = stream.Ticks.Zip(stream.Ticks.Skip(1), Step).ToList();
            var missing = steps.Where(d => d > 1.5 * period).Sum(d => (long)Math.Round(d / period, MidpointRounding.ToEven) - 1);
            var repeated = steps.Count(d => d == 0);
            var measured = steps.Count > 0 ? TicksHz / Median(steps) : 0.0;
            var gaps = stream.Arrived.Zip(stream.Arrived.Skip(1), (a, b) => b - a).ToList();
            double? accel = stream.Accel.Count > 0
                ? stream.Accel.Average(v => Math.Sqrt(v.X * v.X + v.Y * v.Y + v.Z * v.Z))
                : null;
            return new Figures(stream.Ticks.Count, missing, repeated, expected, measured,
                gaps.Count > 0 ? gaps.Max() : 0.0, accel);
        }

        /// <summary>How many times the unit's 3-byte counter wrapped: every 2^24 ticks, 512 s.</summary>
        public static int Wraps(IReadOnlyList<double> ticks) => ticks.Zip(ticks.Skip(1)).Count(p => p.Second < p.First);

        /// <summary>
        /// Where the library's calibrated timestamps do not step as the raw ticks do: its unwrap of the
        /// 3-byte counter (DEV-1023, DEV-1274). Empty if they agree throughout. A tick of 0 is a record
        /// the firmware never stamped: the steps into and out of it are not compared.
        /// </summary>
        public static List<string> TimelineFaults(StreamRecord stream, double maxErrorMs = 1.0)
        {
            var output = new List<string>();
            const long half = 1L << (TimestampBits - 1);
            var n = Math.Min(stream.Ticks.Count, stream.CalibratedMs.Count);
            for (var i = 1; i < n; i++)
            {
                double ta = stream.Ticks[i - 1], tb = stream.Ticks[i];
                double ca = stream.CalibratedMs[i - 1], cb = stream.CalibratedMs[i];
                if (ta == 0 || tb == 0) continue;
                var d = Step(ta, tb);
                var expected = (d > half ? d - Wrap : d) * 1000.0 / TicksHz;
                if (Math.Abs((cb - ca) - expected) > maxErrorMs)
                    output.Add(Invariant($"sample {i}: the timeline stepped {cb - ca:F3} ms where the ticks stepped {expected:F3} ms"));
            }
            if (output.Count > 3)
            {
                var more = output.Count - 3;
                output = output.Take(3).ToList();
                output.Add($"and {more} more");
            }
            return output;
        }

        /// <summary>What the figures fail, in words; empty if nothing.</summary>
        public static List<string> Failures(Figures f, double maxLossPercent = 1.0, double rateTolerance = 0.01,
            double maxSilenceS = 1.0, double? accelToleranceMs2 = 1.0)
        {
            var output = new List<string>();
            if (f.Samples < 2) return new List<string> { $"only {f.Samples} sample(s) arrived" };
            if (f.LossPercent > maxLossPercent)
                output.Add(Invariant($"{f.Missing} samples missing ({f.LossPercent:F2} %, over {maxLossPercent:G} %)"));
            if (f.Repeated > 0) output.Add($"a timestamp repeated {f.Repeated} time(s)");
            if (Math.Abs(f.MeasuredHz - f.ExpectedHz) > rateTolerance * f.ExpectedHz)
                output.Add(Invariant($"the rate is {f.MeasuredHz:F3} Hz, not {f.ExpectedHz:F3}"));
            if (f.LongestSilenceS > maxSilenceS)
                output.Add(Invariant($"the stream went silent for {f.LongestSilenceS:F1} s"));
            if (accelToleranceMs2 is { } tolerance && f.AccelMs2 is { } accel && Math.Abs(accel - GravityMs2) > tolerance)
                output.Add(Invariant($"accel at rest is {accel:F2} m/s^2, more than {tolerance:G} from 9.81"));
            return output;
        }
    }
}
