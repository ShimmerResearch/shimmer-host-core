using System;
using System.Collections.Generic;
using System.Linq;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore.NeuroLynq
{
    /// <summary>What a <see cref="SpanProtocol"/> request asked, as the C ABI numbers them (SHIMMER_NEUROLYNQ_SPAN_REQUEST_).</summary>
    public enum SpanRequest
    {
        ReadSettings = Abi.SpanRequestReadSettings,
        WriteSettings = Abi.SpanRequestWriteSettings,
        SpectrumScan = Abi.SpanRequestSpectrumScan,
        Send = Abi.SpanRequestSend,
        RequestData = Abi.SpanRequestRequestData,
        RequestStatus = Abi.SpanRequestRequestStatus,
        StartRecording = Abi.SpanRequestStartRecording,
        StopRecording = Abi.SpanRequestStopRecording,
        StopAll = Abi.SpanRequestStopAll,
        TestCommand = Abi.SpanRequestTestCommand,
        Sync = Abi.SpanRequestSync,
    }

    /// <summary>How a <see cref="SpanProtocol"/> request ended, as the C ABI numbers them (SHIMMER_NEUROLYNQ_SPAN_); 0 to 7 are a <see cref="LogAndStream.DockOutcome"/>'s.</summary>
    public enum SpanOutcome
    {
        Complete = Abi.SpanComplete,
        /// <summary>The Span answered BAD_CMD to the last try: it does not take that component and property.</summary>
        BadCommand = Abi.SpanBadCommand,
        /// <summary>The Span answered BAD_ARG to the last try.</summary>
        BadArgument = Abi.SpanBadArgument,
        /// <summary>The Span answered BAD_CRC to the last try.</summary>
        BadCrc = Abi.SpanBadCrc,
        /// <summary>No reply to the last try within 2000 ms, or no answer from the node within 2000 ms.</summary>
        Unanswered = Abi.SpanUnanswered,
        /// <summary>Not used: a damaged frame ends no request.</summary>
        DamagedReply = Abi.SpanDamagedReply,
        /// <summary>A reply that does not hold what its property holds.</summary>
        MalformedReply = Abi.SpanMalformedReply,
        /// <summary>The link was lost, or the protocol failed, first.</summary>
        Unfinished = Abi.SpanUnfinished,
        /// <summary>Called before Ready, or with an argument the Span or the nodes do not take: nothing was sent.</summary>
        NotSent = Abi.SpanNotSent,
        /// <summary>A settings write the Span acknowledged and read back otherwise.</summary>
        NotApplied = Abi.SpanNotApplied,
    }

    /// <summary>A test command's sub-command (<see cref="SpanProtocol.TestCommand"/>), as the node's firmware numbers them (FW_TEST_COMMANDS).</summary>
    public enum SpanTest
    {
        /// <summary>Start the SD card and LED test.</summary>
        SdAndLed = 1,
        /// <summary>Stop the SD card test.</summary>
        Stop = 2,
        /// <summary>The LED test.</summary>
        Leds = 3,
        /// <summary>Reset the heart rate algorithm.</summary>
        HeartRateReset = 4,
        /// <summary>Set the red LED from the byte after it: bit 0 its state, and bit 1 with bit 0 forces it on.</summary>
        SetLed = 5,
    }

    /// <summary>
    /// How a <see cref="SpanProtocol"/> request ended: each request ends with exactly one, in the order
    /// the calls were made. One not complete is a result, not a failure.
    /// </summary>
    /// <param name="Message">What was done, or why not.</param>
    public sealed record SpanResult(SpanRequest Request, SpanOutcome Outcome, string Message)
    {
        /// <summary>How a <see cref="SpanProtocol"/> request ended, as a <see cref="EventType.SpanResult"/> event says; null for any other event.</summary>
        public static SpanResult? Of(Event e) => e.Carried<SpanResult>();

        public bool Complete => Outcome == SpanOutcome.Complete;

        /// <summary>The request and the outcome, as the C ABI gives them.</summary>
        public double[] Values => new[] { (double)(int)Request, (int)Outcome };

        internal static SpanResult FromValues(double[] v, string message) =>
            new SpanResult((SpanRequest)(int)v[0], (SpanOutcome)(int)v[1], message);
    }

    /// <summary>A Span's radio settings, as it stores them.</summary>
    /// <param name="Channel">The 802.15.4 channel, 11 to 26.</param>
    /// <param name="Group">The group: the PAN identifier its nodes share.</param>
    /// <param name="Address">Its own address: 0 for a Span.</param>
    /// <param name="WindowTicks">The window each node's slot lasts, in ticks of 32768 Hz.</param>
    public sealed record SpanSettings(int Channel, int Group, int Address, int WindowTicks)
    {
        /// <summary>The Span's radio settings, as a <see cref="EventType.SpanSettings"/> event says; null for any other event.</summary>
        public static SpanSettings? Of(Event e) => e.Carried<SpanSettings>();

        internal static SpanSettings FromValues(IReadOnlyList<double> v) =>
            new SpanSettings((int)v[0], (int)v[1], (int)v[2], (int)v[3]);
    }

    /// <summary>A Span's version, as it answers READ VER: hardware 7 and firmware identifier 11 for a Span.</summary>
    public sealed record SpanVersion(int Hardware, int FirmwareIdentifier, int Major, int Minor, int Internal)
    {
        /// <summary>The firmware's version, e.g. "2.1.0".</summary>
        public string FirmwareText => $"{Major}.{Minor}.{Internal}";
    }

    /// <summary>A radio frame addressed to the Span, as it received it.</summary>
    /// <param name="Am">The radio payload's first byte, its AM id: what it is (GET_DATA 0x9A to UART_COMMAND 0xA1).</param>
    /// <param name="RssiRaw">The received signal strength as the Span's radio gives it, signed.</param>
    /// <param name="RssiDbm">The same in dBm: the raw value less 45, as the Java Span driver reads it (AmCommandDetails).</param>
    /// <param name="MonotonicMs">When the read that ended the frame was passed to <see cref="SpanProtocol.Receive"/>, on the monotonic clock.</param>
    /// <param name="WallMs">The same, on the wall clock.</param>
    /// <param name="Payload">The radio payload after its AM id; empty if there is none.</param>
    public sealed record RadioFrame(int Destination, int Source, int Am, int RssiRaw, int RssiDbm, long MonotonicMs, long WallMs, byte[] Payload)
    {
        /// <summary>The radio frame of a <see cref="EventType.NodeData"/>, <see cref="EventType.NodeStatus"/> or <see cref="EventType.RadioFrame"/> event, as the Span received it; null for any other event.</summary>
        public static RadioFrame? Of(Event e) => e.Carried<RadioFrame>();

        /// <summary>From a radio event's first seven values, and its bytes.</summary>
        internal static RadioFrame FromValues(double[] v, byte[] payload) =>
            new RadioFrame((int)v[0], (int)v[1], (int)v[2], (int)v[3], (int)v[4], (long)v[5], (long)v[6], payload);
    }

    /// <summary>A node's reading (RSP_DATA).</summary>
    /// <param name="GsrRange">The GSR range, 0 to 3.</param>
    /// <param name="GsrAdc">The GSR value as the node's ADC reads it.</param>
    /// <param name="HeartRate">The heart rate in beats a minute; null if the node has none.</param>
    public sealed record NodeData(int GsrRange, int GsrAdc, int? HeartRate)
    {
        /// <summary>The node's reading a <see cref="EventType.NodeData"/> event carries; null for any other event.</summary>
        public static NodeData? Of(Event e) => e.Carried<NodeData>();

        /// <summary>From NODE_DATA's values after the frame's seven.</summary>
        internal static NodeData FromValues(double[] v) =>
            new NodeData((int)v[7], (int)v[8], v[9] < 0 ? (int?)null : (int)v[9]);
    }

    /// <summary>A node's status (RSP_STATUS).</summary>
    /// <param name="Status">Its status bits.</param>
    /// <param name="BatteryAdc">Its battery as the node's ADC reads it.</param>
    /// <param name="Charger">Its charger's status.</param>
    /// <param name="UsedKib">The KiB its sessions hold; null if the node sent none. The firmware's name
    /// for the field is free space, but both firmwares send the used space.</param>
    public sealed record NodeStatus(int Status, int BatteryAdc, int Charger, long? UsedKib)
    {
        /// <summary>The node's status a <see cref="EventType.NodeStatus"/> event carries; null for any other event.</summary>
        public static NodeStatus? Of(Event e) => e.Carried<NodeStatus>();

        /// <summary>From NODE_STATUS's values after the frame's seven.</summary>
        internal static NodeStatus FromValues(double[] v) =>
            new NodeStatus((int)v[7], (int)v[8], (int)v[9], v[10] < 0 ? (long?)null : (long)v[10]);
    }

    /// <summary>
    /// The NeuroLynQ Span (C ABI 41): the USB dongle that polls NeuroLynQ's nodes (ShimmerGQ and
    /// Verisense NeuroLynQ) over an 802.15.4 radio, as the Java Span driver the NeuroLynQ desktop
    /// application runs speaks to it. The dock protocol's '$' frames, at 230400 baud, 8N1, RTS on and
    /// DTR off: its settings, a spectrum scan, and radio commands to one node or to every node.
    /// </summary>
    /// <remarks>
    /// <para>Driven as <see cref="LogAndStream.DockProtocol"/> is: the host opens the Span's port (on an SR9, the
    /// FT2232H's second port, the first being its bootloader's; on the nRF52840 Span, its one port),
    /// calls <see cref="Connect"/>, passes every chunk it reads to <see cref="Receive"/>, calls
    /// <see cref="Tick"/> when <see cref="NextDeadline"/> is due, writes each of an
    /// <see cref="Output"/>'s writes as one write, and calls <see cref="LinkLost"/> when the port goes.
    /// Both clocks default to now.</para>
    /// <para>Each request, <see cref="ReadSettings"/> to <see cref="Sync"/>, ends with exactly one
    /// SpanResult event (<see cref="SpanResult.Of(Event)"/>), in the order made; calls made while one is under
    /// way wait their turn. A request before Ready, or with an argument the Span or the nodes do not
    /// take, ends at once <see cref="SpanOutcome.NotSent"/> and sends nothing; the session goes on. A
    /// value that does not fit its field on the wire (a destination past 0xFFFF, a channel past 255)
    /// throws <see cref="ShimmerLibraryException"/>, and nothing is sent.</para>
    /// <para>A request to the Span (<see cref="ReadSettings"/>, <see cref="WriteSettings"/>,
    /// <see cref="SpectrumScan"/>) waits <see cref="ReplyTimeoutMs"/> for its reply and is sent again
    /// up to <see cref="Retries"/> times; BAD_CMD, BAD_ARG and BAD_CRC end a try too. The rest are
    /// radio commands, which go to one node (its address) or to every node (<see cref="Broadcast"/>);
    /// 0x0000, the Span's own address, is not sent. To one node, a command ends with the node's
    /// answer, or <see cref="SpanOutcome.Unanswered"/> 2000 ms on, and is never sent again, as the
    /// Java driver never sends one again. To every node, it ends once the nodes' slots are over
    /// (<see cref="SetSweep"/>), its message counting the nodes that answered meanwhile.</para>
    /// <para>The nodes' answers, and every radio frame the Span receives addressed to it, are events
    /// as they come: NodeData for a node's reading, NodeStatus for its status, RadioFrame for any
    /// other. A frame addressed to another node is a Discarded, as the Java driver drops it.</para>
    /// <para>Not thread-safe: one thread at a time. One object serves one connection: after
    /// <see cref="LinkLost"/> it stays Disconnected and ignores every call. Dispose of it when done.</para>
    /// </remarks>
    public sealed class SpanProtocol : IDisposable
    {
        /// <summary>How long a request to the Span waits for its reply, and a command to one node for the
        /// node's answer, as the Java Span driver waits (AmCommandDetails.TIMEOUT_RESPONSE_STANDARD).</summary>
        public const int ReplyTimeoutMs = 2000;

        /// <summary>How many times more a request to the Span is sent, unanswered or refused
        /// (SpanComms.NUMBER_OF_COMMAND_RETRIES).</summary>
        public const int Retries = 3;

        /// <summary>The window each node's slot lasts by default, in ticks of 32768 Hz: 4 ms, as the
        /// NeuroLynQ application gives its nodes (SpanManager.DEFAULT_RADIO_INTERVAL_NEUROLYNQ).</summary>
        public const uint DefaultWindowTicks = 131;

        /// <summary>The highest node address a command to every node waits for by default: the most nodes
        /// one Span polls in the NeuroLynQ application, one 4 ms window each in a 200 ms poll (SpanManager).
        /// With <see cref="DefaultWindowTicks"/>, a sweep of 200 ms.</summary>
        public const uint DefaultHighestAddress = 50;

        /// <summary>A radio command's destination for every node at once.</summary>
        public const uint Broadcast = 0xFFFF;

        private readonly SpanHandle _s;

        public SpanProtocol()
        {
            Library.EnsureLoaded();
            _s = Native.shimmer_host_core_neurolynq_span_new();
            if (_s.IsInvalid) throw new OutOfMemoryException("the shimmer-host-core library could not make a Span");
        }

        // --- Calls from the host ------------------------------------------------------------

        /// <summary>Call once the port is open: READ VER, which must name a Span (another device fails
        /// the connection), then READ SETTINGS; a SpanSettings, Initialised naming the firmware and the
        /// settings, and Ready; or an Error and Failed.</summary>
        public Output Connect(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_neurolynq_span_connect, monotonicMs, wallMs);

        /// <summary>Bytes read from the port, in the order they arrived, however the reads cut them.</summary>
        public Output Receive(byte[] data, long? monotonicMs = null, long? wallMs = null) =>
            Call((s, m, w) => Native.shimmer_host_core_neurolynq_span_receive(s, data, (uint)data.Length, m, w), monotonicMs, wallMs);

        /// <summary>Call when <see cref="NextDeadline"/> is due: a reply or a node's answer not come, or a sweep over.</summary>
        public Output Tick(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_neurolynq_span_tick, monotonicMs, wallMs);

        /// <summary>The port went: every request not yet ended ends <see cref="SpanOutcome.Unfinished"/>, then a
        /// LinkLost with the reason and Disconnected, for good. Later bytes, ticks and calls are ignored.</summary>
        public Output LinkLost(string? reason, long? monotonicMs = null, long? wallMs = null)
        {
            var z = reason == null ? null : Utf8.Z(reason);
            return Call((s, m, w) => Native.shimmer_host_core_neurolynq_span_link_lost(s, z, m, w), monotonicMs, wallMs);
        }

        /// <summary>READ SETTINGS: a SpanSettings, then its result.</summary>
        public Output ReadSettings(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_neurolynq_span_read_settings, monotonicMs, wallMs);

        /// <summary>
        /// WRITE SETTINGS, which the Span applies at once and stores, then READ SETTINGS: a SpanSettings
        /// of what was read back, then its result, <see cref="SpanOutcome.NotApplied"/> if that differs
        /// from what was written. A channel outside 11 to 26 is not sent. A channel past 255, or a group,
        /// address or window past 65535, throws <see cref="ShimmerLibraryException"/>.
        /// </summary>
        public Output WriteSettings(SpanSettings settings, long? monotonicMs = null, long? wallMs = null)
        {
            if (settings == null) throw new ArgumentNullException(nameof(settings));
            return Call((s, m, w) => Native.shimmer_host_core_neurolynq_span_write_settings(s, (uint)settings.Channel, (uint)settings.Group,
                (uint)settings.Address, (uint)settings.WindowTicks, m, w), monotonicMs, wallMs);
        }

        /// <summary>READ SPECTRUM_SCAN: a Spectrum, then its result.</summary>
        public Output SpectrumScan(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_neurolynq_span_spectrum_scan, monotonicMs, wallMs);

        /// <summary>Any radio payload, its AM id first, 1 to 116 bytes (a longer one would overrun the
        /// Span's radio transmit buffer; another length is not sent), to <paramref name="destination"/>. To one
        /// node it ends 100 ms after it is written, or sooner with the Span's refusal (BAD_CRC); to every
        /// node, with the sweep.</summary>
        public Output Send(uint destination, byte[] payload, long? monotonicMs = null, long? wallMs = null) =>
            Call((s, m, w) => Native.shimmer_host_core_neurolynq_span_send(s, destination, payload, (uint)payload.Length, m, w), monotonicMs, wallMs);

        /// <summary>GET_DATA: a node answers with its reading (NodeData), or with its status (NodeStatus)
        /// while it starts sensing, which an idle node does on its first GET_DATA.</summary>
        public Output RequestData(uint destination, long? monotonicMs = null, long? wallMs = null) =>
            Call((s, m, w) => Native.shimmer_host_core_neurolynq_span_request_data(s, destination, m, w), monotonicMs, wallMs);

        /// <summary>GET_STATUS, answered with the node's status (NodeStatus).</summary>
        public Output RequestStatus(uint destination, long? monotonicMs = null, long? wallMs = null) =>
            Call((s, m, w) => Native.shimmer_host_core_neurolynq_span_request_status(s, destination, m, w), monotonicMs, wallMs);

        /// <summary>STARTSTOP, recording <paramref name="session"/> (1 to 65535; 0 is not sent), answered
        /// with the node's status.</summary>
        public Output StartRecording(uint destination, uint session, long? monotonicMs = null, long? wallMs = null) =>
            Call((s, m, w) => Native.shimmer_host_core_neurolynq_span_start_recording(s, destination, session, m, w), monotonicMs, wallMs);

        /// <summary>STARTSTOP, recording stopped (the node keeps sensing), answered with the node's status.</summary>
        public Output StopRecording(uint destination, long? monotonicMs = null, long? wallMs = null) =>
            Call((s, m, w) => Native.shimmer_host_core_neurolynq_span_stop_recording(s, destination, m, w), monotonicMs, wallMs);

        /// <summary>STARTSTOP, sensing, recording and streaming stopped, answered with the node's status.</summary>
        public Output StopAll(uint destination, long? monotonicMs = null, long? wallMs = null) =>
            Call((s, m, w) => Native.shimmer_host_core_neurolynq_span_stop_all(s, destination, m, w), monotonicMs, wallMs);

        /// <summary>TEST_COMMAND, <paramref name="sub"/> one of <see cref="SpanTest"/> (another is not
        /// sent), <paramref name="led"/> sent after <see cref="SpanTest.SetLed"/> only; answered with the
        /// node's status.</summary>
        public Output TestCommand(uint destination, SpanTest sub, uint led = 0, long? monotonicMs = null, long? wallMs = null) =>
            Call((s, m, w) => Native.shimmer_host_core_neurolynq_span_test_command(s, destination, (uint)sub, led, m, w), monotonicMs, wallMs);

        /// <summary>SYNC: the host's time as ticks of 32768 Hz since 1970, stamped with the wall clock of
        /// the call that sends it (this one, or a later one if it waits its turn). A node answers only
        /// while recording with time sync on.</summary>
        public Output Sync(uint destination, long? monotonicMs = null, long? wallMs = null) =>
            Call((s, m, w) => Native.shimmer_host_core_neurolynq_span_sync(s, destination, m, w), monotonicMs, wallMs);

        /// <summary>
        /// The window each node's slot lasts, in ticks of 32768 Hz, and the highest node address: how
        /// long a command to every node waits for the nodes' answers, as the Java host waits the window
        /// times its highest node address (SpanComms.delayForShimmerResponse).
        /// <see cref="DefaultWindowTicks"/> and <see cref="DefaultHighestAddress"/> until set. The window
        /// is the one the nodes hold, which the Span's own settings need not match. Takes effect from the
        /// next command to every node sent; sends nothing. Either past 65535 throws
        /// <see cref="ShimmerLibraryException"/>.
        /// </summary>
        public void SetSweep(uint windowTicks, uint highestAddress) =>
            Library.Check(Native.shimmer_host_core_neurolynq_span_set_sweep(Handle, windowTicks, highestAddress), "Span");

        // --- Queries ---------------------------------------------------------------------------

        /// <summary>Disconnected, Connecting, Ready or Failed.</summary>
        public State State
        {
            get
            {
                var code = Native.shimmer_host_core_neurolynq_span_state(Handle);
                Library.Check(code, "Span");
                return (State)code;
            }
        }

        /// <summary>When to call <see cref="Tick"/> next, on the monotonic clock; null if nothing is pending.</summary>
        public long? NextDeadline
        {
            get
            {
                var d = Native.shimmer_host_core_neurolynq_span_next_deadline(Handle);
                return d < 0 ? (long?)null : d;
            }
        }

        /// <summary>The Span's version, as READ VER gave it; null before.</summary>
        public SpanVersion? SpanVersion
        {
            get
            {
                var s = Handle;
                var items = Enumerable.Range(0, 5).Select(i => Native.shimmer_host_core_neurolynq_span_version(s, Abi.DeviceHardwareVersion + i)).ToArray();
                if (items.Min() < 0) return null;
                return new SpanVersion(items[0], items[1], items[2], items[3], items[4]);
            }
        }

        /// <summary>The Span's radio settings as last read; null before.</summary>
        public SpanSettings? Settings
        {
            get
            {
                var s = Handle;
                var items = Enumerable.Range(0, 4).Select(i => (double)Native.shimmer_host_core_neurolynq_span_settings(s, Abi.SpanSettingChannel + i)).ToArray();
                return items.Min() < 0 ? null : SpanSettings.FromValues(items);
            }
        }

        public void Dispose() => _s.Dispose();

        // --- Internals -------------------------------------------------------------------------

        private SpanHandle Handle
        {
            get
            {
                if (_s.IsClosed) throw new ObjectDisposedException(nameof(SpanProtocol));
                return _s;
            }
        }

        private Output Call(Func<SpanHandle, ulong, ulong, int> f, long? monotonicMs, long? wallMs)
        {
            var s = Handle;
            var m = (ulong)(monotonicMs ?? Library.MonotonicMs());
            var w = (ulong)(wallMs ?? Library.WallMs());
            Library.Check(f(s, m, w), "Span");
            return Drain(s);
        }

        /// <summary>Everything the last call produced: every write, then every event.</summary>
        private static unsafe Output Drain(SpanHandle s)
        {
            List<byte[]>? writes = null;
            while (true)
            {
                var ptr = Native.shimmer_host_core_neurolynq_span_next_write(s, out var len);
                if (ptr == null) break;
                (writes ??= new List<byte[]>()).Add(Utf8.Bytes(ptr, len));
            }
            List<Event>? events = null;
            while (true)
            {
                var kind = Native.shimmer_host_core_neurolynq_span_next_event(s);
                if (kind == Abi.EventNone) break;
                (events ??= new List<Event>()).Add(ReadEvent(s, kind));
            }
            if (writes == null && events == null) return Output.Empty;
            return new Output((IReadOnlyList<byte[]>?)writes ?? Array.Empty<byte[]>(), (IReadOnlyList<Event>?)events ?? Array.Empty<Event>());
        }

        private static unsafe Event ReadEvent(SpanHandle s, int kind)
        {
            double[] Values() { var v = Native.shimmer_host_core_neurolynq_span_event_values(s, out var n); return Utf8.Doubles(v, n); }
            string Text() => Utf8.Read(Native.shimmer_host_core_neurolynq_span_event_text(s)) ?? "";
            RadioFrame FrameOf(double[] v) { var b = Native.shimmer_host_core_neurolynq_span_event_bytes(s, out var n); return RadioFrame.FromValues(v, Utf8.Bytes(b, n)); }

            switch (kind)
            {
                case Abi.EventStateChanged:
                    return new Event(EventType.StateChanged) { State = (State)Native.shimmer_host_core_neurolynq_span_event_state(s) };
                case Abi.EventSpanSettings:
                {
                    var v = Values();
                    return new Event(EventType.SpanSettings) { Values = v }.With(SpanSettings.FromValues(v));
                }
                case Abi.EventSpectrum:
                {
                    var v = Values();
                    return new Event(EventType.Spectrum) { Values = v, Spectrum = v.Select(x => double.IsNaN(x) ? (double?)null : x).ToArray() };
                }
                case Abi.EventNodeData:
                {
                    var v = Values();
                    return new Event(EventType.NodeData) { Values = v }.With(FrameOf(v)).With(NodeData.FromValues(v));
                }
                case Abi.EventNodeStatus:
                {
                    var v = Values();
                    return new Event(EventType.NodeStatus) { Values = v }.With(FrameOf(v)).With(NodeStatus.FromValues(v));
                }
                case Abi.EventRadioFrame:
                {
                    var v = Values();
                    return new Event(EventType.RadioFrame) { Values = v }.With(FrameOf(v));
                }
                case Abi.EventPowerOnReset:
                    return new Event(EventType.PowerOnReset);
                case Abi.EventSpanResult:
                {
                    var v = Values();
                    var message = Text();
                    return new Event(EventType.SpanResult) { Values = v, Message = message }.With(SpanResult.FromValues(v, message));
                }
                case Abi.EventInitialised:
                case Abi.EventError:
                case Abi.EventDiscarded:
                case Abi.EventLinkLost:
                    return new Event((EventType)kind) { Message = Text() };
                default:
                    throw new ShimmerLibraryException($"unknown Span event kind {kind} from the shimmer-host-core library");
            }
        }
    }
}
