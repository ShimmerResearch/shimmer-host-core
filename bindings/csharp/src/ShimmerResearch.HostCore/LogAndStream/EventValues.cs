using System;
using System.Collections.Generic;
using System.Linq;

namespace ShimmerResearch.HostCore.LogAndStream
{
    /// <summary>What the firmware's data-rate test measured, so far or in the end.</summary>
    /// <param name="Bytes">Bytes received from the device's start ACK on, whole packets or not.</param>
    /// <param name="ElapsedMs">Over how long, on the monotonic clock.</param>
    /// <param name="KibPerS">Kibibytes per second.</param>
    /// <param name="Packets">Whole test packets among those bytes.</param>
    /// <param name="MissingPackets">Packets missing between them, by their counters.</param>
    /// <param name="DroppedBytes">Bytes not in a whole test packet.</param>
    /// <param name="Complete">In a result, whether the test measured for its whole duration and the device then stopped. Always false in progress.</param>
    public sealed record DataRate(long Bytes, long ElapsedMs, double KibPerS, long Packets, long MissingPackets, long DroppedBytes, bool Complete)
    {
        /// <summary>The figures a <see cref="EventType.DataRateProgress"/> or <see cref="EventType.DataRateResult"/> event carries; null for any other event.</summary>
        public static DataRate? Of(Event e) => e.Carried<DataRate>();

        internal static DataRate FromValues(double[] v) =>
            new DataRate((long)v[0], (long)v[1], v[2], (long)v[3], (long)v[4], (long)v[5], v[6] != 0);
    }

    /// <summary>The device's status bytes, as the Java driver's parseStatusByte reads them.</summary>
    /// <param name="UsbPluggedIn">Null when the firmware does not say: only a Shimmer3R from LogAndStream v1.00.024 does.</param>
    /// <param name="AudioRecording">The audio recorder is recording (C ABI 22). Null as <paramref name="UsbPluggedIn"/> is. Firmware that
    /// does not record audio sends false, so false is the device's word only where <see cref="LogAndStreamProtocol.Audio"/> is true.</param>
    /// <param name="AudioFault">The audio recorder has had a fault (C ABI 22); it stays set after logging stops, until the next
    /// session starts. Null, and false, as <paramref name="AudioRecording"/> is.</param>
    public sealed record DeviceStatus(bool Docked, bool Sensing, bool RtcSet, bool SdLogging, bool Streaming, bool SdPresent, bool SdError, bool RedLedOn, bool? UsbPluggedIn,
        bool? AudioRecording, bool? AudioFault)
    {
        /// <summary>The status a <see cref="EventType.Status"/> event carries; null for any other event.</summary>
        public static DeviceStatus? Of(Event e) => e.Carried<DeviceStatus>();

        internal static DeviceStatus FromValues(double[] v) =>
            new DeviceStatus(v[0] != 0, v[1] != 0, v[2] != 0, v[3] != 0, v[4] != 0, v[5] != 0, v[6] != 0, v[7] != 0,
                Flag(v, 8), Flag(v, 9), Flag(v, 10));

        /// <summary>A flag the firmware may not send: null where it is -1.</summary>
        private static bool? Flag(double[] v, int i) => i >= v.Length || v[i] < 0 ? (bool?)null : v[i] != 0;
    }

    /// <summary>How an event channel probe, opt-in or opt-out ended (C ABI 22).</summary>
    /// <param name="Complete">The device acknowledged it. A probe that is not complete says the firmware has no event channel.</param>
    /// <param name="Enabled">What was asked: true for an opt-in, false for an opt-out or the probe.</param>
    public sealed record EventStreamResult(bool Complete, bool Enabled, string Message)
    {
        /// <summary>How an event channel probe, opt-in or opt-out ended, as an <see cref="EventType.EventStreamResult"/> event says; null for any other event.</summary>
        public static EventStreamResult? Of(Event e) => e.Carried<EventStreamResult>();

        internal static EventStreamResult FromValues(double[] v, string message) => new EventStreamResult(v[0] != 0, v[1] != 0, message);
    }

