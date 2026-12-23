// C ABI 50: the clock-drift monitor. The fit, this host's clock being set and the device's clock
// stepping, a new baseline and a reset, the readings, and their CSV rows.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.Interop;
using Xunit;

namespace ShimmerResearch.HostCore.Tests
{
    public class Abi50Tests
    {
        /// <summary>2025-06-15T15:06:40Z.</summary>
        private const double T0 = 1_750_000_000.0;

        private const string Names = "host_iso,host_unix_s,device_unix_s,offset_s,rtt_ms,perf_monotonic_s";

        private static string Header() => File.ReadAllText(Path.Combine(TraceReplayTests.Root, "include", "shimmer_host_core.h"));

        /// <summary><paramref name="n"/> readings every <paramref name="everyS"/> seconds from T0, of a device whose clock runs <paramref name="ppm"/> fast.</summary>
        private static void Feed(ClockDriftMonitor drift, int n, double ppm, double everyS = 300.0)
        {
            for (var i = 0; i < n; i++)
            {
                var since = i * everyS;
                drift.Add(T0 + since, T0 + since + ppm / 1e6 * since, 40.0, since * 1000.0);
            }
        }

        private static void Near(double expected, double? actual, double tolerance)
        {
            Assert.NotNull(actual);
            Assert.True(Math.Abs(actual!.Value - expected) <= tolerance, $"{actual} is not within {tolerance} of {expected}");
        }

        [Fact]
        public void TheBindingIsAtAbi50AndItsCodesAreTheHeaders()
        {
            Assert.Equal(50u, Abi.Version);
            Assert.Equal(Abi.Version, Library.AbiVersion);
            var header = Header();
            Assert.Equal("50", Regex.Match(header, @"^#define SHIMMER_HOST_CORE_ABI_VERSION (\d+)", RegexOptions.Multiline).Groups[1].Value);
            var codes = Regex.Matches(header, @"^#define SHIMMER_CLOCK_DRIFT_(\w+) (\d+)", RegexOptions.Multiline).Cast<Match>()
                .ToDictionary(m => m.Groups[1].Value, m => int.Parse(m.Groups[2].Value));
            Assert.Equal(new Dictionary<string, int>
            {
                ["READING"] = (int)ClockDriftEventKind.Reading,
                ["HOST_STEP"] = (int)ClockDriftEventKind.HostStep,
                ["DEVICE_STEP"] = (int)ClockDriftEventKind.DeviceStep,
            }, codes);
            Assert.Equal(3, Enum.GetValues(typeof(ClockDriftEventKind)).Length);
            // Every call the header declares for the monitor is one the binding declares, and no other.
            var inHeader = Regex.Matches(header, @"\b(shimmer_host_core_clock_drift_\w+)\(").Cast<Match>()
                .Select(m => m.Groups[1].Value).Distinct().OrderBy(n => n, StringComparer.Ordinal).ToList();
            var declared = typeof(Native).GetMethods().Select(m => m.Name)
                .Where(n => n.StartsWith("shimmer_host_core_clock_drift_", StringComparison.Ordinal)).OrderBy(n => n, StringComparer.Ordinal).ToList();
            Assert.Equal(inHeader, declared);
            Assert.Equal(15, declared.Count);
        }

        [Fact]
        public void TheFitRecoversTheRateADeviceDriftsAt()
        {
            using var drift = new ClockDriftMonitor();
            Assert.Null(drift.Ppm);
            Assert.Equal(0, drift.ElapsedMinutes);
            Feed(drift, 1, 100.0);
            Assert.Null(drift.Ppm);
            drift.Reset();
            Feed(drift, 12, 49.4);
            Near(49.4, drift.Ppm, 0.0005);
            Assert.Equal((0, 0), (drift.DeviceSteps, drift.HostSteps));
            Near(55.0, drift.ElapsedMinutes, 55.0 * 1e-6);
        }

        [Fact]
        public void AWallClockJumpIsThisHostsAndStartsTheSeriesAgain()
        {
            using var drift = new ClockDriftMonitor();
            Feed(drift, 5, 1000.0);
            var last = drift.Readings.Last();
            // This host's clock is set back 1.4 s while its monotonic clock runs the usual 300 s.
            var e = drift.Add(last.HostS + 300 - 1.4, last.DeviceS + 300, 40.0, last.MonotonicMs + 300_000);
            Assert.Equal(ClockDriftEventKind.HostStep, e.Kind);
            Near(-1.4, e.StepS, 1e-6);
            Assert.Equal((1, 0), (drift.HostSteps, drift.DeviceSteps));
            Assert.Single(drift.Readings);
            Assert.Null(drift.Ppm);
        }

