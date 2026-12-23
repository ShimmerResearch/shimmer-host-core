// The clock drift (C ABI 50): how fast a device's clock runs against this host's, measured over a
// live link, as the library fits it: its ClockDriftMonitor behind a handle.

using System;
using System.Collections.Generic;
using System.Globalization;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore
{
    /// <summary>What a reading showed when it was added (the C ABI's SHIMMER_CLOCK_DRIFT_*).</summary>
    public enum ClockDriftEventKind
    {
        /// <summary>One more reading in the series.</summary>
        Reading = Abi.ClockDriftReading,

        /// <summary>This host's wall clock was set: the series starts again from this reading.</summary>
        HostStep = Abi.ClockDriftHostStep,

        /// <summary>The device's clock stepped. The reading is in the series.</summary>
        DeviceStep = Abi.ClockDriftDeviceStep,
    }

    /// <summary>What <see cref="ClockDriftMonitor.Add"/> found.</summary>
    /// <param name="Kind">What the reading showed.</param>
    /// <param name="StepS">
    /// How far the host's clock was set (<see cref="ClockDriftEventKind.HostStep"/>) or the device's
    /// stepped (<see cref="ClockDriftEventKind.DeviceStep"/>), in seconds; 0 for a
    /// <see cref="ClockDriftEventKind.Reading"/>.
    /// </param>
    public sealed record ClockDriftEvent(ClockDriftEventKind Kind, double StepS = 0.0);

    /// <summary>The device's clock read once.</summary>
    /// <param name="HostS">This host's wall clock at the middle of the read's round trip, in seconds since the Unix epoch.</param>
    /// <param name="DeviceS">The device's clock as read, in seconds since the Unix epoch.</param>
    /// <param name="RoundTripMs">The read's round trip, in milliseconds.</param>
    /// <param name="MonotonicMs">This host's monotonic clock at the read, in milliseconds.</param>
    /// <param name="OffsetS">The device's clock less this host's, in seconds.</param>
    public sealed record ClockDriftReading(double HostS, double DeviceS, double RoundTripMs, double MonotonicMs, double OffsetS);

    /// <summary>
    /// The readings of one measurement of a device's clock against this host's, and what they show:
    /// the drift, as the least-squares slope of (device less host) against the host's time, in ppm.
    /// </summary>
    /// <remarks>
    /// A host reads the device's clock every so often and gives each reading to <see cref="Add"/>,
    /// with its own wall clock at the middle of the read's round trip and its monotonic clock
    /// (<see cref="Library.MonotonicMs"/>). Two things would spoil the fit, and <see cref="Add"/> says
    /// which a reading showed. This host's wall clock was set (NTP), seen as the wall clock and the
    /// monotonic one disagreeing about the time since the last reading: the series starts again from
    /// that reading. Or the device's clock stepped: it is counted, and the reading stays in the
    /// series. A host that writes the device's clock calls <see cref="Rebaseline"/>. No I/O and no
    /// timers of its own. Not thread-safe; dispose of it when done.
    /// </remarks>
    public sealed class ClockDriftMonitor : IDisposable
    {
        private readonly ClockDriftHandle _m;

        /// <summary>
        /// A monitor with the library's thresholds: an offset that jumps by more than 1 s is the
        /// device's clock stepping, and this host's wall and monotonic clocks disagreeing by more than
        /// 0.5 s is its clock being set.
        /// </summary>
        public ClockDriftMonitor()
        {
            Library.EnsureLoaded();
            _m = Native.shimmer_host_core_clock_drift_new();
            if (_m.IsInvalid) throw new OutOfMemoryException("the shimmer-host-core library could not make a clock-drift monitor");
        }

        /// <summary>A monitor with the host's own thresholds, both in seconds.</summary>
        /// <param name="deviceStepS">The offset jumping by more than this between readings is the device's clock stepping.</param>
        /// <param name="hostStepS">This host's wall and monotonic clocks disagreeing by more than this is its clock being set.</param>
        public ClockDriftMonitor(double deviceStepS, double hostStepS)
        {
            Library.EnsureLoaded();
            _m = Native.shimmer_host_core_clock_drift_new_with_thresholds(deviceStepS, hostStepS);
            if (_m.IsInvalid) throw new OutOfMemoryException("the shimmer-host-core library could not make a clock-drift monitor");
        }

        /// <summary>Adds a reading of the device's clock, and returns what it showed.</summary>
        /// <param name="hostS">This host's wall clock at the middle of the read's round trip, in seconds since the Unix epoch.</param>
        /// <param name="deviceS">The device's clock as read, in seconds since the Unix epoch.</param>
        /// <param name="roundTripMs">The read's round trip, in milliseconds.</param>
        /// <param name="monotonicMs">This host's monotonic clock at the read, in milliseconds.</param>
        public ClockDriftEvent Add(double hostS, double deviceS, double roundTripMs, double monotonicMs)
        {
            var m = Handle;
            var kind = Native.shimmer_host_core_clock_drift_add(m, hostS, deviceS, roundTripMs, monotonicMs);
            Library.Check(kind, "ClockDriftMonitor");
            var stepS = Native.shimmer_host_core_clock_drift_last_step_s(m);
            return kind switch
            {
                Abi.ClockDriftReading => new ClockDriftEvent(ClockDriftEventKind.Reading, stepS),
                Abi.ClockDriftHostStep => new ClockDriftEvent(ClockDriftEventKind.HostStep, stepS),
                Abi.ClockDriftDeviceStep => new ClockDriftEvent(ClockDriftEventKind.DeviceStep, stepS),
                _ => throw new ShimmerLibraryException($"unknown clock-drift event {kind} from the shimmer-host-core library"),
            };
        }

        /// <summary>
        /// Drops the readings and keeps the step counts. For when the device's clock is written: the
        /// write moves the offset, so the fit must not run across it.
        /// </summary>
        public void Rebaseline() =>
            Library.Check(Native.shimmer_host_core_clock_drift_rebaseline(Handle), "ClockDriftMonitor");

        /// <summary>Drops the readings and both step counts: a new measurement.</summary>
        public void Reset() =>
            Library.Check(Native.shimmer_host_core_clock_drift_reset(Handle), "ClockDriftMonitor");

        /// <summary>The drift in ppm, positive for a device that runs fast; null until the series has two readings at different times.</summary>
        public double? Ppm
        {
            get
            {
                var ppm = Native.shimmer_host_core_clock_drift_ppm(Handle);
                return double.IsNaN(ppm) ? (double?)null : ppm;
            }
        }

        /// <summary>How long the series under way spans, in minutes; 0 with fewer than two readings.</summary>
        public double ElapsedMinutes => Native.shimmer_host_core_clock_drift_elapsed_minutes(Handle);

        /// <summary>How many times the device's clock stepped, over the whole measurement.</summary>
        public int DeviceSteps => (int)Native.shimmer_host_core_clock_drift_device_steps(Handle);

        /// <summary>How many times this host's clock was set, over the whole measurement.</summary>
        public int HostSteps => (int)Native.shimmer_host_core_clock_drift_host_steps(Handle);

        /// <summary>The readings of the series under way, oldest first.</summary>
        public unsafe IReadOnlyList<ClockDriftReading> Readings
        {
            get
            {
                var m = Handle;
                var readings = new List<ClockDriftReading>();
                var n = Native.shimmer_host_core_clock_drift_reading_count(m);
                for (uint i = 0; i < n; i++)
                {
                    var v = Utf8.Doubles(Native.shimmer_host_core_clock_drift_reading(m, i, out var count), count);
                    if (v.Length != 5)
                        throw new ShimmerLibraryException($"a clock-drift reading with {v.Length} values from the shimmer-host-core library; 5 expected");
                    readings.Add(new ClockDriftReading(v[0], v[1], v[2], v[3], v[4]));
                }
                return readings;
            }
        }

        /// <summary>
        /// The series under way as the rows of a CSV file, without line endings. The metadata comes
        /// first, a <c># name: value</c> row each in the order given, so that a saved file says what it
        /// came from. Then the names
        /// (<c>host_iso,host_unix_s,device_unix_s,offset_s,rtt_ms,perf_monotonic_s</c>), then a row
        /// per reading.
        /// </summary>
        /// <param name="metadata">
        /// Names and their values, or null for none. A value is turned to text in the invariant
        /// culture, a null one to none; its line breaks become one space. A list of pairs keeps its
        /// order.
        /// </param>
        /// <exception cref="ArgumentException">A name is null.</exception>
        public IReadOnlyList<string> CsvRows(IEnumerable<KeyValuePair<string, object?>>? metadata = null)
        {
            var m = Handle;
            var rows = new List<string>();
            if (metadata != null)
            {
                foreach (var entry in metadata)
                {
                    if (entry.Key == null) throw new ArgumentException("a metadata name is null", nameof(metadata));
                    var row = Utf8.Read(Native.shimmer_host_core_clock_drift_csv_metadata_row(m, Text(entry.Key), Text(entry.Value)));
                    rows.Add(row ?? throw new ShimmerLibraryException("the shimmer-host-core library gave no row for a clock-drift CSV's metadata"));
                }
            }
            for (uint index = 0; ; index++)
            {
                var row = Utf8.Read(Native.shimmer_host_core_clock_drift_csv_row(m, index));
                if (row == null) return rows;
                rows.Add(row);
            }
        }

        public void Dispose() => _m.Dispose();

        private ClockDriftHandle Handle
        {
            get
            {
                if (_m.IsClosed) throw new ObjectDisposedException(nameof(ClockDriftMonitor));
                return _m;
            }
        }

        /// <summary>A name or a value as the library takes it: UTF-8, and no NUL, which would end it early.</summary>
        private static byte[] Text(object? value) =>
            Utf8.Z((Convert.ToString(value, CultureInfo.InvariantCulture) ?? "").Replace('\0', ' '));
    }
}