    /// <summary>
    /// One event channel record (C ABI 22): a button or TTL edge, the inputs' state, a heartbeat or a
    /// loss, with its own time on the device's clock. A record can come after packets sampled later
    /// than its edge: order by <paramref name="Ticks"/>.
    /// </summary>
    /// <param name="Kind">What it is: <see cref="KindEdge"/>, <see cref="KindInputsState"/>, <see cref="KindHeartbeat"/> or <see cref="KindEdgesLost"/>.</param>
    /// <param name="Flags">Bit 0 a time latched by hardware, bit 1 an edge put back by the debounce, bit 2 read late, bit 7 the last record of a file.</param>
    /// <param name="Sequence">The link's own sequence number, from 0 at the opt-in: a gap is records the link lost.</param>
    /// <param name="Ticks">Its time on the device's clock, <see cref="TicksPerSecond"/> ticks a second.</param>
    /// <param name="Channel"><see cref="ChannelButton"/>, <see cref="ChannelTtl"/> or <see cref="ChannelNone"/>.</param>
    /// <param name="State">Every input's state after it: bit 0 the button held, bit 1 the TTL input high.</param>
    /// <param name="Dropped">The edges dropped since the opt-in.</param>
    /// <param name="Description">What it is, in the library's words: "Button pressed", "TTL low", "Initial state".</param>
    public sealed record EventRecord(int Kind, int Flags, int Sequence, long Ticks, int Channel, int State, int Dropped, string Description)
    {
        /// <summary>The event channel record an <see cref="EventType.EventRecord"/> event carries; null for any other event.</summary>
        public static EventRecord? Of(Event e) => e.Carried<EventRecord>();

        /// <summary>A button or TTL edge.</summary>
        public const int KindEdge = 1;
        /// <summary>The inputs' state, as the opt-in's first record gives it.</summary>
        public const int KindInputsState = 2;
        public const int KindHeartbeat = 3;
        /// <summary>Edges were lost.</summary>
        public const int KindEdgesLost = 4;

        /// <summary>The user button.</summary>
        public const int ChannelButton = 0;
        /// <summary>The TTL input.</summary>
        public const int ChannelTtl = 1;
        public const int ChannelNone = 255;

        /// <summary>The device's clock's ticks in a second.</summary>
        public const int TicksPerSecond = 32768;

        /// <summary>The button is held after this record.</summary>
        public bool ButtonHeld => (State & 1) != 0;

        /// <summary>The TTL input is high after this record.</summary>
        public bool TtlHigh => (State & 2) != 0;

        internal static EventRecord FromValues(double[] v, string description) =>
            new EventRecord((int)v[0], (int)v[1], (int)v[2], (long)v[3], (int)v[4], (int)v[5], (int)v[6], description);
    }

    /// <summary>The event channel's status (C ABI 22).</summary>
    /// <param name="InputsEnabled">The inputs the configuration enables: bit 0 the button, bit 1 the TTL input.</param>
    /// <param name="Streaming">Records are sent to this link.</param>
    /// <param name="FileOpen">An event file is open.</param>
    /// <param name="FileError">The event file was stopped by an error.</param>
    /// <param name="TtlArmed">The TTL input is armed.</param>
    /// <param name="TtlThrottled">The TTL input was switched off after a flood.</param>
    /// <param name="State">Each input's state now: bit 0 the button held, bit 1 the TTL input high.</param>
    /// <param name="NextSequence">The link's next sequence number.</param>
    /// <param name="SessionDropped">The edges dropped this session.</param>
    /// <param name="LinkLost">The records the link lost.</param>
    /// <param name="Summary">The status in the library's words.</param>
    public sealed record EventChannelStatus(int InputsEnabled, bool Streaming, bool FileOpen, bool FileError, bool TtlArmed, bool TtlThrottled,
        int State, int NextSequence, int SessionDropped, int LinkLost, string Summary)
    {
        /// <summary>The event channel's status, as an <see cref="EventType.EventChannelStatus"/> event says; null for any other event.</summary>
        public static EventChannelStatus? Of(Event e) => e.Carried<EventChannelStatus>();

        internal static EventChannelStatus FromValues(double[] v, string summary) =>
            new EventChannelStatus((int)v[0], v[1] != 0, v[2] != 0, v[3] != 0, v[4] != 0, v[5] != 0, (int)v[6], (int)v[7], (int)v[8], (int)v[9], summary);
    }

