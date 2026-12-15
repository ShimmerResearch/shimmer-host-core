using System;
using System.Collections.Generic;
using ShimmerResearch.HostCore.Interop;
using ShimmerResearch.HostCore.LogAndStream;
using ShimmerResearch.HostCore.NeuroLynq;
using ShimmerResearch.HostCore.SmartDock;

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
