// The plot's panels, by the start of the library's channel names (the Java driver's), as
// bindings/CAPTURE.md lists them, and where an event marker goes on them; the samples a plot draws
// from; the device's clock against this host's; and the event log.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.RegularExpressions;
using ShimmerResearch.HostCore.LogAndStream;

namespace ShimmerCapture
{
    public enum PlotPanel
    {
        LowNoiseAccel, WideRangeAccel, Gyro, Mag, Battery, Pressure, Temperature, Adc, Exg, Gsr, Ppg, SoundLevel, Other,
    }

    public static class Plot
    {
        public static string Title(PlotPanel p) => p switch
        {
            PlotPanel.LowNoiseAccel => "Low-noise accel",
            PlotPanel.WideRangeAccel => "Wide-range accel",
            PlotPanel.Adc => "ADC",
            PlotPanel.Exg => "ExG",
            PlotPanel.Gsr => "GSR",
            PlotPanel.Ppg => "PPG",
            PlotPanel.SoundLevel => "Sound level",
            _ => p.ToString(),
        };

        /// <summary>The panel a channel is drawn in; null for the timestamps and the reception figures, which are not signals.</summary>
        public static PlotPanel? PanelFor(string name)
        {
            if (name.Contains("Timestamp") || name.StartsWith("Packet_Reception_Rate", StringComparison.Ordinal)) return null;
            if (name.StartsWith("Accel_LN_", StringComparison.Ordinal)) return PlotPanel.LowNoiseAccel;
            if (name.StartsWith("Accel_WR_", StringComparison.Ordinal)) return PlotPanel.WideRangeAccel;
            if (name.StartsWith("Gyro_", StringComparison.Ordinal)) return PlotPanel.Gyro;
            if (name.StartsWith("Mag_", StringComparison.Ordinal)) return PlotPanel.Mag;
            if (name == "Battery") return PlotPanel.Battery;
            if (name.StartsWith("Pressure_", StringComparison.Ordinal)) return PlotPanel.Pressure;
            if (name.StartsWith("Temperature_", StringComparison.Ordinal) || name == "Skin_Temperature") return PlotPanel.Temperature;
            if (Regex.IsMatch(name, @"^(Int|Ext)_Exp_A\d+$")) return PlotPanel.Adc;
            // The ExG status bytes are register readbacks, not signals: they go to Other.
            if (Regex.IsMatch(name, @"^(ExG[12]_CH|Test_CHIP[12]_CH|ECG_|EMG_)") && !Regex.IsMatch(name, @"_Status\d$")) return PlotPanel.Exg;
            if (name.StartsWith("GSR_", StringComparison.Ordinal)) return PlotPanel.Gsr;
            if (Regex.IsMatch(name, @"^PPG\d?_A\d+$")) return PlotPanel.Ppg;
            // A panel of its own: a few dB of change would be lost on an axis shared with the battery's percentage.
            if (name == "Sound_Level") return PlotPanel.SoundLevel;
            return PlotPanel.Other;
        }

        /// <summary>The event markers the plot keeps: the oldest go first.</summary>
        public const int MarkerLimit = 500;

        /// <summary>How close, in pixels, a marker's label may come to the last one drawn before it is left out.</summary>
        public const double MarkerLabelSpacing = 40;

        /// <summary>Whether a record of this kind is drawn: an edge (1) or a loss of edges (4), not the inputs' state or a heartbeat.</summary>
        public static bool Drawn(int kind) => kind == EventRecord.KindEdge || kind == EventRecord.KindEdgesLost;

        /// <summary>
        /// Where an event record goes on the plot's time axis (bindings/CAPTURE.md): by its distance from
        /// the latest sample, the low 24 bits of its ticks less that sample's raw Timestamp taken as a
        /// signed 24-bit difference, at 32768 ticks a second, added to where that sample is. The records
        /// and the packets' timestamps are the one clock, so this holds on any axis, and for a record that
        /// arrives after packets sampled later than its edge.
        /// </summary>
        public static double MarkerSeconds(long ticks, long latestTimestamp, double latestSeconds)
        {
            var delta = ((ticks & 0xFFFFFF) - (latestTimestamp & 0xFFFFFF)) & 0xFFFFFF;
            if (delta >= 0x800000) delta -= 0x1000000;
            return latestSeconds + delta / (double)EventRecord.TicksPerSecond;
        }