    /// <summary>What an audio probe found (C ABI 22).</summary>
    /// <param name="Supported">Whether the firmware records audio; null if the probe could not finish (the link lost, the protocol failed).</param>
    public sealed record AudioSupport(bool? Supported, string Message)
    {
        /// <summary>Whether the firmware records audio, as an <see cref="EventType.AudioSupport"/> event says; null for any other event.</summary>
        public static AudioSupport? Of(Event e) => e.Carried<AudioSupport>();

        internal static AudioSupport FromValues(double[] v, string message) => new AudioSupport(v[0] < 0 ? (bool?)null : v[0] != 0, message);
    }

    /// <summary>The audio recorder's status (C ABI 22).</summary>
    /// <param name="Version">The payload's version (1).</param>
    /// <param name="Mode">The mode configured: 0 off, 1 the fingerprint, 2 the fingerprint and raw audio, 3 raw audio.</param>
    /// <param name="State">0 off, 1 starting, 2 recording, 3 stopped, 4 stopped by a fault.</param>
    /// <param name="Fault">The session's first fault: 0 none, 1 a file could not be made, 2 the microphone would not start, 3 a write
    /// failed, 4 the card fell behind and silence was written, 5 the fingerprint fell behind and skipped chunks.</param>
    /// <param name="Seconds">The seconds recorded.</param>
    /// <param name="SilenceSamples">The samples written as silence.</param>
    /// <param name="AdfSaturation">Those of the ADF errors that were saturation.</param>
    /// <param name="FingerprintChunksSkipped">Those of the fingerprint chunks that were skipped.</param>
    /// <param name="Summary">The status in the library's words.</param>
    public sealed record AudioStatus(int Version, int Mode, int State, int Fault, long Seconds, long SilenceSamples, long EscapeDrains, long WriteErrors,
        long AdfErrors, long AdfSaturation, long FingerprintChunks, long FingerprintChunksSkipped, string Summary)
    {
        /// <summary>The audio recorder's status, as an <see cref="EventType.AudioStatus"/> event says; null for any other event.</summary>
        public static AudioStatus? Of(Event e) => e.Carried<AudioStatus>();

        internal static AudioStatus FromValues(double[] v, string summary) =>
            new AudioStatus((int)v[0], (int)v[1], (int)v[2], (int)v[3], (long)v[4], (long)v[5], (long)v[6], (long)v[7], (long)v[8], (long)v[9], (long)v[10],
                (long)v[11], summary);
    }

    /// <summary>How a factory test ended, and the report the device printed.</summary>
    /// <param name="FailureMask">The Overall Result line's FAIL (0x...) mask, raw: bit n-1 for test n; 0 when it prints none.</param>
    /// <param name="Report">From its TEST START line to the end of its TEST END line, or as far as it came.</param>
    public sealed record FactoryTestResult(bool Complete, FactoryTestOutcome Outcome, int Suite, FactoryTestVerdict Verdict, long FailureMask, string Report)
    {
        /// <summary>How a factory test ended, and its report, as a <see cref="EventType.FactoryTestResult"/> event says; null for any other event.</summary>
        public static FactoryTestResult? Of(Event e) => e.Carried<FactoryTestResult>();

        internal static FactoryTestResult FromValues(double[] v, string report) =>
            new FactoryTestResult(v[0] != 0, (FactoryTestOutcome)(int)v[1], (int)v[2], (FactoryTestVerdict)(int)v[3], (long)v[4], report);
    }

    /// <summary>The SD card's commands: an SD result's command.</summary>
    public enum SdCommand
    {
        FreeSpace = 0xC8,
        ListDirectory = 0xCC,
        FileInfo = 0xC2,
        Delete = 0xCA,
        Download = 0xC4,
    }

    /// <summary>A file or directory on the card: a listing's entry, or a file's details.</summary>
    /// <param name="Name">Its name in a listing; its path for a file's details.</param>
    /// <param name="NameTruncated">It cannot be opened by its name: the card cut it at 64 characters, or it is a name no file on a host can have (.., a /, a \ or a : in it, and the like), which only a device that is not what it says sends.</param>
    /// <param name="ModifiedMs">When it was last written, ms since the Unix epoch (FAT time read as UTC); 0 for none.</param>
    public sealed record SdEntry(string Name, bool Directory, bool NameTruncated, long Size, long ModifiedMs)
    {
        internal static SdEntry FromValues(string name, double[] v) =>
            new SdEntry(name, v[0] != 0, v[1] != 0, (long)v[2], (long)v[3]);

