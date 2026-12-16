// The configuration editor's ExG card (bindings/CAPTURE.md, "The ExG card"), and what the editor
// shows held: the sensors the board lacks, the settings the library holds back, the rate rows and the
// calibration warning. Every value is the library's; this is only which of them go where, and in
// what words.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.RegularExpressions;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.LogAndStream;

namespace ShimmerCapture
{
    /// <summary>One choice the ExG card offers: Off (<see cref="At"/> -1, no sensor) or one of the board's modes.</summary>
    public sealed record ExgChoice(int At, string Sensor, string Label);

    /// <summary>A sensor or setting the editor shows held, with the library's reason.</summary>
    public sealed record HeldItem(string Key, string Name, string Why);

    /// <summary>The ExG card's logic: the modes it offers, what the chips hold, its settings and the register banks.</summary>
    public static class ExgCard
    {
        /// <summary>
        /// The ExG modes a unit can hold but the card does not offer to pick: they show only while held. Custom alone: three
        /// unipolar inputs are offered, as Consensys's ECG/EMG tile offers them.
        /// </summary>
        public static readonly IReadOnlyCollection<string> HeldOnly = new HashSet<string> { "exg_custom" };

        /// <summary>The ExG settings the card shows up front; the rest are folded under Advanced.</summary>
        public static readonly IReadOnlyList<string> Front = new[] { "exg_gain", "exg_resolution" };

        /// <summary>What a register bank takes, said when one is refused.</summary>
        public const string BankFormat = "10 bytes of hex, such as 02 a0 10 40 40 2d 00 00 02 03";

        /// <summary>Whether the configuration shows the card: its board has ExG.</summary>
        public static bool Shown(Configuration c) => c.ExgModes.Count > 0;

        /// <summary>Whether a setting is the card's to show, and so left out of the settings list.</summary>
        public static bool OnCard(Configuration c, string key) => key.StartsWith("exg_", StringComparison.Ordinal) && Shown(c);

        /// <summary>Whether a sensor is one of the ExG chips' modes.</summary>
        public static bool IsExgSensor(string key) => key == "ecg" || key == "emg" || key.StartsWith("exg_", StringComparison.Ordinal);

        /// <summary>Off and the board's modes, in the library's order; custom only while the chips hold it.</summary>
        public static IReadOnlyList<ExgChoice> Choices(Configuration c)
        {
            var current = c.ExgMode;
            var choices = new List<ExgChoice> { new ExgChoice(-1, "", "Off") };
            var modes = c.ExgModes;
            for (var i = 0; i < modes.Count; i++)
                if (!HeldOnly.Contains(modes[i].Sensor) || i == current) choices.Add(new ExgChoice(i, modes[i].Sensor, modes[i].Label));
            return choices;
        }

        /// <summary>The sensor of the mode the chips hold; "" for none.</summary>
        public static string HoldsSensor(Configuration c)
        {
            var current = c.ExgMode;
            var modes = c.ExgModes;
            return current >= 0 && current < modes.Count ? modes[current].Sensor : "";
        }

        /// <summary>What the chips hold, and each ExG mode the library holds back with its reason.</summary>
        public static string Holds(Configuration c)
        {
            var current = c.ExgMode;
            var modes = c.ExgModes;
            var holds = current >= 0 && current < modes.Count ? modes[current].Label : "Off";
            var held = c.Sensors.Where(k => IsExgSensor(k) && modes.All(m => m.Sensor != k))
                .Select(k => (k, Why: c.SensorUnavailable(k))).Where(h => h.Why != null)
                .Select(h => $" {Configure.SensorName(h.k)}: {h.Why}");
            return $"The chips hold: {holds}." + string.Concat(held);
        }

        /// <summary>The gain and the resolution, as the library lists them.</summary>
        public static IReadOnlyList<Setting> FrontSettings(Configuration c)
        {
            var settings = c.Settings;
            return Front.Select(key => settings.FirstOrDefault(s => s.Key == key)).Where(s => s != null).Select(s => s!).ToList();
        }

        /// <summary>The rest of the library's ExG settings, in its order: under Advanced.</summary>
        public static IReadOnlyList<Setting> AdvancedSettings(Configuration c) =>
            c.Settings.Where(s => s.Key.StartsWith("exg_", StringComparison.Ordinal) && !Front.Contains(s.Key)).ToList();

        /// <summary>Chip <paramref name="chip"/>'s (0 or 1) 10 register bytes in the configuration (bytes 10-19, then 20-29), as hex.</summary>
        public static string BankHex(byte[] bytes, int chip) =>
            string.Join(" ", bytes.Skip(10 + chip * 10).Take(10).Select(b => b.ToString("x2", CultureInfo.InvariantCulture)));

        /// <summary>10 bytes from hex ("02 a0 10 ...", "0x02,0xA0,..."); null for anything else.</summary>
        public static byte[]? ParseBank(string text)
        {
            var hex = Regex.Replace(Regex.Replace(text ?? "", "0x", "", RegexOptions.IgnoreCase), "[^0-9a-fA-F]", " ")
                .Split(new[] { ' ' }, StringSplitOptions.RemoveEmptyEntries);
            if (hex.Length != 10 || hex.Any(h => h.Length > 2)) return null;
            return hex.Select(h => byte.Parse(h, NumberStyles.HexNumber, CultureInfo.InvariantCulture)).ToArray();
        }

        /// <summary>
        /// The edit taken again from its own bytes with chip <paramref name="chip"/>'s registers set from
        /// hex, so the card and the sensors show what the banks now hold. The event channel's and audio's
        /// settings are kept where the device said it has them. The caller disposes of the old edit.
        /// </summary>
        /// <exception cref="ArgumentException">Not 10 bytes of hex (<see cref="BankFormat"/>); nothing is changed.</exception>
        public static Configuration EditBank(Configuration c, DeviceIdentity device, int chip, string text, bool eventChannel = false, bool audio = false)
        {
            if (chip != 0 && chip != 1) throw new ArgumentOutOfRangeException(nameof(chip));
            var bank = ParseBank(text) ?? throw new ArgumentException(BankFormat, nameof(text));
            var bytes = c.Bytes;
            Array.Copy(bank, 0, bytes, 10 + chip * 10, 10);
            var next = new Configuration(bytes, device);
            try
            {
                if (eventChannel) next.SetEventChannel(true);
                if (audio) next.SetAudio(true);
            }
            catch
            {
                next.Dispose();
                throw;
            }
            return next;
        }
    }
}