        /// <summary>
        /// Which markers' labels are drawn, at these pixels in time order: each but one that would sit
        /// closer than <see cref="MarkerLabelSpacing"/> to the last label drawn. Every line is drawn.
        /// </summary>
        public static bool[] Labelled(IReadOnlyList<double> pixels)
        {
            var labelled = new bool[pixels.Count];
            var last = double.NegativeInfinity;
            for (var i = 0; i < pixels.Count; i++)
            {
                if (pixels[i] - last < MarkerLabelSpacing) continue;
                labelled[i] = true;
                last = pixels[i];
            }
            return labelled;
        }
    }

    /// <summary>An event record on the plot: where it is on the plot's time axis (the samples' seconds), the library's words for it, and its input (<see cref="EventRecord.ChannelButton"/>, <see cref="EventRecord.ChannelTtl"/> or none).</summary>
    public sealed record PlotMarker(double Time, string Label, int Channel);

    /// <summary>One line of a panel: its channel, units and points (x seconds from the window's start).</summary>
    public sealed record PlotLine(string Name, string Units, IReadOnlyList<(double X, double Y)> Points);

    public sealed record PanelData(PlotPanel Panel, IReadOnlyList<PlotLine> Lines);

    /// <summary>The last samples a device streamed, for the plot: a ring of the arrival time and every value.</summary>
    public sealed class SampleRing
    {
        private readonly double[] _times;
        private readonly double[][] _rows;
        private int _start;

        public SampleRing(int capacity)
        {
            capacity = Math.Max(1, capacity);
            _times = new double[capacity];
            _rows = new double[capacity][];
        }

        public int Count { get; private set; }

        public void Append(double time, IReadOnlyList<double> values)
        {
            var row = values as double[] ?? values.ToArray();
            if (Count < _times.Length)
            {
                _times[Count] = time;
                _rows[Count] = row;
                Count++;
            }
            else
            {
                _times[_start] = time;
                _rows[_start] = row;
                _start = (_start + 1) % _times.Length;
            }
        }

        public void Clear()
        {
            Count = 0;
            _start = 0;
        }

        /// <summary>The samples within <paramref name="seconds"/> of the last, oldest first, at most <paramref name="limit"/> of them evenly spread.</summary>
        public List<(double Time, double[] Values)> Recent(double seconds, int limit)
        {
            var output = new List<(double, double[])>();
            if (Count == 0) return output;
            var cap = _times.Length;
            double At(int i) => _times[(_start + i) % cap];
            var last = At(Count - 1);
            var first = Count;
            while (first > 0 && At(first - 1) >= last - seconds) first--;
            var step = Math.Max(1, (Count - first) / Math.Max(1, limit));
            for (var i = first; i < Count; i += step)
            {
                var k = (_start + i) % cap;
                output.Add((_times[k], _rows[k]));
            }
            return output;
        }
    }

    /// <summary>The device's clock read once, with this host's at the middle of the round trip.</summary>
    public sealed record ClockReading
    {
        public ClockReading(double deviceMs, double sentMs, double backMs)
        {
            DeviceMs = deviceMs;
            HostMs = (sentMs + backMs) / 2;
            RoundTripMs = backMs - sentMs;
        }

        /// <summary>The device's clock, in milliseconds since the Unix epoch (UTC).</summary>
        public double DeviceMs { get; }
        /// <summary>This host's, at the middle of the round trip.</summary>
        public double HostMs { get; }
        public double RoundTripMs { get; }
        /// <summary>The device's clock less this host's.</summary>
        public double OffsetMs => DeviceMs - HostMs;
    }

    /// <summary>
    /// How fast the device's clock runs against this host's: readings over time, and the least-squares
    /// slope of their offsets. A step in this host's own clock (NTP setting it) starts a new fit.
    /// </summary>
    public sealed class ClockDrift
    {
        private readonly List<(ClockReading Reading, int Fit)> _samples = new List<(ClockReading, int)>();
        private double? _base;

