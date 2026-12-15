// A recording, as shimmer-capture-web writes it (bindings/CAPTURE.md), the same in every app: a CSV
// file per device and recording, named for the platform, the MAC and the local time; a row of names
// (HostTime_ms, TIMESTAMP, then every channel the library decodes, each _CAL or _RAW, in its order),
// a row of units, then a row per sample; RFC 4180 cells, CRLF. The event markers' list as CSV, as
// shimmer-capture-web writes it too. And the app's other files' names.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.LogAndStream;

namespace ShimmerCapture
{
    public static class Files
    {
        /// <summary>
        /// A value as the CSV writes it, as JavaScript writes a number: the shortest digits that read back
        /// to the same double, plainly from 1e-7 up to 1e21 and with an exponent outside (<c>1e-7</c>,
        /// <c>1.5e+21</c>), a whole number with no decimal point; NaN as <c>NaN</c>, infinities as
        /// <c>Infinity</c> and <c>-Infinity</c>.
        /// </summary>
        public static string CsvNumber(double value)
        {
            if (double.IsNaN(value)) return "NaN";
            if (double.IsInfinity(value)) return value < 0 ? "-Infinity" : "Infinity";
            if (value == Math.Round(value) && Math.Abs(value) < 1e15) return ((long)value).ToString(CultureInfo.InvariantCulture);
            // .NET's "R" has the same shortest digits; only where the point goes and when an exponent is
            // written differ ("1.5E-07"). n: where the point goes, counted from the first digit.
            var text = Math.Abs(value).ToString("R", CultureInfo.InvariantCulture);
            var parts = text.Split('E');
            var mantissa = parts[0].Split('.');
            var whole = mantissa[0];
            var all = whole + (mantissa.Length > 1 ? mantissa[1] : "");
            var digits = all.TrimStart('0');
            var n = whole.Length + (parts.Length > 1 ? int.Parse(parts[1], CultureInfo.InvariantCulture) : 0) - (all.Length - digits.Length);
            digits = digits.TrimEnd('0');
            var k = digits.Length;
            var sign = value < 0 ? "-" : "";
            if (k <= n && n <= 21) return sign + digits + new string('0', n - k);
            if (0 < n && n <= 21) return sign + digits.Substring(0, n) + "." + digits.Substring(n);
            if (-6 < n && n <= 0) return sign + "0." + new string('0', -n) + digits;
            var point = k > 1 ? "." + digits.Substring(1) : "";
            var exponent = (n > 0 ? "e+" : "e-") + Math.Abs(n - 1).ToString(CultureInfo.InvariantCulture);
            return sign + digits.Substring(0, 1) + point + exponent;
        }

        /// <summary>A cell as RFC 4180 has it: runs of white space made one space, then quoted, its quotes doubled, if it holds a comma or a quote.</summary>
        public static string CsvCell(string text)
        {
            var one = string.Join(" ", text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries));
            return one.Contains(',') || one.Contains('"') ? "\"" + one.Replace("\"", "\"\"") + "\"" : one;
        }

        /// <summary>
        /// <c>Shimmer3R_2F31_20261103_142501.csv</c>: the platform, the MAC's last four hex digits in upper
        /// case (<c>0000</c> for none), and when the recording started, in local time.
        /// </summary>
        public static string RecordingFileName(string platform, string? macAddress, DateTimeOffset started, TimeZoneInfo? timeZone = null)
        {
            var hex = new string((macAddress ?? "").Where(Uri.IsHexDigit).ToArray()).ToUpperInvariant();
            var local = TimeZoneInfo.ConvertTime(started, timeZone ?? TimeZoneInfo.Local);
            return $"{platform}_{(hex.Length == 0 ? "0000" : hex.Substring(Math.Max(0, hex.Length - 4)))}_{local.ToString("yyyyMMdd_HHmmss", CultureInfo.InvariantCulture)}.csv";
        }

        /// <summary>
        /// <c>Shimmer3R_2F31_config_20261103_142501.bin</c>: a configuration image, named as a recording
        /// is (<see cref="RecordingFileName"/>).
        /// </summary>
        public static string ConfigurationImageName(string platform, string? macAddress, DateTimeOffset saved, TimeZoneInfo? timeZone = null)
        {
            var csv = RecordingFileName(platform, macAddress, saved, timeZone);
            var stamp = csv.Length - "yyyyMMdd_HHmmss.csv".Length;
            return csv.Substring(0, stamp) + "config_" + csv.Substring(stamp, "yyyyMMdd_HHmmss".Length) + ".bin";
        }

