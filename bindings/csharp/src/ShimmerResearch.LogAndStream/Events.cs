using System;
using System.Collections.Generic;
using System.Linq;
using ShimmerResearch.LogAndStream.Interop;

namespace ShimmerResearch.LogAndStream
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
    public sealed record DeviceStatus(bool Docked, bool Sensing, bool RtcSet, bool SdLogging, bool Streaming, bool SdPresent, bool SdError, bool RedLedOn, bool? UsbPluggedIn)
    {
        internal static DeviceStatus FromValues(double[] v) =>
            new DeviceStatus(v[0] != 0, v[1] != 0, v[2] != 0, v[3] != 0, v[4] != 0, v[5] != 0, v[6] != 0, v[7] != 0,
                v[8] < 0 ? (bool?)null : v[8] != 0);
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
    /// <param name="NameTruncated">Its name was longer than 64 characters and was cut: it cannot be opened by it.</param>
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
        /// LoggingResult, CommandResult, SdResult, NamesResult, DockResult and BaseResult; Battery's and Status's
        /// summary; FactoryTestResult's report.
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
