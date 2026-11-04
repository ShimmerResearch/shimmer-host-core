using System;
using System.Collections.Generic;
using ShimmerResearch.LogAndStream.Interop;

namespace ShimmerResearch.LogAndStream
{
    /// <summary>One value a setting takes, with the Java driver's label for it.</summary>
    public sealed record SettingOption(long Value, string Label);

    /// <summary>A setting a configuration has (<see cref="Configuration.Settings"/>).</summary>
    /// <param name="Key">Its name, e.g. "gyro_range": the same in every release and binding.</param>
    /// <param name="Label">What the Java driver calls it, for display.</param>
    /// <param name="IsText">Text (a name: GetText, SetText) rather than a number.</param>
    /// <param name="ReadOnly">Why it can be read but not set; null if it can be set.</param>
    /// <param name="Options">The values it takes where it is a choice; empty for a number or text.</param>
    public sealed record Setting(string Key, string Label, bool IsText, string? ReadOnly, IReadOnlyList<SettingOption> Options);

    /// <summary>
    /// A device's configuration bytes under edit, changed as the Java driver changes them: a connected
    /// device's (<see cref="LogAndStreamProtocol.EditConfiguration"/>), or bytes read some other way with
    /// the device's hardware, firmware and expansion board (the constructor, as
    /// <see cref="DeviceIdentity"/> gives them).
    /// </summary>
    /// <remarks>
    /// <para>Each change is edited into the bytes; only the fields it owns change, and nothing reaches
    /// the device until the host writes <see cref="Bytes"/> with
    /// <see cref="LogAndStreamProtocol.WriteConfiguration"/>.</para>
    /// <para>Settings are numbers or text, by name ("gyro_range", "gsr_range", "device_name", ...). A
    /// range change also writes the device's calibration for the new range, as the driver does.
    /// Sensors are turned on and off by name ("gyro", "gsr", ...) with the driver's rules. A change
    /// that is refused throws <see cref="ShimmerRefusedException"/> with the core's reason, and
    /// changes nothing. The settings and their options can change with an edit: list them again after
    /// one.</para>
    /// <code>
    /// using var c = protocol.EditConfiguration()!;
    /// c.Set("gsr_range", 1);
    /// var notes = c.SetSensorEnabled("gsr", true);   // what else the rules changed
    /// protocol.WriteConfiguration(c.Bytes);
    /// </code>
    /// <para>Not thread-safe: one thread at a time. Dispose of it when done.</para>
    /// </remarks>
    public sealed class Configuration : IDisposable
    {
        private readonly ConfigurationHandle _c;

        internal Configuration(ConfigurationHandle handle) { _c = handle; }

        /// <summary>
        /// Configuration bytes read some other way (a docked device's, a file's), from a LogAndStream
        /// device with this hardware, firmware and expansion board.
        /// </summary>
        /// <exception cref="ArgumentException">Bytes too short to be a configuration, or hardware or firmware this library does not support.</exception>
        public Configuration(byte[] data, int hardwareVersion, int firmwareMajor, int firmwareMinor, int firmwareInternal,
            int expansionBoardId, int expansionBoardRevision, int expansionBoardSpecial)
        {
            Library.EnsureLoaded();
            _c = Native.shimmer_logandstream_config_new((uint)hardwareVersion, (uint)firmwareMajor, (uint)firmwareMinor,
                (uint)firmwareInternal, (uint)expansionBoardId, (uint)expansionBoardRevision, (uint)expansionBoardSpecial,
                data, (uint)data.Length);
            if (_c.IsInvalid)
            {
                _c.Dispose();
                throw new ArgumentException(
                    "bytes too short to be a configuration, or hardware or firmware this library does not support", nameof(data));
            }
        }

        /// <summary>Configuration bytes read some other way, from a device with this identity.</summary>
        public Configuration(byte[] data, DeviceIdentity device)
            : this(data, device.HardwareVersion, device.FirmwareMajor, device.FirmwareMinor, device.FirmwareInternal,
                device.ExpansionBoardId, device.ExpansionBoardRevision, device.ExpansionBoardSpecial) { }

        /// <summary>The bytes as edited so far, to write with <see cref="LogAndStreamProtocol.WriteConfiguration"/>.</summary>
        public unsafe byte[] Bytes
        {
            get { var p = Native.shimmer_logandstream_config_bytes(Handle, out var n); return Utf8.Bytes(p, n); }
        }

        /// <summary>The sampling rate the bytes hold, in Hz.</summary>
        public double SamplingRate => Native.shimmer_logandstream_config_sampling_rate(Handle);

        /// <summary>Sets the sampling rate as the Java driver does: corrected to one the device's clock divides to, and every sensor's own rate re-derived.</summary>
        public void SetSamplingRate(double rateHz) => Check(Native.shimmer_logandstream_config_set_sampling_rate(Handle, rateHz));