        /// <summary>
        /// <c>&lt;prefix&gt;-&lt;device&gt;-&lt;yyyy-mm-ddThh-mm-ss&gt;.&lt;extension&gt;</c>, for a factory test's report or a
        /// clock drift: anything in the name but letters, digits, <c>-</c> and <c>_</c> made <c>_</c>; in UTC.
        /// </summary>
        public static string DeviceFileName(string prefix, string device, DateTimeOffset started, string extension)
        {
            var safe = new string(device.Select(c => c < 128 && (char.IsLetterOrDigit(c) || c == '-' || c == '_') ? c : '_').ToArray());
            return $"{prefix}-{safe}-{started.UtcDateTime.ToString("yyyy-MM-dd'T'HH-mm-ss", CultureInfo.InvariantCulture)}.{extension}";
        }

        /// <summary>The event markers' CSV: its row of names.</summary>
        public const string EventsCsvHeader = "source,seq,type,event,channel,button,ttl,flags,ticks,unix_ms,time_utc,dropped";

        /// <summary>
        /// <c>events_live_2026-11-16T09-30-00-125Z.csv</c>: the source (<c>live</c> or <c>file</c>) and
        /// when it was saved, in UTC, as ISO 8601 with <c>:</c> and <c>.</c> made <c>-</c>.
        /// </summary>
        public static string EventsCsvName(string source, DateTimeOffset saved) =>
            $"events_{source}_{saved.UtcDateTime.ToString("yyyy-MM-dd'T'HH-mm-ss-fff", CultureInfo.InvariantCulture)}Z.csv";

        /// <summary>An event record's time in milliseconds since the Unix epoch: its ticks and an event file's rtc_offset_ticks (0 live), at 32768 a second.</summary>
        public static double EventUnixMs(long ticks, long offsetTicks) => (ticks + offsetTicks) / 32.768;

        /// <summary>A time in milliseconds since the Unix epoch in UTC, as ISO 8601 with whole milliseconds (<c>2026-11-16T09:30:00.125Z</c>), as JavaScript writes a date.</summary>
        public static string EventTimeUtc(double unixMs) =>
            DateTimeOffset.FromUnixTimeMilliseconds((long)Math.Truncate(unixMs)).UtcDateTime.ToString("yyyy-MM-dd'T'HH:mm:ss.fff'Z'", CultureInfo.InvariantCulture);

        /// <summary>
        /// An event record's row of the event markers' CSV: the source, sequence number, type, the
        /// library's words, the channel (empty for none), the button held and the TTL input high (1 or
        /// 0), the flags in hex, the ticks, the time since the Unix epoch in milliseconds to three
        /// decimals and in UTC, and the edges dropped.
        /// </summary>
        public static string EventsCsvRow(string source, EventRecord r, long offsetTicks)
        {
            var unixMs = EventUnixMs(r.Ticks, offsetTicks);
            return string.Join(",", new[]
            {
                source,
                r.Sequence.ToString(CultureInfo.InvariantCulture),
                r.Kind.ToString(CultureInfo.InvariantCulture),
                r.Description,
                r.Channel == EventRecord.ChannelNone ? "" : r.Channel.ToString(CultureInfo.InvariantCulture),
                r.ButtonHeld ? "1" : "0",
                r.TtlHigh ? "1" : "0",
                "0x" + r.Flags.ToString("x2", CultureInfo.InvariantCulture),
                r.Ticks.ToString(CultureInfo.InvariantCulture),
                unixMs.ToString("F3", CultureInfo.InvariantCulture),
                EventTimeUtc(unixMs),
                r.Dropped.ToString(CultureInfo.InvariantCulture),
            }.Select(CsvCell));
        }

        /// <summary>The columns: the raw device timestamp leads as TIMESTAMP, then every other channel once per format.</summary>
        public static (int? Ticks, List<(int Index, string Header, string Units)> Columns) RecordingColumns(IReadOnlyList<Channel> channels)
        {
            int? ticks = null;
            for (var i = 0; i < channels.Count; i++)
                if (channels[i].Name == "Timestamp" && channels[i].Format == Format.Raw) { ticks = i; break; }
            var seen = new HashSet<string>();
            var columns = new List<(int, string, string)>();
            for (var i = 0; i < channels.Count; i++)
            {
                if (i == ticks) continue;
                var c = channels[i];
                var header = c.Name + (c.Format == Format.Calibrated ? "_CAL" : "_RAW");
                if (seen.Add(header)) columns.Add((i, header, c.Units));
            }
            return (ticks, columns);
        }

