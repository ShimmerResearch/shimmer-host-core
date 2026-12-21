using System;
using System.Collections.Generic;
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
        /// <summary>The data-rate test so far, every 250 ms; see <see cref="LogAndStream.DataRate.Of(Event)"/>.</summary>
        DataRateProgress = Abi.EventDataRateProgress,
        /// <summary>How the data-rate test ended; see <see cref="LogAndStream.DataRate.Of(Event)"/>.</summary>
        DataRateResult = Abi.EventDataRateResult,
        /// <summary>How a configuration write ended: values complete and the sampling rate afterwards.</summary>
        ConfigurationResult = Abi.EventConfigurationResult,
        /// <summary>The battery; see <see cref="Event.Battery"/>.</summary>
        Battery = Abi.EventBattery,
        /// <summary>The device's status; see <see cref="LogAndStream.DeviceStatus.Of(Event)"/>.</summary>
        Status = Abi.EventStatus,
        /// <summary>The device's clock; see <see cref="Event.RealTimeClockMs"/>.</summary>
        RealTimeClock = Abi.EventRealTimeClock,
        /// <summary>How a logging start or stop ended: values complete, and 1 for a start.</summary>
        LoggingResult = Abi.EventLoggingResult,
        /// <summary>How a factory test ended; see <see cref="LogAndStream.FactoryTestResult.Of(Event)"/>.</summary>
        FactoryTestResult = Abi.EventFactoryTestResult,
        /// <summary>
        /// The factory test's report as it comes (C ABI 27): <see cref="Event.Message"/> is the next
        /// part the protocol collected. Joined in order, the parts are the FactoryTestResult's report,
        /// which follows them.
        /// </summary>
        FactoryTestReportText = Abi.EventFactoryTestReportText,
        /// <summary>How a command ended: values complete and the opcode; the message the module's version for a version read.</summary>
        CommandResult = Abi.EventCommandResult,
        /// <summary>How an SD card call ended; see <see cref="LogAndStream.SdResult.Of(Event)"/>.</summary>
        SdResult = Abi.EventSdResult,
        /// <summary>A download's verified bytes: <see cref="Event.SdOffset"/> and <see cref="Event.Packet"/>.</summary>
        SdData = Abi.EventSdData,
        /// <summary>How a names read or write ended; see <see cref="LogAndStream.NamesResult.Of(Event)"/>.</summary>
        NamesResult = Abi.EventNamesResult,
        /// <summary>A dock's: bytes of the expansion board's memory, <see cref="Event.MemoryOffset"/> and <see cref="Event.Packet"/>.</summary>
        ExpansionBoardMemory = Abi.EventExpansionBoardMemory,
        /// <summary>How a dock's request ended; see <see cref="LogAndStream.DockResult.Of(Event)"/>.</summary>
        DockResult = Abi.EventDockResult,
        /// <summary>
        /// A dock's (C ABI 48): the docked unit's calibration flags and change count, and its calibration
        /// image in RAM (<see cref="Event.Packet"/>, empty for the flags alone); see
        /// <see cref="LogAndStream.DockCalibrationDump.Of(Event)"/>.
        /// </summary>
        CalibrationDump = Abi.EventCalibrationDump,
        /// <summary>A base's: which slots hold a Shimmer; see <see cref="Event.Occupancy"/>.</summary>
        Occupancy = Abi.EventOccupancy,
        /// <summary>A base's: the slot routed to the Shimmer's UART, or none; see <see cref="SmartDock.ActiveSlot.Of(Event)"/>.</summary>
        ActiveSlot = Abi.EventActiveSlot,
        /// <summary>A base's: it restarted, and routes no slot.</summary>
        SmartDockRestarted = Abi.EventSmartDockRestarted,
        /// <summary>How a base's request ended; see <see cref="SmartDock.SmartDockResult.Of(Event)"/>.</summary>
        SmartDockResult = Abi.EventSmartDockResult,
        /// <summary>How an event channel probe, opt-in or opt-out ended; see <see cref="LogAndStream.EventStreamResult.Of(Event)"/>.</summary>
        EventStreamResult = Abi.EventEventStreamResult,
        /// <summary>One event channel record, a button or TTL edge among them; see <see cref="LogAndStream.EventRecord.Of(Event)"/>.</summary>
        EventRecord = Abi.EventEventRecord,
        /// <summary>The event channel's status; see <see cref="LogAndStream.EventChannelStatus.Of(Event)"/>.</summary>
        EventChannelStatus = Abi.EventEventChannelStatus,
        /// <summary>Whether the firmware records audio; see <see cref="LogAndStream.AudioSupport.Of(Event)"/>.</summary>
        AudioSupport = Abi.EventAudioSupport,
        /// <summary>The audio recorder's status; see <see cref="LogAndStream.AudioStatus.Of(Event)"/>.</summary>
        AudioStatus = Abi.EventAudioStatus,
        /// <summary>A Span's radio settings, from its Connect, ReadSettings and WriteSettings; see <see cref="NeuroLynq.SpanSettings.Of(Event)"/>.</summary>
        SpanSettings = Abi.EventSpanSettings,
        /// <summary>The energy a Span measured on each MHz from 2400 (<see cref="NeuroLynq.SpanProtocol.SpectrumScan"/>); see <see cref="Event.Spectrum"/>.</summary>
        Spectrum = Abi.EventSpectrum,
        /// <summary>A node's reading (RSP_DATA), as the Span received it; see <see cref="NeuroLynq.RadioFrame.Of(Event)"/> and <see cref="NeuroLynq.NodeData.Of(Event)"/>.</summary>
        NodeData = Abi.EventNodeData,
        /// <summary>A node's status (RSP_STATUS), as the Span received it; see <see cref="NeuroLynq.RadioFrame.Of(Event)"/> and <see cref="NeuroLynq.NodeStatus.Of(Event)"/>.</summary>
        NodeStatus = Abi.EventNodeStatus,
        /// <summary>Any other radio frame addressed to the Span; see <see cref="NeuroLynq.RadioFrame.Of(Event)"/>.</summary>
        RadioFrame = Abi.EventRadioFrame,
        /// <summary>The Span restarted, and holds the settings it stored.</summary>
        PowerOnReset = Abi.EventPowerOnReset,
        /// <summary>How a Span's request ended; see <see cref="NeuroLynq.SpanResult.Of(Event)"/>.</summary>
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

    /// <summary>The battery, as the Java driver reads GET_VBATT's reply.</summary>
    /// <param name="Percent">The charge; -1 if the reading is not a battery's.</param>
    /// <param name="ChargerStatus">0xC0 suspended, 0x40 fully charged, 0x80 charging, 0x00 bad battery.</param>
    public sealed record Battery(double Volts, double Percent, int ChargerStatus)
    {
        internal static Battery FromValues(double[] v) => new Battery(v[0], v[1], (int)v[2]);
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

    /// <summary>
    /// One event. <see cref="Type"/> says which of the other properties it has; the rest are null. A
    /// family's own values, such as a status, a dock's result or a node's reading, are read through
    /// their type's <c>Of(Event)</c>: <c>DeviceStatus.Of(e)</c>.
    /// </summary>
    public sealed class Event
    {
        internal Event(EventType type) { Type = type; }

        public EventType Type { get; }

        /// <summary>StateChanged's new state.</summary>
        public State? State { get; internal set; }

        /// <summary>
        /// The text of Initialised, Error, Discarded, LinkLost, DataRateResult, ConfigurationResult,
        /// LoggingResult, CommandResult, SdResult, NamesResult, DockResult, SmartDockResult, SpanResult,
        /// EventStreamResult and AudioSupport; Battery's, Status's, EventChannelStatus's and AudioStatus's
        /// summary; what an EventRecord is, in words; FactoryTestResult's report.
        /// </summary>
        public string? Message { get; internal set; }

        /// <summary>
        /// A Sample's values, one per channel in the order of the channels; every other event's values
        /// as the C ABI gives them.
        /// </summary>
        public IReadOnlyList<double>? Values { get; internal set; }

        /// <summary>A Sample's data packet as received (or its record as an SD data file holds it); SdData's, ExpansionBoardMemory's and CalibrationDump's bytes.</summary>
        public byte[]? Packet { get; internal set; }

        public Battery? Battery { get; internal set; }

        /// <summary>RealTimeClock's: the device's clock, ms since the Unix epoch, as the Java driver reads it.</summary>
        public long? RealTimeClockMs { get; internal set; }

        /// <summary>SdData's: where its bytes go in the file.</summary>
        public long? SdOffset { get; internal set; }

        /// <summary>ExpansionBoardMemory's: where its bytes are in the memory, as a host offset.</summary>
        public long? MemoryOffset { get; internal set; }

        /// <summary>Occupancy's: whether each slot holds a Shimmer, slot 1 first.</summary>
        public bool[]? Occupancy { get; internal set; }

        /// <summary>Spectrum's: the energy on each MHz from 2400, in dBm, 86 points; null for a point the Span could not measure.</summary>
        public IReadOnlyList<double?>? Spectrum { get; internal set; }

        /// <summary>
        /// The family values it carries, each read through its own type: <c>DeviceStatus.Of(e)</c>
        /// in ShimmerResearch.HostCore.LogAndStream, <c>SmartDockResult.Of(e)</c> in .SmartDock,
        /// <c>NodeData.Of(e)</c> in .NeuroLynq, and so on. Null until it carries one.
        /// </summary>
        private object[]? _carried;

        /// <summary>Carries <paramref name="value"/>, unless it is null, for its type's <c>Of(Event)</c>.</summary>
        internal Event With(object? value)
        {
            if (value == null) return this;
            if (_carried == null) _carried = new[] { value };
            else
            {
                Array.Resize(ref _carried, _carried.Length + 1);
                _carried[_carried.Length - 1] = value;
            }
            return this;
        }

        /// <summary>The value of type <typeparamref name="T"/> it carries; null if it carries none.</summary>
        internal T? Carried<T>() where T : class
        {
            if (_carried != null)
                foreach (var value in _carried)
                    if (value is T found) return found;
            return null;
        }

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
