// How well one device's samples are arriving, counted as bindings/CAPTURE.md says (and as the
// Python, Swift and TypeScript apps count them), so that the apps compare; and what a device's row
// and panel show.

using System;
using System.Globalization;
using System.Text.RegularExpressions;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.If820;
using ShimmerResearch.HostCore.LogAndStream;

namespace ShimmerCapture
{
    /// <summary>A device's reception over the window since the last one ended: a point of the Reception chart.</summary>
    public sealed record ReceptionPoint(double At, int Samples, int Missing, double Seconds, double WorstDelayMs)
    {
        public double Rate => Seconds > 0 ? Samples / Seconds : 0;
        public double Reception => Text.Percent(Samples, Missing);
    }

    /// <summary>
    /// Missing: a step of more than one sampling period between consecutive device timestamps counts the
    /// samples that should have filled it. Delay: each sample's arrival minus its device time, less the
    /// least such difference so far; it grows when the link falls behind and data queues up.
    /// </summary>
    public sealed class ReceptionStats
    {
        private readonly double _periodMs;
        private double _lastDeviceMs = double.NaN;
        private double _minOffset = double.NaN;
        private double _lastOffset = double.NaN;
        private int _windowSamples;
        private int _windowMissing;
        private double _windowWorst = double.NaN;
        private double _windowStart;

        public ReceptionStats(double samplingRateHz = double.NaN, double now = 0)
        {
            _periodMs = samplingRateHz > 0 ? 1000 / samplingRateHz : double.NaN;
            _windowStart = now;
        }

        public int Samples { get; private set; }
        public int Missing { get; private set; }
        public double WorstDelayMs { get; private set; } = double.NaN;
        /// <summary>When the last sample arrived, in the app's seconds; null before any.</summary>
        public double? LastReceived { get; private set; }
        public double DelayMs => _lastOffset - _minOffset;
        public double Reception => Text.Percent(Samples, Missing);

        public void Sample(double deviceMs, double arrivalMs, double now)
        {
            Samples++;
            _windowSamples++;
            LastReceived = now;
            if (double.IsNaN(deviceMs)) return;
            if (!double.IsNaN(_lastDeviceMs) && !double.IsNaN(_periodMs))
            {
                var gap = (int)Math.Round((deviceMs - _lastDeviceMs) / _periodMs, MidpointRounding.AwayFromZero) - 1;
                if (gap > 0)
                {
                    Missing += gap;
                    _windowMissing += gap;
                }
            }
            _lastDeviceMs = deviceMs;
            if (double.IsNaN(arrivalMs)) return;
            var offset = arrivalMs - deviceMs;
            if (double.IsNaN(_minOffset) || offset < _minOffset) _minOffset = offset;
            _lastOffset = offset;
            var delay = offset - _minOffset;
            WorstDelayMs = double.IsNaN(WorstDelayMs) ? delay : Math.Max(WorstDelayMs, delay);
            _windowWorst = double.IsNaN(_windowWorst) ? delay : Math.Max(_windowWorst, delay);
        }

        /// <summary>Ends the window: its figures, and a new one from <paramref name="now"/>.</summary>
        public ReceptionPoint EndWindow(double now, double at)
        {
            var point = new ReceptionPoint(at, _windowSamples, _windowMissing, now - _windowStart, _windowWorst);
            _windowSamples = 0;
            _windowMissing = 0;
            _windowWorst = double.NaN;
            _windowStart = now;
            return point;
        }
    }