        [Fact]
        public void ADeviceClockStepIsCountedAndStaysInTheSeries()
        {
            using var drift = new ClockDriftMonitor();
            Feed(drift, 3, 0.0);
            var last = drift.Readings.Last();
            var e = drift.Add(last.HostS + 300, last.DeviceS + 300 + 2.5, 40.0, last.MonotonicMs + 300_000);
            Assert.Equal(ClockDriftEventKind.DeviceStep, e.Kind);
            Near(2.5, e.StepS, 1e-6);
            Assert.Equal((1, 0), (drift.DeviceSteps, drift.HostSteps));
            Assert.Equal(4, drift.Readings.Count);
            // A plain reading after it: no step.
            last = drift.Readings.Last();
            e = drift.Add(last.HostS + 300, last.DeviceS + 300, 40.0, last.MonotonicMs + 300_000);
            Assert.Equal(new ClockDriftEvent(ClockDriftEventKind.Reading, 0.0), e);
            Assert.Equal(new ClockDriftEvent(ClockDriftEventKind.Reading), e);
        }

        [Fact]
        public void ANewBaselineKeepsTheStepCountsAndAResetClearsThem()
        {
            using var drift = new ClockDriftMonitor();
            Feed(drift, 3, 0.0);
            var last = drift.Readings.Last();
            drift.Add(last.HostS + 300, last.DeviceS + 302.5, 40.0, last.MonotonicMs + 300_000);
            drift.Rebaseline();
            Assert.Empty(drift.Readings);
            Assert.Equal(1, drift.DeviceSteps);
            // The first reading after it is never a step, though the offset has moved.
            Assert.Equal(ClockDriftEventKind.Reading, drift.Add(T0 + 5000, T0 + 9000, 40.0, 5_000_000).Kind);
            drift.Reset();
            Assert.Empty(drift.Readings);
            Assert.Equal((0, 0), (drift.DeviceSteps, drift.HostSteps));
        }

        [Fact]
        public void AHostsOwnThresholds()
        {
            using (var drift = new ClockDriftMonitor(deviceStepS: 0.25, hostStepS: 0.125))
            {
                drift.Add(1024.0, 1024.0, 40.0, 0.0);
                // Half a second on the device's clock, which the library's own threshold lets through.
                Assert.Equal(ClockDriftEventKind.DeviceStep, drift.Add(1088.0, 1088.5, 40.0, 64_000.0).Kind);
                Assert.Equal(ClockDriftEventKind.HostStep, drift.Add(1152.25, 1152.5, 40.0, 128_000.0).Kind);
            }
            using (var drift = new ClockDriftMonitor())
            {
                drift.Add(1024.0, 1024.0, 40.0, 0.0);
                Assert.Equal(ClockDriftEventKind.Reading, drift.Add(1088.0, 1088.5, 40.0, 64_000.0).Kind);
            }
        }

        [Fact]
        public void TheReadingsAndTheirCsvRows()
        {
            using var drift = new ClockDriftMonitor();
            Assert.Equal(new[] { Names }, drift.CsvRows());
            Feed(drift, 2, 100.0);
            Assert.Equal(new ClockDriftReading(T0, T0, 40.0, 0.0, 0.0), drift.Readings[0]);
            var second = drift.Readings[1];
            Assert.Equal((T0 + 300, 40.0, 300_000.0), (second.HostS, second.RoundTripMs, second.MonotonicMs));
            Near(0.03, second.OffsetS, 1e-6);
            Assert.Equal(new[]
            {
                Names,
                "2025-06-15T15:06:40.000Z,1750000000.000,1750000000.00000,0.000,40,0.000",
                "2025-06-15T15:11:40.000Z,1750000300.000,1750000300.03000,0.030,40,300.000",
            }, drift.CsvRows());
            var rows = drift.CsvRows(new[]
            {
                new KeyValuePair<string, object?>("device", "Shimmer3R 95BC"),
                new KeyValuePair<string, object?>("transport", "ble"),
                new KeyValuePair<string, object?>("ppm_fit", 42.1),
                new KeyValuePair<string, object?>("note", "  line1\r\nline2  "),
            });
            Assert.Equal(new[] { "# device: Shimmer3R 95BC", "# transport: ble", "# ppm_fit: 42.1", "# note: line1 line2", Names }, rows.Take(5));
            Assert.Equal(7, rows.Count);
        }

        [Fact]
        public void AClosedMonitorThrows()
        {
            var drift = new ClockDriftMonitor();
            drift.Dispose();
            drift.Dispose();
            Assert.Throws<ObjectDisposedException>(() => drift.Add(T0, T0, 40.0, 0.0));
            Assert.Throws<ObjectDisposedException>(() => drift.Ppm);
        }
    }
}