        public ClockDrift(DateTimeOffset? startedAt = null) { StartedAt = startedAt ?? DateTimeOffset.Now; }

        public DateTimeOffset StartedAt { get; }
        public IReadOnlyList<(ClockReading Reading, int Fit)> Samples => _samples;
        public int Fit { get; private set; }

        /// <summary>
        /// Adds a reading. <paramref name="wallMinusMonotonicMs"/> is this host's wall clock less its
        /// monotonic clock now: when it moves by more than a second, the wall clock was set, and a new fit
        /// starts. Returns the step, if there was one.
        /// </summary>
        public double? Add(ClockReading reading, double wallMinusMonotonicMs)
        {
            double? step = null;
            if (_base != null && Math.Abs(wallMinusMonotonicMs - _base.Value) > 1000)
            {
                step = wallMinusMonotonicMs - _base.Value;
                Fit++;
            }
            _base = wallMinusMonotonicMs;
            _samples.Add((reading, Fit));
            return step;
        }

        /// <summary>The samples of the fit under way.</summary>
        public IReadOnlyList<ClockReading> Current => _samples.Where(s => s.Fit == Fit).Select(s => s.Reading).ToList();

        /// <summary>The slope of offset against this host's time, a fraction (1e-6 is 1 ppm); NaN under 3 samples.</summary>
        public double Slope
        {
            get
            {
                var points = Current.Select(r => (X: r.HostMs, Y: r.OffsetMs)).ToList();
                if (points.Count < 3) return double.NaN;
                var mx = points.Average(p => p.X);
                var my = points.Average(p => p.Y);
                var sxx = points.Sum(p => (p.X - mx) * (p.X - mx));
                var sxy = points.Sum(p => (p.X - mx) * (p.Y - my));
                return sxx > 0 ? sxy / sxx : double.NaN;
            }
        }

        /// <summary>Over how long the fit under way has measured, in seconds.</summary>
        public double Seconds
        {
            get
            {
                var c = Current;
                return c.Count == 0 ? 0 : (c[c.Count - 1].HostMs - c[0].HostMs) / 1000;
            }
        }

        /// <summary>A row of names, then a row per sample.</summary>
        public string Csv()
        {
            var lines = new List<string> { "host_ms,device_ms,round_trip_ms,offset_ms,fit" };
            foreach (var (r, fit) in _samples)
                lines.Add(string.Join(",", new[] { r.HostMs, r.DeviceMs, r.RoundTripMs, r.OffsetMs }.Select(Files.CsvNumber)) + "," + (fit + 1));
            return string.Join("\n", lines) + "\n";
        }

        public ClockDrift Copy()
        {
            var copy = new ClockDrift(StartedAt) { Fit = Fit, _base = _base };
            copy._samples.AddRange(_samples);
            return copy;
        }

        /// <summary>A clock difference: "+1.234 s", or past a minute "-31 d 14:16:14.931".</summary>
        public static string Difference(double ms)
        {
            var sign = ms >= 0 ? "+" : "-";
            var a = Math.Abs(ms) / 1000;
            if (a < 60) return sign + a.ToString("F3", CultureInfo.InvariantCulture) + " s";
            var d = (int)(a / 86400);
            var h = (int)(a % 86400 / 3600);
            var m = (int)(a % 3600 / 60);
            var s = a % 60;
            return sign + (d > 0 ? $"{d} d " : "") + $"{h}:{m:D2}:" + s.ToString("00.000", CultureInfo.InvariantCulture);
        }
    }

    public enum LogLevel { Info = 0, Warning = 1, Error = 2 }

    /// <summary>One line of the event log: what a device reported or the app did, with the time and the device.</summary>
    public sealed record LogEntry(DateTimeOffset Time, string Device, LogLevel Level, string Message)
    {
        /// <summary><c>hh:mm:ss.mmm  device  text</c>, as saved.</summary>
        public string Line =>
            $"{Time.ToLocalTime().ToString("HH:mm:ss.fff", CultureInfo.InvariantCulture)}  {(Device.Length == 0 ? "-" : Device)}  " +
            (Level == LogLevel.Error ? "ERROR " : Level == LogLevel.Warning ? "WARN  " : "") + Message;
    }
}