    /// <summary>One row of the device table, and what the chosen device shows besides. A copy: the device's own is behind its lock.</summary>
    public sealed class DeviceFigures
    {
        public string Name { get; set; } = "";
        public string Link { get; set; } = "";
        public State? State { get; set; }
        public double RateHz { get; set; } = double.NaN;
        public double RxPerSecond { get; set; }
        public int Samples { get; set; }
        public int Missing { get; set; }
        public double Reception { get; set; } = double.NaN;
        public double Prr { get; set; } = double.NaN;
        public double DelayMs { get; set; } = double.NaN;
        public double WorstDelayMs { get; set; } = double.NaN;
        /// <summary>Since the last sample; null before any.</summary>
        public double? SinceLastMs { get; set; }
        public bool Stalled { get; set; }
        public double Battery { get; set; } = double.NaN;
        public int LinkLost { get; set; }
        public int Errors { get; set; }
        public string? LastError { get; set; }
        /// <summary>The last data-rate test: figures, then the result's message.</summary>
        public string? DataRate { get; set; }
        public string? DataRateMessage { get; set; }
        public double? DataRateSteadyKiBs { get; set; }
        public FactoryTestResult? FactoryTest { get; set; }
        public DateTimeOffset? FactoryTestAt { get; set; }
        public string? MacAddress { get; set; }
        /// <summary>The Bluetooth module's own version text, once read.</summary>
        public string? BluetoothModule { get; set; }
        /// <summary>The module as the app shows it, once read: the library's label for that text, or not reported (<see cref="Text.BluetoothModuleShown"/>).</summary>
        public string? BluetoothModuleLabel { get; set; }
        public ClockReading? Clock { get; set; }
        public ClockDrift? Drift { get; set; }
        public bool MeasuringDrift { get; set; }
        /// <summary>The INITIALISED summary.</summary>
        public string? Hardware { get; set; }
        public Battery? BatteryDetail { get; set; }
        public DeviceStatus? Status { get; set; }
        public string? StatusText { get; set; }
        public string? ConfigurationResult { get; set; }
        /// <summary>Configuration writes ended, for a window to take the configuration afresh after each.</summary>
        public int ConfigurationWrites { get; set; }
        public bool? ConfigurationComplete { get; set; }
        /// <summary>What the last configuration write's read-back said, against what was written; null before one, and after one that did not finish.</summary>
        public Verdict? ReadBack { get; set; }
        /// <summary>What the last Read from device found, against the copy the app held; null before one.</summary>
        public Verdict? ConfigurationRead { get; set; }
        /// <summary>How many bytes the firmware's own checks changed of the last edit written; null before one.</summary>
        public int? FirmwareChecksChanged { get; set; }
        /// <summary>Whether the firmware has the event markers, as its probe at READY found; null until asked.</summary>
        public bool? EventChannel { get; set; }
        /// <summary>Whether the firmware records audio, as its probe at READY found; null until asked.</summary>
        public bool? Audio { get; set; }
        /// <summary>The probes' answers so far, for a window to take the configuration afresh after each: they decide its settings.</summary>
        public int Probes { get; set; }
        /// <summary>Whether the event markers are on, on this connection; null before they were turned on or off.</summary>
        public bool? EventStream { get; set; }
        /// <summary>How the last event markers on or off (or the probe) ended, in the library's words.</summary>
        public string? EventStreamResult { get; set; }
        /// <summary>The event markers listed now.</summary>
        public int Markers { get; set; }
        /// <summary>The records the link lost: the gaps in the markers' sequence numbers.</summary>
        public int MarkersLost { get; set; }
        /// <summary>The event channel's status as last read, in the library's words.</summary>
        public string? EventStatus { get; set; }
        /// <summary>The audio recorder's status as last read, in the library's words.</summary>
        public string? AudioStatus { get; set; }
        /// <summary>The last recording's file.</summary>
        public string? Recording { get; set; }
        /// <summary>Whether a recording is being written now.</summary>
        public bool RecordingNow { get; set; }
        public int RecordedRows { get; set; }
        public bool Connecting { get; set; }
        public bool Ended { get; set; }
        /// <summary>A command under way, which the clock drift waits for.</summary>
        public bool Busy { get; set; }
        public bool UpdatingModule { get; set; }
        public long ModuleSent { get; set; }
        public long ModuleTotal { get; set; }
        public string? ModuleStatus { get; set; }
        public ModuleUpdateResult? ModuleResult { get; set; }

        public bool Connected => State != null && State != ShimmerResearch.HostCore.State.Disconnected
            && State != ShimmerResearch.HostCore.State.Failed && !Ended;
        public bool Streaming => State == ShimmerResearch.HostCore.State.Streaming && !Ended;
        public bool Ready => State == ShimmerResearch.HostCore.State.Ready && !Ended;

        public DeviceFigures Copy() => (DeviceFigures)MemberwiseClone();
    }

    /// <summary>Words and numbers as every Capture app shows them.</summary>
    public static class Text
    {
        /// <summary>The factory test's suites, as the firmware numbers them.</summary>
        public static readonly string[] FactoryTestSuites = { "Everything", "LEDs only", "Chips only", "LED operating states" };

        public static double Percent(int received, int missing) =>
            received + missing > 0 ? 100.0 * received / (received + missing) : double.NaN;

