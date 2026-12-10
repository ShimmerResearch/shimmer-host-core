using System;
using System.Collections.Generic;
using System.Linq;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore
{
    /// <summary>The protocol's states, as the C ABI numbers them (SHIMMER_STATE_).</summary>
    public enum State
    {
        Disconnected = 0,
        /// <summary>The handshake is in progress.</summary>
        Connecting = 1,
        /// <summary>Configured, not streaming.</summary>
        Ready = 2,
        Starting = 3,
        Streaming = 4,
        Stopping = 5,
        Failed = 6,
        /// <summary>The data-rate test is running.</summary>
        Testing = 7,
        /// <summary>A configuration is being written and read back.</summary>
        Configuring = 8,
        /// <summary>The factory test is running.</summary>
        FactoryTesting = 9,
        /// <summary>An SD file is downloading.</summary>
        Transferring = 10,
    }

    /// <summary>What an event is, as the C ABI numbers them (SHIMMER_EVENT_).</summary>
    public enum EventType
    {
        /// <summary>The state changed; see <see cref="Event.State"/>.</summary>
        StateChanged = Abi.EventStateChanged,
        /// <summary>The handshake finished, or an SD data file's header was read: the channels are known from now on.</summary>
        Initialised = Abi.EventInitialised,
        /// <summary>One decoded data packet, or SD data file record; see <see cref="Event.Values"/> and <see cref="Event.Packet"/>.</summary>
        Sample = Abi.EventSample,
        /// <summary>The protocol failed, for instance a command timed out; see <see cref="Event.Message"/>.</summary>
        Error = Abi.EventError,
        /// <summary>Bytes were dropped, or something was ignored, for information.</summary>
        Discarded = Abi.EventDiscarded,
        /// <summary>The host reported the link lost; the message is the reason it gave.</summary>
        LinkLost = Abi.EventLinkLost,
        /// <summary>The data-rate test so far, every 250 ms; see <see cref="Event.DataRate"/>.</summary>
        DataRateProgress = Abi.EventDataRateProgress,
        /// <summary>How the data-rate test ended; see <see cref="Event.DataRate"/>.</summary>
        DataRateResult = Abi.EventDataRateResult,
        /// <summary>How a configuration write ended: values complete and the sampling rate afterwards.</summary>
        ConfigurationResult = Abi.EventConfigurationResult,
        /// <summary>The battery; see <see cref="Event.Battery"/>.</summary>
        Battery = Abi.EventBattery,
        /// <summary>The device's status; see <see cref="Event.Status"/>.</summary>
        Status = Abi.EventStatus,
        /// <summary>The device's clock; see <see cref="Event.RealTimeClockMs"/>.</summary>
        RealTimeClock = Abi.EventRealTimeClock,
        /// <summary>How a logging start or stop ended: values complete, and 1 for a start.</summary>
        LoggingResult = Abi.EventLoggingResult,
        /// <summary>How a factory test ended; see <see cref="Event.FactoryTest"/>.</summary>
        FactoryTestResult = Abi.EventFactoryTestResult,
        /// <summary>
        /// The factory test's report as it comes (C ABI 27): <see cref="Event.Message"/> is the next
        /// part the protocol collected. Joined in order, the parts are the FactoryTestResult's report,
        /// which follows them.
        /// </summary>
        FactoryTestReportText = Abi.EventFactoryTestReportText,
        /// <summary>How a command ended: values complete and the opcode; the message the module's version for a version read.</summary>
        CommandResult = Abi.EventCommandResult,
        /// <summary>How an SD card call ended; see <see cref="Event.Sd"/>.</summary>
        SdResult = Abi.EventSdResult,
        /// <summary>A download's verified bytes: <see cref="Event.SdOffset"/> and <see cref="Event.Packet"/>.</summary>
        SdData = Abi.EventSdData,
        /// <summary>How a names read or write ended; see <see cref="Event.Names"/>.</summary>
        NamesResult = Abi.EventNamesResult,
        /// <summary>A dock's: bytes of the expansion board's memory, <see cref="Event.MemoryOffset"/> and <see cref="Event.Packet"/>.</summary>
        ExpansionBoardMemory = Abi.EventExpansionBoardMemory,
        /// <summary>How a dock's request ended; see <see cref="Event.Dock"/>.</summary>
        DockResult = Abi.EventDockResult,
        /// <summary>A base's: which slots hold a Shimmer; see <see cref="Event.Occupancy"/>.</summary>
        Occupancy = Abi.EventOccupancy,
        /// <summary>A base's: the slot routed to the Shimmer's UART, or none; see <see cref="Event.ActiveSlot"/>.</summary>
        ActiveSlot = Abi.EventActiveSlot,
        /// <summary>A base's: it restarted, and routes no slot.</summary>
        BaseRestarted = Abi.EventBaseRestarted,
        /// <summary>How a base's request ended; see <see cref="Event.Base"/>.</summary>
        BaseResult = Abi.EventBaseResult,
        /// <summary>How an event channel probe, opt-in or opt-out ended; see <see cref="Event.EventStream"/>.</summary>
        EventStreamResult = Abi.EventEventStreamResult,
        /// <summary>One event channel record, a button or TTL edge among them; see <see cref="Event.EventRecord"/>.</summary>
        EventRecord = Abi.EventEventRecord,
        /// <summary>The event channel's status; see <see cref="Event.EventChannelStatus"/>.</summary>
        EventChannelStatus = Abi.EventEventChannelStatus,
        /// <summary>Whether the firmware records audio; see <see cref="Event.AudioSupport"/>.</summary>
        AudioSupport = Abi.EventAudioSupport,
        /// <summary>The audio recorder's status; see <see cref="Event.AudioStatus"/>.</summary>
        AudioStatus = Abi.EventAudioStatus,
        /// <summary>A Span's radio settings, from its Connect, ReadSettings and WriteSettings; see <see cref="Event.SpanSettings"/>.</summary>
        SpanSettings = Abi.EventSpanSettings,
        /// <summary>The energy a Span measured on each MHz from 2400 (<see cref="SpanProtocol.SpectrumScan"/>); see <see cref="Event.Spectrum"/>.</summary>
        Spectrum = Abi.EventSpectrum,
        /// <summary>A node's reading (RSP_DATA), as the Span received it; see <see cref="Event.Frame"/> and <see cref="Event.NodeData"/>.</summary>
        NodeData = Abi.EventNodeData,
        /// <summary>A node's status (RSP_STATUS), as the Span received it; see <see cref="Event.Frame"/> and <see cref="Event.NodeStatus"/>.</summary>
        NodeStatus = Abi.EventNodeStatus,
        /// <summary>Any other radio frame addressed to the Span; see <see cref="Event.Frame"/>.</summary>
        RadioFrame = Abi.EventRadioFrame,
        /// <summary>The Span restarted, and holds the settings it stored.</summary>
        PowerOnReset = Abi.EventPowerOnReset,
        /// <summary>How a Span's request ended; see <see cref="Event.Span"/>.</summary>
        SpanResult = Abi.EventSpanResult,
    }

    /// <summary>A channel's format.</summary>
    public enum Format
    {
        /// <summary>Calibrated: the Java driver's CAL.</summary>
        Calibrated = 0,
        /// <summary>As the device sent it: the Java driver's UNCAL.</summary>
        Raw = 1,
    }

    /// <summary>
    /// One column of every sample: a channel in one format, with its units. Names, units and order
    /// are the Java driver's: each channel calibrated, then raw.
    /// </summary>
    public sealed record Channel(string Name, Format Format, string Units);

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
        internal static DataRate FromValues(double[] v) =>
            new DataRate((long)v[0], (long)v[1], v[2], (long)v[3], (long)v[4], (long)v[5], v[6] != 0);
    }

    /// <summary>The battery, as the Java driver reads GET_VBATT's reply.</summary>
    /// <param name="Percent">The charge; -1 if the reading is not a battery's.</param>
    /// <param name="ChargerStatus">0xC0 suspended, 0x40 fully charged, 0x80 charging, 0x00 bad battery.</param>
    public sealed record Battery(double Volts, double Percent, int ChargerStatus)
    {
        internal static Battery FromValues(double[] v) => new Battery(v[0], v[1], (int)v[2]);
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
        internal static EventChannelStatus FromValues(double[] v, string summary) =>
            new EventChannelStatus((int)v[0], v[1] != 0, v[2] != 0, v[3] != 0, v[4] != 0, v[5] != 0, (int)v[6], (int)v[7], (int)v[8], (int)v[9], summary);
    }

    /// <summary>What an audio probe found (C ABI 22).</summary>
    /// <param name="Supported">Whether the firmware records audio; null if the probe could not finish (the link lost, the protocol failed).</param>
    public sealed record AudioSupport(bool? Supported, string Message)
    {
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
        internal static AudioStatus FromValues(double[] v, string summary) =>
            new AudioStatus((int)v[0], (int)v[1], (int)v[2], (int)v[3], (long)v[4], (long)v[5], (long)v[6], (long)v[7], (long)v[8], (long)v[9], (long)v[10],
                (long)v[11], summary);
    }

    /// <summary>How a factory test ended.</summary>
    public enum FactoryTestOutcome
    {
        /// <summary>The report's TEST END line came.</summary>
        Complete = 0,
        /// <summary>A NACK: the device does not run it while it is sensing.</summary>
        Refused = 1,
        /// <summary>No ACK within 2 s.</summary>
        Unanswered = 2,
        /// <summary>The report did not finish in time, or the protocol failed first.</summary>
        Incomplete = 3,
        LinkLost = 4,
    }

    /// <summary>The report's Overall Result line.</summary>
    public enum FactoryTestVerdict
    {
        /// <summary>No such line: the LED suites print none, nor does a report cut short.</summary>
        None = 0,
        Pass = 1,
        Fail = 2,
    }

    /// <summary>How a factory test ended, and the report the device printed.</summary>
    /// <param name="FailureMask">The Overall Result line's FAIL (0x...) mask, raw: bit n-1 for test n; 0 when it prints none.</param>
    /// <param name="Report">From its TEST START line to the end of its TEST END line, or as far as it came.</param>
    public sealed record FactoryTestResult(bool Complete, FactoryTestOutcome Outcome, int Suite, FactoryTestVerdict Verdict, long FailureMask, string Report)
    {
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
        internal static SdResult FromValues(double[] v, IReadOnlyList<SdEntry> entries, string message) =>
            new SdResult((int)v[1], v[0] != 0, v[2] < 0 ? (int?)null : (int)v[2], v.Skip(3).ToArray(), entries, message);

        /// <summary>Its values, as the C ABI gives them.</summary>
        public double[] Values =>
            new[] { Complete ? 1.0 : 0.0, Command, Status ?? -1.0 }.Concat(Figures).ToArray();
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

    /// <summary>
    /// One event. <see cref="Type"/> says which of the other properties it has; the rest are null.
    /// </summary>
    public sealed class Event
    {
        internal Event(EventType type) { Type = type; }

        public EventType Type { get; }

        /// <summary>StateChanged's new state.</summary>
        public State? State { get; internal set; }

        /// <summary>
        /// The text of Initialised, Error, Discarded, LinkLost, DataRateResult, ConfigurationResult,
        /// LoggingResult, CommandResult, SdResult, NamesResult, DockResult, BaseResult, SpanResult,
        /// EventStreamResult and AudioSupport; Battery's, Status's, EventChannelStatus's and AudioStatus's
        /// summary; what an EventRecord is, in words; FactoryTestResult's report.
        /// </summary>
        public string? Message { get; internal set; }

        /// <summary>
        /// A Sample's values, one per channel in the order of the channels; every other event's values
        /// as the C ABI gives them.
        /// </summary>
        public IReadOnlyList<double>? Values { get; internal set; }

        /// <summary>A Sample's data packet as received (or its record as an SD data file holds it); SdData's and ExpansionBoardMemory's bytes.</summary>
        public byte[]? Packet { get; internal set; }

        public DataRate? DataRate { get; internal set; }
        public Battery? Battery { get; internal set; }
        public DeviceStatus? Status { get; internal set; }

        /// <summary>RealTimeClock's: the device's clock, ms since the Unix epoch, as the Java driver reads it.</summary>
        public long? RealTimeClockMs { get; internal set; }

        public FactoryTestResult? FactoryTest { get; internal set; }
        public SdResult? Sd { get; internal set; }

        /// <summary>SdData's: where its bytes go in the file.</summary>
        public long? SdOffset { get; internal set; }

        public NamesResult? Names { get; internal set; }

        /// <summary>ExpansionBoardMemory's: where its bytes are in the memory, as a host offset.</summary>
        public long? MemoryOffset { get; internal set; }

        public DockResult? Dock { get; internal set; }

        /// <summary>Occupancy's: whether each slot holds a Shimmer, slot 1 first.</summary>
        public bool[]? Occupancy { get; internal set; }

        /// <summary>ActiveSlot's: the slot routed; null for none (and for other events).</summary>
        public ActiveSlot? ActiveSlot { get; internal set; }

        public BaseResult? Base { get; internal set; }

        /// <summary>EventStreamResult's: how an event channel probe, opt-in or opt-out ended.</summary>
        public EventStreamResult? EventStream { get; internal set; }

        public EventRecord? EventRecord { get; internal set; }
        public EventChannelStatus? EventChannelStatus { get; internal set; }
        public AudioSupport? AudioSupport { get; internal set; }
        public AudioStatus? AudioStatus { get; internal set; }

        /// <summary>SpanSettings's: the Span's radio settings, as read.</summary>
        public SpanSettings? SpanSettings { get; internal set; }

        /// <summary>Spectrum's: the energy on each MHz from 2400, in dBm, 86 points; null for a point the Span could not measure.</summary>
        public IReadOnlyList<double?>? Spectrum { get; internal set; }

        /// <summary>The radio frame of NodeData, NodeStatus and RadioFrame, as the Span received it.</summary>
        public RadioFrame? Frame { get; internal set; }

        /// <summary>NodeData's: the node's reading.</summary>
        public NodeData? NodeData { get; internal set; }

        /// <summary>NodeStatus's: the node's status.</summary>
        public NodeStatus? NodeStatus { get; internal set; }

        /// <summary>SpanResult's: how a <see cref="SpanProtocol"/> request ended.</summary>
        public SpanResult? Span { get; internal set; }

        public override string ToString() => Message == null ? Type.ToString() : $"{Type}: {Message}";
    }

    /// <summary>
    /// What one call produced: the bytes to write to the device, one entry per write, and the events
    /// to deliver, both in order.
    /// </summary>
    public sealed class Output
    {
        internal Output(IReadOnlyList<byte[]> writes, IReadOnlyList<Event> events) { Writes = writes; Events = events; }

        internal static readonly Output Empty = new Output(Array.Empty<byte[]>(), Array.Empty<Event>());

        /// <summary>Each to be sent to the device as one write, in order.</summary>
        public IReadOnlyList<byte[]> Writes { get; }

        public IReadOnlyList<Event> Events { get; }
    }
}