        /// <summary>Its four values, as the C ABI gives them.</summary>
        public double[] Values => new[] { Directory ? 1.0 : 0.0, NameTruncated ? 1.0 : 0.0, Size, (double)ModifiedMs };
    }

    /// <summary>How an SD card call ended. One not complete is a result, not a failure: its message says why.</summary>
    /// <param name="Command">Its opcode (<see cref="SdCommand"/>).</param>
    /// <param name="Complete">The device did it: a one-shot answered OK, a download read to the end of its file.</param>
    /// <param name="Status">The device's status (0xF0 unavailable, 0xF1 busy, 0xF2 bad arguments, or the card's FatFs result), or how a download's last window ended (0 delivered, 1 end of file, 2 aborted, 3 card lost, 4 filesystem error, 6 denied, 7 not found); null if the device gave none.</param>
    /// <param name="Figures">The free and total KiB; a listing's start and 1 if more follow; a download's end (where to resume), windows, re-reads and start. Empty otherwise.</param>
    /// <param name="Entries">A listing's entries, or the file a file's details describe.</param>
    public sealed record SdResult(int Command, bool Complete, int? Status, IReadOnlyList<double> Figures, IReadOnlyList<SdEntry> Entries, string Message)
    {
        /// <summary>How an SD card call ended, as an <see cref="EventType.SdResult"/> event says; null for any other event.</summary>
        public static SdResult? Of(Event e) => e.Carried<SdResult>();

        internal static SdResult FromValues(double[] v, IReadOnlyList<SdEntry> entries, string message) =>
            new SdResult((int)v[1], v[0] != 0, v[2] < 0 ? (int?)null : (int)v[2], v.Skip(3).ToArray(), entries, message);

        /// <summary>Its values, as the C ABI gives them.</summary>
        public double[] Values =>
            new[] { Complete ? 1.0 : 0.0, Command, Status ?? -1.0 }.Concat(Figures).ToArray();
    }

    /// <summary>
    /// The platform that wrote a name record, as its flags give it (C ABI 47,
    /// SHIMMER_LOGANDSTREAM_NAME_PLATFORM_): recorded by the firmware that wrote the names, never enforced.
    /// </summary>
    public enum NamePlatform
    {
        /// <summary>Not recorded.</summary>
        Unknown = 0,
        /// <summary>A Shimmer3.</summary>
        Shimmer3 = 1,
        /// <summary>A Shimmer3R.</summary>
        Shimmer3R = 2,
        /// <summary>A Shimmer4 SDK board.</summary>
        Shimmer4Sdk = 3,
    }

    /// <summary>The device's four names, as the C ABI numbers them (SHIMMER_NAME_).</summary>
    public enum NameField
    {
        /// <summary>The Bluetooth Classic name's prefix.</summary>
        BtClassic = 0,
        /// <summary>The BLE name's prefix.</summary>
        Ble = 1,
        /// <summary>The USB product name's prefix.</summary>
        UsbProduct = 2,
        /// <summary>The USB manufacturer, as it is.</summary>
        UsbManufacturer = 3,
    }

    /// <summary>The four names, each a prefix the device completes with its MAC's last four hex digits but the manufacturer.</summary>
    public sealed record Names(string BtClassic, string Ble, string UsbProduct, string UsbManufacturer)
    {
        public string this[NameField field] => field switch
        {
            NameField.BtClassic => BtClassic,
            NameField.Ble => Ble,
            NameField.UsbProduct => UsbProduct,
            NameField.UsbManufacturer => UsbManufacturer,
            _ => throw new ArgumentOutOfRangeException(nameof(field)),
        };
    }

    /// <summary>The name record as last read: its names as far as they could be read, and whether the firmware takes it.</summary>
    public sealed record NameRecord(Names Names, bool Valid);