        /// <summary>The settings this device has, with their labels, options and why one is read-only.</summary>
        public IReadOnlyList<Setting> Settings
        {
            get
            {
                var c = Handle;
                var count = Native.shimmer_logandstream_config_setting_count(c);
                var settings = new List<Setting>((int)count);
                for (uint i = 0; i < count; i++)
                {
                    var optionCount = Native.shimmer_logandstream_config_setting_option_count(c, i);
                    var options = new SettingOption[optionCount];
                    for (uint j = 0; j < optionCount; j++)
                        options[j] = new SettingOption(
                            Native.shimmer_logandstream_config_setting_option_value(c, i, j),
                            Utf8.Read(Native.shimmer_logandstream_config_setting_option_label(c, i, j)) ?? "");
                    settings.Add(new Setting(
                        Utf8.Read(Native.shimmer_logandstream_config_setting_key(c, i)) ?? "",
                        Utf8.Read(Native.shimmer_logandstream_config_setting_label(c, i)) ?? "",
                        Native.shimmer_logandstream_config_setting_is_text(c, i) == 1,
                        Utf8.Read(Native.shimmer_logandstream_config_setting_read_only(c, i)),
                        options));
                }
                return settings;
            }
        }

        /// <summary>A number setting's value: an option's value, or the number itself.</summary>
        /// <exception cref="ShimmerRefusedException">A setting this configuration does not have, or a text one.</exception>
        public long Get(string key)
        {
            Check(Native.shimmer_logandstream_config_get(Handle, Utf8.Z(key), out var value));
            return value;
        }

        /// <summary>Sets a number setting as the Java driver sets it.</summary>
        /// <exception cref="ShimmerRefusedException">No such setting, a read-only one, or a value it does not take.</exception>
        public void Set(string key, long value) => Check(Native.shimmer_logandstream_config_set(Handle, Utf8.Z(key), value));

        /// <summary>A text setting's value.</summary>
        /// <exception cref="ShimmerRefusedException">A setting this configuration does not have, or a number one.</exception>
        public string GetText(string key) =>
            Utf8.Read(Native.shimmer_logandstream_config_get_text(Handle, Utf8.Z(key)))
            ?? throw new ShimmerRefusedException($"no text setting {key}");

        /// <summary>Sets a text setting as the Java driver sets it.</summary>
        /// <exception cref="ShimmerRefusedException">As <see cref="Set"/>.</exception>
        public void SetText(string key, string text) =>
            Check(Native.shimmer_logandstream_config_set_text(Handle, Utf8.Z(key), Utf8.Z(text)));

        /// <summary>The sensors this device can turn on, by name (e.g. "gyro", "gsr").</summary>
        public IReadOnlyList<string> Sensors
        {
            get
            {
                var c = Handle;
                var count = Native.shimmer_logandstream_config_sensor_count(c);
                var keys = new string[count];
                for (uint i = 0; i < count; i++) keys[i] = Utf8.Read(Native.shimmer_logandstream_config_sensor_key(c, i)) ?? "";
                return keys;
            }
        }

        /// <summary>Whether a sensor is on.</summary>
        /// <exception cref="ShimmerRefusedException">A sensor this device does not have.</exception>
        public bool SensorEnabled(string key)
        {
            var on = Native.shimmer_logandstream_config_sensor_enabled(Handle, Utf8.Z(key));
            if (on < 0) throw new ShimmerRefusedException($"this device has no sensor {key}");
            return on == 1;
        }

        /// <summary>
        /// Turns a sensor on or off with the Java driver's rules; returns what else that changed (a
        /// conflicting sensor turned off, the expansion power), one note each.
        /// </summary>
        /// <exception cref="ShimmerRefusedException">A sensor this device does not have.</exception>
        public IReadOnlyList<string> SetSensorEnabled(string key, bool on)
        {
            var c = Handle;
            Check(Native.shimmer_logandstream_config_set_sensor_enabled(c, Utf8.Z(key), on ? 1 : 0));
            var count = Native.shimmer_logandstream_config_note_count(c);
            var notes = new string[count];
            for (uint i = 0; i < count; i++) notes[i] = Utf8.Read(Native.shimmer_logandstream_config_note(c, i)) ?? "";
            return notes;
        }

        /// <summary>What the bytes as they stand break: sensors on that conflict, a sensor the board lacks, an IMU slower than the sampling rate.</summary>
        public IReadOnlyList<string> Problems
        {
            get
            {
                var c = Handle;
                var count = Native.shimmer_logandstream_config_problem_count(c);
                var problems = new string[count];
                for (uint i = 0; i < count; i++) problems[i] = Utf8.Read(Native.shimmer_logandstream_config_problem(c, i)) ?? "";
                return problems;
            }
        }

        /// <summary>Frees the core's configuration. Further calls throw ObjectDisposedException.</summary>
        public void Dispose() => _c.Dispose();

        private ConfigurationHandle Handle
        {
            get
            {
                if (_c.IsClosed) throw new ObjectDisposedException(nameof(Configuration));
                return _c;
            }
        }

        /// <summary>A change's outcome: a refusal throws with the core's reason, read at once.</summary>
        private void Check(int code)
        {
            if (code == Abi.ErrorRefused)
                throw new ShimmerRefusedException(Utf8.Read(Native.shimmer_logandstream_config_message(Handle)) ?? "refused");
            Library.Check(code, "configuration");
        }
    }
}