        /// <summary>A factory test's result in a few words: the suite, then PASS, FAIL and its mask, or how it ended.</summary>
        public static string FactoryTestSummary(FactoryTestResult r)
        {
            var suite = r.Suite >= 0 && r.Suite < FactoryTestSuites.Length ? FactoryTestSuites[r.Suite] : $"Suite {r.Suite}";
            return r.Outcome switch
            {
                FactoryTestOutcome.Complete => r.Verdict switch
                {
                    FactoryTestVerdict.Pass => $"{suite}: PASS",
                    FactoryTestVerdict.Fail => $"{suite}: FAIL (0x{r.FailureMask:X})",
                    _ => $"{suite}: done, no verdict: the LEDs are checked by eye",
                },
                FactoryTestOutcome.Refused => $"{suite}: refused, the sensor is streaming or logging",
                FactoryTestOutcome.Unanswered => $"{suite}: not answered",
                FactoryTestOutcome.Incomplete => $"{suite}: the report did not finish",
                _ => $"{suite}: the link was lost",
            };
        }

        /// <summary>What a probe found: yes, no, or not asked yet.</summary>
        public static string Asked(bool? answer) => answer == null ? "not asked yet" : answer.Value ? "yes" : "no";

        /// <summary>A flag the firmware may not send: yes, no, or - where it does not.</summary>
        public static string Flag(bool? flag) => flag == null ? "-" : flag.Value ? "yes" : "no";

        /// <summary>A state as the library names it: FactoryTesting is FACTORY_TESTING.</summary>
        public static string StateName(State state) =>
            Regex.Replace(state.ToString(), "([a-z])([A-Z])", "$1_$2").ToUpperInvariant();

        public static string Number(double value, int decimals) =>
            double.IsNaN(value) ? "-" : value.ToString("F" + decimals, CultureInfo.InvariantCulture);

        /// <summary>Bytes as the app shows them: 512 B, 2.9 KB, 1.4 MB, 14.84 GB.</summary>
        public static string Bytes(long n)
        {
            double d = n;
            if (n < 1024) return $"{n} B";
            if (d < 1024 * 1024) return (d / 1024).ToString("F1", CultureInfo.InvariantCulture) + " KB";
            if (d < 1024.0 * 1024 * 1024) return (d / 1024 / 1024).ToString("F1", CultureInfo.InvariantCulture) + " MB";
            return (d / 1024 / 1024 / 1024).ToString("F2", CultureInfo.InvariantCulture) + " GB";
        }

        // --- The Bluetooth module's label, the name record's platform, a module image and its refusal ---

        /// <summary>
        /// The Bluetooth module as the app shows it (bindings/CAPTURE.md, "What each device shows"): the
        /// library's label for the text read, or "not reported" for a module that gave none.
        /// </summary>
        public static string BluetoothModuleShown(string? label) => label ?? "not reported";

        /// <summary>
        /// What the event log says of the module once read: its label, then the module's own text in
        /// brackets, left out where the module gave none or the label is that text.
        /// </summary>
        public static string BluetoothModuleLogLine(string? label, string text)
        {
            var own = text.Trim();
            return label == null || own.Length == 0 || own == label
                ? $"Bluetooth module: {BluetoothModuleShown(label)}"
                : $"Bluetooth module: {label} ({own})";
        }

        /// <summary>
        /// The platform that wrote a name record, as the names view shows it (<c>NamesPlatform</c>, C ABI
        /// 47): "Shimmer3", "Shimmer3R", "Shimmer4 SDK" or "unknown"; null before a record is read.
        /// </summary>
        public static string? NamePlatformName(NamePlatform? platform) => platform switch
        {
            null => null,
            NamePlatform.Shimmer3 => "Shimmer3",
            NamePlatform.Shimmer3R => "Shimmer3R",
            NamePlatform.Shimmer4Sdk => "Shimmer4 SDK",
            _ => "unknown",
        };

        /// <summary>
        /// A module image once chosen: its name, its size and its CRC-32 in eight hex digits
        /// (<see cref="If820Update.Crc32"/>, C ABI 47), to check against the CRC the image's source gives.
        /// </summary>
        public static string ModuleImageLine(string name, long size, uint crc32) =>
            $"{name}, {Bytes(size)}, CRC-32 {crc32.ToString("x8", CultureInfo.InvariantCulture)}";

        /// <summary>
        /// Why a module may not be updated, as the app shows it: the library's words
        /// (<c>If820Unsupported</c>), ending ": update the firmware first" where a firmware update would
        /// allow it (<c>If820UnsupportedReason</c>, C ABI 47: not LogAndStream, or too old).
        /// </summary>
        public static string ModuleRefusalLine(string why, Unsupported reason) =>
            reason == Unsupported.NotLogAndStream || reason == Unsupported.FirmwareTooOld ? $"{why}: update the firmware first" : why;
    }
}