    /// <summary>How a names read or write ended.</summary>
    /// <param name="Command">0x69 for a read, 0x67 for a write.</param>
    /// <param name="Complete">A read answered; a write read back as written.</param>
    /// <param name="Valid">Whether the record read (or read back) is valid; null if none was read.</param>
    public sealed record NamesResult(int Command, bool Complete, bool? Valid, string Message)
    {
        /// <summary>How a names read or write ended, as a <see cref="EventType.NamesResult"/> event says; null for any other event.</summary>
        public static NamesResult? Of(Event e) => e.Carried<NamesResult>();

        internal static NamesResult FromValues(double[] v, string message) =>
            new NamesResult((int)v[1], v[0] != 0, v[2] < 0 ? (bool?)null : v[2] == 1, message);
    }

    /// <summary>Where a calibration was read (SHIMMER_CALIBRATION_FROM_).</summary>
    public enum CalibrationSource
    {
        /// <summary>Not read: the defaults.</summary>
        None = 0,
        /// <summary>An SD data file's header.</summary>
        SdHeader = 1,
        /// <summary>The configuration's calibration blocks.</summary>
        Configuration = 3,
        /// <summary>The calibration dump.</summary>
        Dump = 4,
    }

    /// <summary>An inertial sensor's calibration at one range, as <see cref="LogAndStreamProtocol.WriteCalibration"/> takes it.</summary>
    /// <param name="Alignment">Nine values, row by row.</param>
    public sealed record CalibrationValues(IReadOnlyList<double> Offset, IReadOnlyList<double> Sensitivity, IReadOnlyList<double> Alignment)
    {
        internal static CalibrationValues FromValues(double[] v, int at) =>
            new CalibrationValues(v.Skip(at).Take(3).ToArray(), v.Skip(at + 3).Take(3).ToArray(), v.Skip(at + 6).Take(9).ToArray());

        /// <summary>Its 15 values, in write_calibration's order.</summary>
        public double[] Values => Offset.Concat(Sensitivity).Concat(Alignment).ToArray();
    }

    /// <summary>One of the device's calibrations (<see cref="LogAndStreamProtocol.Calibrations"/>).</summary>
    /// <param name="SensorId">The calibration dump's sensor ID, as WriteCalibration takes it.</param>
    /// <param name="Sensor">As the configuration's sensors name it: "accel_ln", "gyro", ...</param>
    /// <param name="RangeLabel">As the configuration's range setting labels it: "+/- 250dps".</param>
    /// <param name="InForce">The device's own, each part where it gave it, else the default.</param>
    /// <param name="Own">All of the device's own is in force.</param>
    /// <param name="CalibratedAtMs">When it was calibrated, ms since the Unix epoch; 0 if undated.</param>
    public sealed record Calibration(int SensorId, int Range, string Sensor, string RangeLabel, CalibrationValues InForce, CalibrationValues Defaults, bool Own, CalibrationSource Source, double CalibratedAtMs)
    {
        /// <summary>Its 33 values, as the C ABI gives them.</summary>
        public double[] Values =>
            InForce.Values.Concat(Defaults.Values).Concat(new[] { Own ? 1.0 : 0.0, (double)(int)Source, CalibratedAtMs }).ToArray();
    }

    /// <summary>
    /// Something to tell a person about the device's calibrations (C ABI 30):
    /// <see cref="LogAndStreamProtocol.CalibrationWarnings"/>, <see cref="ShimmerSession.CalibrationWarnings"/>
    /// and <see cref="SdDataFile.CalibrationWarnings"/>. The calibration it is about stays in force, so
    /// decoded values are unchanged: a host shows it, once a connection, and the user recalibrates.
    /// </summary>
    /// <param name="Key">Stable, for a host to tell warnings apart: <see cref="StaleLowNoiseAccelDefault"/>.</param>
    /// <param name="Message">What to tell a person, in words.</param>
    public sealed record CalibrationWarning(string Key, string Message)
    {
        /// <summary>
        /// A Shimmer3 whose own low-noise accel calibration is the pre-2025 default record (offset
        /// 2253 and sensitivity 92 on every axis, with the Kionix alignment), which LogAndStream wrote
        /// before February 2025 and which reads about 17 % high, as the Java driver warns of it
        /// (SensorKionixAccel).
        /// </summary>
        public const string StaleLowNoiseAccelDefault = "stale_ln_accel_default";