        /// <summary>shimmer-capture-web's file: names led by HostTime_ms and TIMESTAMP, units led by ms and ticks, then <paramref name="rows"/> rows of as many values; CRLF.</summary>
        public static bool CsvIsWhole(string path, int rows)
        {
            string text;
            try { text = File.ReadAllText(path, Encoding.UTF8); } catch { return false; }
            if (!text.EndsWith("\r\n", StringComparison.Ordinal)) return false;
            var lines = text.Split(new[] { "\r\n" }, StringSplitOptions.None);
            if (lines.Length != 2 + rows + 1 || rows <= 0) return false;
            var names = lines[0].Split(',');
            var units = lines[1].Split(',');
            return names.Take(2).SequenceEqual(new[] { "HostTime_ms", "TIMESTAMP" }) && units.Take(2).SequenceEqual(new[] { "ms", "ticks" })
                && units.Length == names.Length && names.Skip(2).All(n => n.EndsWith("_CAL", StringComparison.Ordinal) || n.EndsWith("_RAW", StringComparison.Ordinal))
                && lines.Skip(2).Take(rows).All(l => l.Split(',').Length == names.Length);
        }
    }

    /// <summary>One recording of one device's stream, written as it records.</summary>
    public sealed class Recording : IDisposable
    {
        private readonly StreamWriter _writer;
        private readonly int? _ticks;
        private readonly int[] _columns;

        public Recording(string folder, string platform, string? macAddress, IReadOnlyList<Channel> channels, DateTimeOffset? started = null)
        {
            Directory.CreateDirectory(folder);
            Path = System.IO.Path.Combine(folder, Files.RecordingFileName(platform, macAddress, started ?? DateTimeOffset.Now));
            _writer = new StreamWriter(Path, false, new UTF8Encoding(false), 64 * 1024) { NewLine = "\r\n" };
            var (ticks, columns) = Files.RecordingColumns(channels);
            _ticks = ticks;
            _columns = columns.Select(c => c.Index).ToArray();
            _writer.WriteLine(string.Join(",", new[] { "HostTime_ms", "TIMESTAMP" }.Concat(columns.Select(c => c.Header)).Select(Files.CsvCell)));
            _writer.WriteLine(string.Join(",", new[] { "ms", "ticks" }.Concat(columns.Select(c => c.Units)).Select(Files.CsvCell)));
        }

        public string Path { get; }
        public int Rows { get; private set; }

        /// <summary>One sample: when this host received it (ms since the Unix epoch, written whole), the device's ticks, the values.</summary>
        public void Append(IReadOnlyList<double> values, double hostMs)
        {
            _writer.Write(Files.CsvNumber(Math.Round(hostMs)));
            _writer.Write(',');
            if (_ticks != null) _writer.Write(Files.CsvNumber(values[_ticks.Value]));
            foreach (var i in _columns)
            {
                _writer.Write(',');
                _writer.Write(Files.CsvNumber(values[i]));
            }
            _writer.WriteLine();
            Rows++;
        }

        public void Dispose() => _writer.Dispose();
    }

    /// <summary>How a verdict reads: all well, worth a look, or a failure.</summary>
    public enum Tone { Ok, Warning, Error }

    /// <summary>What a comparison of two configurations found: its tone, the offsets of the bytes that differ, and the words.</summary>
    public sealed record Verdict(Tone Tone, IReadOnlyList<int> Differ, string Text);

    /// <summary>The configuration editor's words beside the library's own settings, the same in every app.</summary>
    public static class Configure
    {
        /// <summary>The sensors' names, as bindings/CAPTURE.md gives them.</summary>
        public static readonly IReadOnlyDictionary<string, string> SensorNames = new Dictionary<string, string>
        {
            ["accel_ln"] = "Low-noise accelerometer", ["gyro"] = "Gyroscope", ["mag"] = "Magnetometer",
            ["accel_wr"] = "Wide-range accelerometer", ["alt_accel"] = "High-g accelerometer", ["alt_mag"] = "Second magnetometer",
            ["pressure"] = "Pressure and temperature", ["battery"] = "Battery voltage",
            ["ext_exp_adc_a7"] = "External ADC A7", ["ext_exp_adc_a6"] = "External ADC A6", ["ext_exp_adc_a15"] = "External ADC A15",
            ["int_exp_adc_a1"] = "Internal ADC A1", ["int_exp_adc_a12"] = "Internal ADC A12", ["int_exp_adc_a13"] = "Internal ADC A13",
            ["int_exp_adc_a14"] = "Internal ADC A14", ["gsr"] = "GSR", ["ppg"] = "PPG", ["ecg"] = "ECG", ["emg"] = "EMG",
            ["exg_test"] = "ExG test signal", ["exg_respiration"] = "Respiration", ["exg_three_unipolar"] = "ExG three unipolar inputs",
            ["exg_custom"] = "ExG custom", ["bridge_amp"] = "Bridge amplifier", ["resistance_amp"] = "Resistance amplifier",
            ["skin_temperature_probe"] = "Skin temperature probe",
        };

        /// <summary>A sensor's name; its key where the spec gives none.</summary>
        public static string SensorName(string key) => SensorNames.TryGetValue(key, out var name) ? name : key;

        /// <summary>A label of the Java driver's, some of which are HTML ("&lt;html&gt;SD Log Recording&lt;br&gt;Only&lt;/html&gt;").</summary>
        public static string PlainLabel(string label) =>
            Regex.Replace(Regex.Replace(label, @"<br\s*/?>", " ", RegexOptions.IgnoreCase), "<[^>]+>", "").Trim();

        /// <summary>The configuration's range setting for each calibrated sensor, to mark the range in use.</summary>
        public static readonly IReadOnlyDictionary<string, string> RangeSettings = new Dictionary<string, string>
        {
            ["accel_ln"] = "accel_ln_range", ["gyro"] = "gyro_range", ["accel_wr"] = "wr_accel_range", ["mag"] = "mag_range",
            ["alt_accel"] = "alt_accel_range", ["alt_mag"] = "alt_mag_range",
        };

        /// <summary>Where a calibration was read, in words.</summary>
        public static string CalibrationSourceText(CalibrationSource source) => source switch
        {
            CalibrationSource.SdHeader => "an SD file's header",
            CalibrationSource.Configuration => "the configuration",
            CalibrationSource.Dump => "the calibration dump",
            _ => "nowhere",
        };

        /// <summary>
        /// Whether a configuration's Audio Recording keeps raw audio, which records speech: the library
        /// says, of the setting as it reads it (a byte the firmware does not take reads as off). False
        /// where the device has no such setting.
        /// </summary>
        public static bool KeepsRawAudio(Configuration configuration)
        {
            try { return Configuration.AudioModeRecordsSpeech(configuration.Get("audio_mode")); }
            catch (ShimmerRefusedException) { return false; }
        }

        /// <summary>What Write asks before it writes an Audio Recording that keeps raw audio to a device whose own does not.</summary>
        public const string SpeechQuestion =
            "This configuration's Audio Recording keeps raw audio, which records speech. Everyone near the device needs to know. Write it?";

        /// <summary>The settings the editor shows held when the library says why (<see cref="Configuration.SettingGate"/>), with the names they would have.</summary>
        public static readonly IReadOnlyList<(string Key, string Name)> GatedSettings = new[]
        {
            ("button_mode", "Button mode"), ("log_triggers", "What else starts logging"), ("ttl_input", "Record TTL input"),
            ("audio_mode", "Audio recording"), ("sound_level", "Sound level"), ("tcxo", "TCXO"),
        };

        /// <summary>
        /// The sensors with a name here that the configuration does not offer, each with the library's
        /// reason (<see cref="Configuration.SensorUnavailable"/>): held, greyed. Where the ExG card is
        /// shown, it names the ExG modes the library holds itself.
        /// </summary>
        public static IReadOnlyList<HeldItem> HeldSensors(Configuration c)
        {
            var have = new HashSet<string>(c.Sensors);
            var card = ExgCard.Shown(c);
            var held = new List<HeldItem>();
            foreach (var key in SensorNames.Keys)
            {
                if (have.Contains(key) || (card && ExgCard.IsExgSensor(key))) continue;
                var why = c.SensorUnavailable(key);
                if (why != null) held.Add(new HeldItem(key, SensorName(key), why));
            }
            return held;
        }

        /// <summary>The settings the library holds back on this configuration, and why: the event channel's, audio's and the TCXO.</summary>
        public static IReadOnlyList<HeldItem> HeldSettings(Configuration c)
        {
            var offered = new HashSet<string>(c.Settings.Select(s => s.Key));
            var held = new List<HeldItem>();
            foreach (var (key, name) in GatedSettings)
            {
                if (offered.Contains(key)) continue;
                var why = c.SettingGate(key);
                if (why != null) held.Add(new HeldItem(key, name, why));
            }
            return held;
        }

        /// <summary>A rate row in words: the sensor's own rate against the stream's.</summary>
        public static string RateText(RateRow row, double samplingRateHz) =>
            $"{SensorName(row.Sensor)}: {Hz(row.Hz)} Hz, {(row.Covers ? "keeps up with" : "slower than")} the {Hz(samplingRateHz)} Hz stream";

        private static string Hz(double hz) => hz.ToString("0.##", CultureInfo.InvariantCulture);

        /// <summary>The library's warning that a Shimmer3's low-noise accelerometer still has the pre-2025 default calibration; null for none.</summary>
        public static CalibrationWarning? StaleWarning(IReadOnlyList<CalibrationWarning> warnings) =>
            warnings.FirstOrDefault(w => w.Key == CalibrationWarning.StaleLowNoiseAccelDefault);

        /// <summary>How many bytes <paramref name="edited"/> changes of <paramref name="device"/>'s.</summary>
        public static int ChangedBytes(byte[] edited, byte[] device) =>
            edited.Zip(device, (a, b) => a != b).Count(d => d) + Math.Abs(edited.Length - device.Length);

        // --- Read from device, and the configuration image (bindings/CAPTURE.md, the configuration) ---

        /// <summary>
        /// What Read from device asks before it reads, where the edit has changes not written; null
        /// where it has none, and nothing is asked.
        /// </summary>
        public static string? UnsavedQuestion(int changedBytes) => changedBytes <= 0 ? null :
            $"This edit changes {changedBytes} byte(s) of the device's configuration that are not written. " +
            "Reading from the device discards them. Read?";

        /// <summary>
        /// What a read of the configuration from the device found: <paramref name="read"/>, read now,
        /// against <paramref name="held"/>, the copy the app held before the read (the library has
        /// replaced it, and the edit is taken from the new one), and which bytes differ.
        /// </summary>
        public static Verdict ReadVerdict(byte[] held, byte[] read)
        {
            const string head = "Read from the device:";
            if (read.Length != held.Length)
                return new Verdict(Tone.Error, Array.Empty<int>(), $"{head} read {read.Length} bytes, the app held {held.Length}; not compared.");
            var differ = Enumerable.Range(0, held.Length).Where(i => held[i] != read[i]).ToList();
            if (differ.Count == 0) return new Verdict(Tone.Ok, differ, $"{head} all {held.Length} bytes are what the app held.");
            var shown = string.Join(", ", differ.Take(8));
            var more = differ.Count > 8 ? $" and {differ.Count - 8} more" : "";
            var n = differ.Count == 1 ? "1 byte differs" : $"{differ.Count} bytes differ";
            return new Verdict(Tone.Warning, differ, $"{head} {n} from what the app held (at {shown}{more}); the app now holds the device's.");
        }

        /// <summary>
        /// Why a file cannot be the configuration image to edit, or null if it can: a configuration is
        /// the device's own length, and a file of another length is not one for this sensor.
        /// </summary>
        public static string? ImageProblem(long fileBytes, int deviceBytes) => fileBytes == deviceBytes ? null :
            $"this file holds {fileBytes} byte(s), and this sensor's configuration is {deviceBytes}: it is not a configuration image for this sensor";

        /// <summary>
        /// What a configuration write's read-back says: the bytes read back against the bytes written,
        /// apart from those the firmware rewrites on purpose, which the library lists
        /// (<see cref="ShimmerSession.ConfigRewrittenRanges"/>: the Bluetooth MAC and the SD
        /// configuration-file flag's bit, C ABI 34). A different length is a failure. Given no ranges,
        /// every byte must match.
        /// </summary>
        public static Verdict ReadBackVerdict(byte[] written, byte[] readBack, IReadOnlyList<RewrittenRange> rewritten)
        {
            if (written.Length != readBack.Length)
                return new Verdict(Tone.Error, Array.Empty<int>(),
                    $"Not verified: the configuration read back is {readBack.Length} byte(s) and what was written is {written.Length}.");
            // The bits of a byte that must match: all, but the firmware's own.
            int Compared(int at)
            {
                var run = rewritten.FirstOrDefault(r => at >= r.Start && at < r.Start + r.Length);
                return run == null ? 0xFF : ~run.Mask & 0xFF;
            }
            var differing = Enumerable.Range(0, written.Length).Where(i => ((written[i] ^ readBack[i]) & Compared(i)) != 0).ToList();
            if (differing.Count == 0)
                return new Verdict(Tone.Ok, differing,
                    "Verified: the configuration read back matches what was written, apart from the bytes the firmware rewrites (the MAC address and the configuration-file flag).");
            var first = differing[0];
            return new Verdict(Tone.Error, differing,
                $"{differing.Count} byte{(differing.Count == 1 ? "" : "s")} read back differently from what was written " +
                $"(first at offset {first}, 0x{first:X}). The sensor may have corrected them, or the write may not have taken; read the configuration again to see its own.");
        }
    }
}
