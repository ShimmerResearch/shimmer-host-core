using System;
using System.Collections.Generic;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore.LogAndStream
{
    /// <summary>A button mode, a value of configuration byte 232's button_mode (C ABI 23).</summary>
    public enum ButtonMode
    {
        /// <summary>As before: Start Logging On Button Press decides.</summary>
        Legacy = Abi.ButtonModeLegacy,
        Disabled = Abi.ButtonModeDisabled,
        /// <summary>A press starts and stops logging.</summary>
        SinglePress = Abi.ButtonModeSinglePress,
        /// <summary>A double press starts and stops logging.</summary>
        DoublePress = Abi.ButtonModeDoublePress,
        /// <summary>A double press starts and stops logging, and every press is recorded.</summary>
        DoubleRecorded = Abi.ButtonModeDoubleRecorded,
        /// <summary>Every press is recorded, logging untouched.</summary>
        Recorded = Abi.ButtonModeRecorded,
    }

    /// <summary>What a press of the button does to logging, one of a button mode's two parts (C ABI 23).</summary>
    public enum ButtonLogging
    {
        /// <summary>Start Logging On Button Press decides (mode 0).</summary>
        AsBefore = Abi.ButtonLoggingAsBefore,
        /// <summary>Nothing (modes 1 and 5).</summary>
        None = Abi.ButtonLoggingNone,
        /// <summary>A press starts and stops it (mode 2).</summary>
        SinglePress = Abi.ButtonLoggingSinglePress,
        /// <summary>A double press starts and stops it (modes 3 and 4).</summary>
        DoublePress = Abi.ButtonLoggingDoublePress,
    }

    /// <summary>A button mode in its two parts (C ABI 23): whether every press and release is recorded, and what a press does to logging.</summary>
    public sealed record ButtonModeParts(bool RecordsPresses, ButtonLogging Logging);

    /// <summary>
    /// What a configuration's device's board supports of the event channel's inputs (C ABI 45):
    /// <see cref="Configuration.BoardSupport"/>. A Shimmer3R with an SR48-6-0 board has neither;
    /// every other board has both.
    /// </summary>
    /// <param name="RecordsPresses">The board passes the button's presses to the firmware, which can record them.</param>
    /// <param name="TtlInput">The board has the TTL input.</param>
    public sealed record BoardSupport(bool RecordsPresses, bool TtlInput);

    /// <summary>
    /// What configuration byte 232 does on a device as the bytes stand, as the firmware works it out
    /// with byte 217 and the board (C ABI 45): <see cref="Configuration.ButtonLogModeBehaviour"/>.
    /// </summary>
    /// <param name="PressTogglesLogging">A press starts and stops logging.</param>
    /// <param name="DoublePress">It takes a double press.</param>
    /// <param name="RecordsPresses">Every press is recorded in the event file.</param>
    /// <param name="UndockStartsLogging">Undocking starts logging.</param>
    /// <param name="LoggingDisabled">Nothing can start SD logging.</param>
    /// <param name="ButtonDisabled">The button does nothing, its LED included.</param>
    public sealed record ButtonLogModeBehaviour(
        bool PressTogglesLogging, bool DoublePress, bool RecordsPresses, bool UndockStartsLogging, bool LoggingDisabled, bool ButtonDisabled)
    {
        internal static ButtonLogModeBehaviour Of(int flags) => new(
            (flags & Abi.ButtonPressTogglesLogging) != 0,
            (flags & Abi.ButtonDoublePress) != 0,
            (flags & Abi.ButtonRecordsPresses) != 0,
            (flags & Abi.ButtonUndockStartsLogging) != 0,
            (flags & Abi.ButtonLoggingDisabled) != 0,
            (flags & Abi.ButtonDisabled) != 0);
    }

    /// <summary>One choice of what a press does, with its label (C ABI 23).</summary>
    public sealed record ButtonLoggingOption(ButtonLogging Logging, string Label);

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
    /// Configuration bytes 232 and 233 (the event channel's settings, and audio recording's) are
    /// offered only where the firmware has them: see <see cref="SetEventChannel"/>.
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
            _c = Native.shimmer_host_core_logandstream_config_new((uint)hardwareVersion, (uint)firmwareMajor, (uint)firmwareMinor,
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
            get { var p = Native.shimmer_host_core_logandstream_config_bytes(Handle, out var n); return Utf8.Bytes(p, n); }
        }

        /// <summary>The sampling rate the bytes hold, in Hz.</summary>
        public double SamplingRate => Native.shimmer_host_core_logandstream_config_sampling_rate(Handle);

        /// <summary>Sets the sampling rate as the Java driver does: corrected to one the device's clock divides to, and every sensor's own rate re-derived.</summary>
        public void SetSamplingRate(double rateHz) => Check(Native.shimmer_host_core_logandstream_config_set_sampling_rate(Handle, rateHz));

        /// <summary>The settings this device has, with their labels, options and why one is read-only.</summary>
        public IReadOnlyList<Setting> Settings
        {
            get
            {
                var c = Handle;
                var count = Native.shimmer_host_core_logandstream_config_setting_count(c);
                var settings = new List<Setting>((int)count);
                for (uint i = 0; i < count; i++)
                {
                    var optionCount = Native.shimmer_host_core_logandstream_config_setting_option_count(c, i);
                    var options = new SettingOption[optionCount];
                    for (uint j = 0; j < optionCount; j++)
                        options[j] = new SettingOption(
                            Native.shimmer_host_core_logandstream_config_setting_option_value(c, i, j),
                            Utf8.Read(Native.shimmer_host_core_logandstream_config_setting_option_label(c, i, j)) ?? "");
                    settings.Add(new Setting(
                        Utf8.Read(Native.shimmer_host_core_logandstream_config_setting_key(c, i)) ?? "",
                        Utf8.Read(Native.shimmer_host_core_logandstream_config_setting_label(c, i)) ?? "",
                        Native.shimmer_host_core_logandstream_config_setting_is_text(c, i) == 1,
                        Utf8.Read(Native.shimmer_host_core_logandstream_config_setting_read_only(c, i)),
                        options));
                }
                return settings;
            }
        }

        /// <summary>A number setting's value: an option's value, or the number itself.</summary>
        /// <exception cref="ShimmerRefusedException">A setting this configuration does not have, or a text one.</exception>
        public long Get(string key)
        {
            Check(Native.shimmer_host_core_logandstream_config_get(Handle, Utf8.Z(key), out var value));
            return value;
        }

        /// <summary>Sets a number setting as the Java driver sets it.</summary>
        /// <exception cref="ShimmerRefusedException">No such setting, a read-only one, or a value it does not take.</exception>
        public void Set(string key, long value) => Check(Native.shimmer_host_core_logandstream_config_set(Handle, Utf8.Z(key), value));

        /// <summary>A text setting's value.</summary>
        /// <exception cref="ShimmerRefusedException">A setting this configuration does not have, or a number one.</exception>
        public string GetText(string key) =>
            Utf8.Read(Native.shimmer_host_core_logandstream_config_get_text(Handle, Utf8.Z(key)))
            ?? throw new ShimmerRefusedException($"no text setting {key}");

        /// <summary>
        /// What a text setting becomes when it is set empty (C ABI 45), for a host to show as the
        /// field's placeholder: device_name "Shimmer_" and the last four hex digits of the MAC address
        /// the bytes hold, trial_name "DefaultTrial", as the Java driver names them.
        /// </summary>
        /// <exception cref="ShimmerRefusedException">As <see cref="GetText"/>.</exception>
        public string DefaultText(string key) =>
            Utf8.Read(Native.shimmer_host_core_logandstream_config_default_text(Handle, Utf8.Z(key)))
            ?? throw new ShimmerRefusedException($"no text setting {key}");

        /// <summary>
        /// Whether the bytes were never written (C ABI 45): the first six are 0xFF, as an erased
        /// configuration memory reads, until a host writes the device a configuration.
        /// </summary>
        public bool IsBlank
        {
            get
            {
                var blank = Native.shimmer_host_core_logandstream_config_blank(Handle);
                Check(blank);
                return blank == 1;
            }
        }

        /// <summary>Sets a text setting as the Java driver sets it.</summary>
        /// <exception cref="ShimmerRefusedException">As <see cref="Set"/>.</exception>
        public void SetText(string key, string text) =>
            Check(Native.shimmer_host_core_logandstream_config_set_text(Handle, Utf8.Z(key), Utf8.Z(text)));

        /// <summary>The sensors this device can turn on, by name (e.g. "gyro", "gsr").</summary>
        public IReadOnlyList<string> Sensors
        {
            get
            {
                var c = Handle;
                var count = Native.shimmer_host_core_logandstream_config_sensor_count(c);
                var keys = new string[count];
                for (uint i = 0; i < count; i++) keys[i] = Utf8.Read(Native.shimmer_host_core_logandstream_config_sensor_key(c, i)) ?? "";
                return keys;
            }
        }

        /// <summary>Whether a sensor is on.</summary>
        /// <exception cref="ShimmerRefusedException">A sensor this device does not have.</exception>
        public bool SensorEnabled(string key)
        {
            var on = Native.shimmer_host_core_logandstream_config_sensor_enabled(Handle, Utf8.Z(key));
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
            Check(Native.shimmer_host_core_logandstream_config_set_sensor_enabled(c, Utf8.Z(key), on ? 1 : 0));
            var count = Native.shimmer_host_core_logandstream_config_note_count(c);
            var notes = new string[count];
            for (uint i = 0; i < count; i++) notes[i] = Utf8.Read(Native.shimmer_host_core_logandstream_config_note(c, i)) ?? "";
            return notes;
        }

        /// <summary>
        /// Why a sensor cannot be turned on, or null when it can (C ABI 34): the board does not carry it
        /// (the boards that do, and this one, are named), the hardware has no such part, or this release
        /// has no command that writes it. A sensor that conflicts with one that is on can be turned on.
        /// </summary>
        public string? SensorUnavailable(string key) =>
            Utf8.Read(Native.shimmer_host_core_logandstream_config_sensor_unavailable(Handle, Utf8.Z(key)));

        /// <summary>The ExG modes this device has, in a picker's order (C ABI 34); none without ExG.</summary>
        public IReadOnlyList<ExgMode> ExgModes
        {
            get
            {
                var c = Handle;
                var count = Native.shimmer_host_core_logandstream_config_exg_mode_count(c);
                var modes = new ExgMode[count];
                for (uint i = 0; i < count; i++)
                    modes[i] = new ExgMode(Utf8.Read(Native.shimmer_host_core_logandstream_config_exg_mode_label(c, i)) ?? "",
                        Utf8.Read(Native.shimmer_host_core_logandstream_config_exg_mode_sensor(c, i)) ?? "");
                return modes;
            }
        }

        /// <summary>The index in <see cref="ExgModes"/> of the mode the chips are in; -1 for none.</summary>
        public int ExgMode => Native.shimmer_host_core_logandstream_config_exg_mode(Handle);

        /// <summary>
        /// Puts the ExG chips in mode <paramref name="i"/> of <see cref="ExgModes"/>, or off for -1, as the
        /// Java driver sets them when the mode's sensor is turned on; two modes are never on together.
        /// Returns what else that changed, one note each.
        /// </summary>
        /// <exception cref="ShimmerRefusedException">A mode this device does not have.</exception>
        public IReadOnlyList<string> SetExgMode(int i)
        {
            var c = Handle;
            Check(Native.shimmer_host_core_logandstream_config_set_exg_mode(c, i));
            var count = Native.shimmer_host_core_logandstream_config_note_count(c);
            var notes = new string[count];
            for (uint n = 0; n < count; n++) notes[n] = Utf8.Read(Native.shimmer_host_core_logandstream_config_note(c, n)) ?? "";
            return notes;
        }

        /// <summary>
        /// Replaces ExG chip <paramref name="chip"/>'s (0 or 1) ten register bytes, configuration bytes
        /// 10-19 and then 20-29, as a host sets a bank it edits by hand (C ABI 47). Only those bytes
        /// change: <see cref="ExgMode"/>, the sensors and the ExG settings then read what the bank holds,
        /// and this configuration keeps all it knows of the device it was read from (the calibrations
        /// its dump gave for the ranges not in use, the button mode it was read in), which one made
        /// again from these bytes loses.
        /// </summary>
        /// <exception cref="ShimmerRefusedException">Another chip, or anything but ten bytes; nothing is changed.</exception>
        public void SetExgRegisters(int chip, byte[] registers)
        {
            if (registers == null) throw new ArgumentNullException(nameof(registers));
            if (chip < 0) throw new ShimmerRefusedException($"no ExG chip {chip}: the chips are 0 and 1");
            Check(Native.shimmer_host_core_logandstream_config_set_exg_registers(Handle, (uint)chip, registers, (uint)registers.Length));
        }

        /// <summary>
        /// Gives this configuration the unit's calibration dump (C ABI 49): a docked unit's card file,
        /// <c>/Calibration/calib_&lt;the last four hex digits of its MAC&gt;</c>, or a GET_CALIB_DUMP reply.
        /// A unit read through a dock or its USB port gives its configuration and no calibrations:
        /// they are on its card, which is a drive while it is docked. Each record for a sensor and range
        /// this device has replaces what the configuration held, except one for a range a calibration
        /// was typed for (<see cref="SetCalibrationForRange"/>); a range change then writes the unit's
        /// own calibration for the new range. Docked, the card's file is the unit's calibration, so the
        /// block for a range in use takes the file's record where the two differ, as Consensys's
        /// configuration does; no other byte changes.
        /// </summary>
        /// <returns>How many records it took: 0 for bytes that are not this kind of device's dump.</returns>
        public int ApplyCalibrationDump(byte[] dump)
        {
            if (dump == null) throw new ArgumentNullException(nameof(dump));
            var taken = Native.shimmer_host_core_logandstream_config_apply_calibration_dump(Handle, dump, (uint)dump.Length);
            Library.Check(taken, "configuration");
            return taken;
        }

        /// <summary>
        /// Sets a sensor's calibration (its dump sensor ID) at any of its ranges (C ABI 49), dated
        /// <paramref name="calibTimeMs"/> (milliseconds since 1970, this host's clock): for the range in
        /// use the sensor's block takes it, for another a later change to that range writes it. A
        /// calibration dump given after it does not replace it. A Shimmer3 LSM303DLHC's mag block holds
        /// the calibration of the mag range set, as the firmware files it.
        /// </summary>
        /// <param name="offset">3 values.</param>
        /// <param name="sensitivity">3 values.</param>
        /// <param name="alignment">9 values, row by row.</param>
        /// <exception cref="ArgumentException">The values are not 3, 3 and 9.</exception>
        /// <exception cref="ShimmerRefusedException">A sensor or range the device has no calibration for, a value that is not a number, or a time before 1970; nothing is changed.</exception>
        public void SetCalibrationForRange(uint sensorId, uint range, IReadOnlyList<double> offset, IReadOnlyList<double> sensitivity,
            IReadOnlyList<double> alignment, long calibTimeMs)
        {
            var o = LogAndStreamProtocol.Doubles(offset, 3, nameof(offset));
            var s = LogAndStreamProtocol.Doubles(sensitivity, 3, nameof(sensitivity));
            var a = LogAndStreamProtocol.Doubles(alignment, 9, nameof(alignment));
            Check(Native.shimmer_host_core_logandstream_config_set_calibration_for_range(Handle, sensorId, range, o, s, a, calibTimeMs));
        }

        /// <summary>
        /// The calibration dump to write to the unit's card after a docked configuration write
        /// (C ABI 49), to the file it was read from (<c>/Calibration/calib_&lt;the last four hex digits
        /// of its MAC&gt;</c>): at undock the unit reads it, and its calibrations follow the
        /// configuration. It holds every sensor and range as this configuration holds them: the
        /// records <see cref="ApplyCalibrationDump"/> took and the calibrations typed since. Null until
        /// a dump was given, since without one the ranges the unit has its own calibration for would be
        /// written back as defaults.
        /// </summary>
        public unsafe byte[]? CalibrationDump
        {
            get
            {
                var p = Native.shimmer_host_core_logandstream_config_calibration_dump(Handle, out var n);
                return p == null ? null : Utf8.Bytes(p, n);
            }
        }

        /// <summary>
        /// Each enabled sensor's own rate against the sampling rate (C ABI 34): the gyroscope, the
        /// wide-range accelerometer and the magnetometer, in that order; one that is off or powered down has no row.
        /// </summary>
        public IReadOnlyList<RateRow> RateRows
        {
            get
            {
                var c = Handle;
                var count = Native.shimmer_host_core_logandstream_config_rate_row_count(c);
                var rows = new RateRow[count];
                for (uint i = 0; i < count; i++)
                {
                    Library.Check(Native.shimmer_host_core_logandstream_config_rate_row(c, i, out var sensor, out var hz, out var covers), "config_rate_row");
                    rows[i] = new RateRow(Utf8.Read(sensor) ?? "", hz, covers != 0);
                }
                return rows;
            }
        }

        /// <summary>
        /// Why a setting is held or hidden on this configuration, or null when it is free (C ABI 34): the
        /// event channel's and the audio ones until the device has said it has them, and "tcxo", always.
        /// </summary>
        public string? SettingGate(string key) =>
            Utf8.Read(Native.shimmer_host_core_logandstream_config_setting_gate(Handle, Utf8.Z(key)));

        /// <summary>What the bytes as they stand break: sensors on that conflict, a sensor the board lacks, an IMU slower than the sampling rate.</summary>
        public IReadOnlyList<string> Problems
        {
            get
            {
                var c = Handle;
                var count = Native.shimmer_host_core_logandstream_config_problem_count(c);
                var problems = new string[count];
                for (uint i = 0; i < count; i++) problems[i] = Utf8.Read(Native.shimmer_host_core_logandstream_config_problem(c, i)) ?? "";
                return problems;
            }
        }

        /// <summary>
        /// What the device's board supports of the event channel's inputs, as the firmware decides it
        /// (C ABI 45): a Shimmer3R with an SR48-6-0 board neither records presses nor has the TTL
        /// input, and the firmware drops both from byte 232; every other board has both.
        /// </summary>
        public BoardSupport BoardSupport
        {
            get
            {
                var flags = Native.shimmer_host_core_logandstream_config_board_support(Handle);
                Check(flags);
                return new BoardSupport((flags & Abi.BoardRecordsPresses) != 0, (flags & Abi.BoardTtlInput) != 0);
            }
        }

        /// <summary>
        /// What configuration byte 232 does on the device as the bytes stand, as the firmware works it
        /// out with Start Logging On Button Press (byte 217) and the board (C ABI 45); null without the
        /// event channel, whose firmware does not read the byte.
        /// </summary>
        public ButtonLogModeBehaviour? ButtonLogModeBehaviour
        {
            get
            {
                var flags = Native.shimmer_host_core_logandstream_config_button_log_mode_behaviour(Handle);
                return flags < 0 ? null : LogAndStream.ButtonLogModeBehaviour.Of(flags);
            }
        }

        /// <summary>
        /// Says whether the firmware the bytes are for has the event channel (C ABI 22), which brings
        /// configuration byte 232's settings in (button_mode, log_triggers, ttl_input) or takes them
        /// out. It is for bytes read some other way: a connected device's configuration
        /// (<see cref="LogAndStreamProtocol.EditConfiguration"/>) has them where the device had said
        /// so. List the settings again after it. log_triggers is held, not offered, while button_mode
        /// is "As before" (<see cref="SettingGate"/> says why).
        /// </summary>
        public void SetEventChannel(bool on) => Check(Native.shimmer_host_core_logandstream_config_set_event_channel(Handle, on ? 1u : 0u));

        /// <summary>
        /// The same for audio recording and configuration byte 233's settings (audio_mode,
        /// sound_level); ignored on a Shimmer3, which has no microphone.
        /// </summary>
        public void SetAudio(bool on) => Check(Native.shimmer_host_core_logandstream_config_set_audio(Handle, on ? 1u : 0u));

        /// <summary>
        /// Makes on these bytes the checks the connected device's firmware will make when it takes
        /// them (C ABI 22), so that what is written is what reads back: the TCXO setting cleared,
        /// always; where the device has said it has the event channel, byte 232 corrected, single
        /// touch cleared and Start Logging On Button Press held at the button mode's nearest
        /// equivalent (and on an SR48-6-0 board no press recording and no TTL input); where it has
        /// said it records audio, byte 233 corrected. Call it before
        /// <see cref="LogAndStreamProtocol.WriteConfiguration"/>.
        /// </summary>
        /// <param name="protocol">The connected device's protocol.</param>
        /// <returns>How many bytes it changed; 0 for none.</returns>
        public int ApplyFirmwareRules(LogAndStreamProtocol protocol)
        {
            if (protocol == null) throw new ArgumentNullException(nameof(protocol));
            var changed = Native.shimmer_host_core_logandstream_config_apply_firmware_rules(protocol.NativeHandle, Handle);
            Library.Check(changed < 0 ? changed : Abi.Ok, "configuration");
            return changed;
        }

        /// <summary>
        /// Whether a value of configuration byte 233, or of its audio_mode setting, keeps raw audio
        /// (C ABI 22): modes 2 and 3, by its bits 0 and 1. Raw audio records speech: ask the user
        /// before writing such a mode, and everyone near the device needs to know.
        /// </summary>
        /// <exception cref="ShimmerLibraryException">A value that is not a byte.</exception>
        public static bool AudioModeRecordsSpeech(long value)
        {
            Library.EnsureLoaded();
            var code = Native.shimmer_host_core_logandstream_audio_mode_records_speech(value < 0 || value > 255 ? 256u : (uint)value);
            Library.Check(code, "value");
            return code == 1;
        }

        /// <summary>
        /// Whether the firmware has the sound-level channel, from configuration byte 233 as a host
        /// wrote it and as the device read it back (C ABI 45): true when bit 4 came back, false when
        /// the firmware cleared it, which it does where it has no such channel; null when the byte
        /// written did not set bit 4, which asks nothing. Ask only where the configuration has audio:
        /// firmware from before audio recording stores the byte as written.
        /// </summary>
        /// <exception cref="ShimmerLibraryException">A value that is not a byte.</exception>
        public static bool? SoundLevelSupportedByReadback(long written, long readBack)
        {
            Library.EnsureLoaded();
            if (written < 0 || written > 255 || readBack < 0 || readBack > 255)
                Library.Check(Abi.ErrorArgument, "value");
            var has = Native.shimmer_host_core_logandstream_sound_level_supported_by_readback((uint)written, (uint)readBack);
            return has < 0 ? null : has == 1;
        }

        // C ABI 23: configuration byte 232's button_mode (bits 0-2) holds two settings a host can show
        // apart: whether every press and release is recorded, and what a press does to logging.

        /// <summary>
        /// A value of configuration byte 232, or of its button_mode setting, in its two parts, as the
        /// firmware reads it (corrected first).
        /// </summary>
        /// <exception cref="ShimmerLibraryException">A value that is not a byte.</exception>
        public static ButtonModeParts SplitButtonMode(long raw)
        {
            Library.EnsureLoaded();
            var value = Byte(raw);
            var records = Native.shimmer_host_core_logandstream_button_mode_records_presses(value);
            Library.Check(records, "value");
            var logging = Native.shimmer_host_core_logandstream_button_mode_logging(value);
            Library.Check(logging, "value");
            return new ButtonModeParts(records == 1, (ButtonLogging)logging);
        }

        /// <summary>
        /// The button mode to set for the two parts; null where the firmware has no mode for them
        /// together: presses are recorded only with no press or a double press
        /// (<see cref="CanRecordPressesWith"/>).
        /// </summary>
        /// <exception cref="ShimmerLibraryException">A logging that is not a <see cref="ButtonLogging"/>.</exception>
        public static ButtonMode? JoinButtonMode(bool recordsPresses, ButtonLogging logging)
        {
            Library.EnsureLoaded();
            var mode = Native.shimmer_host_core_logandstream_join_button_mode(recordsPresses ? 1u : 0u, (int)logging);
            if (mode == Abi.ErrorRefused) return null;
            Library.Check(mode, "value");
            return (ButtonMode)mode;
        }

        /// <summary>Whether presses can be recorded with this logging: with no press and a double press only.</summary>
        /// <exception cref="ShimmerLibraryException">A logging that is not a <see cref="ButtonLogging"/>.</exception>
        public static bool CanRecordPressesWith(ButtonLogging logging)
        {
            Library.EnsureLoaded();
            var code = Native.shimmer_host_core_logandstream_can_record_presses_with((int)logging);
            Library.Check(code, "value");
            return code == 1;
        }

        /// <summary>
        /// A value of configuration byte 232, corrected, with press recording turned on: a single press
        /// moves to a double press, and as before to what Start Logging On Button Press
        /// (<paramref name="userButtonEnable"/>, configuration byte 217 bit 5) made of it.
        /// </summary>
        /// <exception cref="ShimmerLibraryException">A value that is not a byte.</exception>
        public static int WithPressRecording(long raw, bool userButtonEnable)
        {
            Library.EnsureLoaded();
            var value = Native.shimmer_host_core_logandstream_with_press_recording(Byte(raw), userButtonEnable ? 1u : 0u);
            Library.Check(value, "value");
            return value;
        }

        /// <summary>The choices of what a press does, as before first, each with its label, as a setting offers them.</summary>
        public static IReadOnlyList<ButtonLoggingOption> ButtonLoggingOptions()
        {
            Library.EnsureLoaded();
            var count = Native.shimmer_host_core_logandstream_button_logging_option_count();
            var options = new List<ButtonLoggingOption>((int)count);
            for (uint i = 0; i < count; i++)
                options.Add(new ButtonLoggingOption((ButtonLogging)Native.shimmer_host_core_logandstream_button_logging_option_value(i),
                    Utf8.Read(Native.shimmer_host_core_logandstream_button_logging_option_label(i)) ?? ""));
            return options;
        }

        /// <summary>A value for a call that takes a byte: one that is not a byte is passed as one the library refuses.</summary>
        private static uint Byte(long value) => value < 0 || value > 255 ? 256u : (uint)value;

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
                throw new ShimmerRefusedException(Utf8.Read(Native.shimmer_host_core_logandstream_config_message(Handle)) ?? "refused");
            Library.Check(code, "configuration");
        }
    }
}