        /// <summary>The warnings a count and two readers give: each one's key and message, in order.</summary>
        internal static IReadOnlyList<CalibrationWarning> Read(uint count, Func<uint, IntPtr> key, Func<uint, IntPtr> message)
        {
            if (count == 0) return Array.Empty<CalibrationWarning>();
            var warnings = new CalibrationWarning[count];
            for (uint i = 0; i < count; i++)
                warnings[i] = new CalibrationWarning(Utf8.Read(key(i)) ?? "", Utf8.Read(message(i)) ?? "");
            return warnings;
        }

        /// <inheritdoc/>
        public override string ToString() => Message;
    }

    /// <summary>What the handshake read of the device: its hardware, firmware and expansion board.</summary>
    /// <param name="HardwareVersion">The Java driver's HW_ID: 3 Shimmer3, 10 Shimmer3R.</param>
    /// <param name="FirmwareIdentifier">The Java driver's FW_ID: 3 LogAndStream.</param>
    /// <param name="ExpansionBoardId">The board's SR number, e.g. 48 for SR48-8-1.</param>
    public sealed record DeviceIdentity(int HardwareVersion, int FirmwareIdentifier, int FirmwareMajor, int FirmwareMinor, int FirmwareInternal, int ExpansionBoardId, int ExpansionBoardRevision, int ExpansionBoardSpecial)
    {
        public override string ToString() =>
            $"hardware {HardwareVersion}, firmware {FirmwareIdentifier} v{FirmwareMajor}.{FirmwareMinor:D2}.{FirmwareInternal:D3}, " +
            $"expansion board SR{ExpansionBoardId}-{ExpansionBoardRevision}-{ExpansionBoardSpecial}";
    }

    /// <summary>Where a stream's RealTime values come from (C ABI 32): <see cref="Timeline.Source"/>.</summary>
    public enum TimelineSource
    {
        /// <summary>
        /// The first packet's arrival on the host's clock, as System_Timestamp_Plot: no clock read since
        /// the clock was last set, or a status saying the clock was never set.
        /// </summary>
        Host = 1,
        /// <summary>
        /// A Shimmer3: its clock is the packet counter plus an offset the firmware never sends over
        /// Bluetooth, so the offset is taken from a clock read's midpoint against the arrival of the
        /// packet with the least delay in the stream's first 500 ms, its samples held until then,
        /// half the read's round trip its uncertainty.
        /// </summary>
        Estimated = 2,
        /// <summary>
        /// A Shimmer3R: its packet timestamp is the low 24 bits of the clock a read returns, so the
        /// first packet is placed exactly.
        /// </summary>
        Exact = 3,
    }

    /// <summary>
    /// How a stream's RealTime values were placed on the device's clock (C ABI 32), as
    /// log-and-stream-common's docs/SHIMMER3_TIMEKEEPING.md §7.1 places a stream on an absolute
    /// timeline: <see cref="LogAndStreamProtocol.Timeline"/> and <see cref="ShimmerSession.Timeline"/>.
    /// Samples are spaced by the device's counter whatever the source.
    /// </summary>
    /// <param name="FirstSampleMs">The stream's first sample, in ms since the Unix epoch on the device's clock.</param>
    /// <param name="UncertaintyMs">How far that may be off, in ms: 0 exact, half the clock read's round trip estimated, NaN the host's.</param>
    /// <param name="RecoveredWraps">The counter's wraps that a gap in the stream hid and the host's clock showed, added back.</param>
    /// <param name="WrapMarginMs">Exact only: how far, in ms, the host's estimate was from where another wrap's value would have
    /// been nearer (the anchor holds while it is above 0); NaN otherwise.</param>
    /// <param name="SkewMs">The device's clock minus the host's, in ms, from the clock read that anchored the stream: the value
    /// read against the host's clock at the read's midpoint, give or take half its round trip. Above 0 when the device is
    /// ahead; NaN the host's (C ABI 37).</param>
    public sealed record Timeline(TimelineSource Source, double FirstSampleMs, double UncertaintyMs, int RecoveredWraps, double WrapMarginMs,
        double SkewMs)
    {
        /// <summary>Its 6 values, as the C ABI gives them.</summary>
        public double[] Values => new[] { (double)(int)Source, FirstSampleMs, UncertaintyMs, RecoveredWraps, WrapMarginMs, SkewMs };
    }
}
