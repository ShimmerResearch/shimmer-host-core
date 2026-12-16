using System;
using System.Collections.Generic;
using System.Linq;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore.SmartDock
{
    /// <summary>What a <see cref="SmartDockProtocol"/> request asked, as the C ABI numbers them (SHIMMER_SMARTDOCK_REQUEST_).</summary>
    public enum SmartDockRequest
    {
        ReadOccupancy = Abi.SmartDockRequestReadOccupancy,
        ReadActiveSlot = Abi.SmartDockRequestReadActiveSlot,
        SelectSlot = Abi.SmartDockRequestSelectSlot,
        DisconnectAllSlots = Abi.SmartDockRequestDisconnectAllSlots,
    }

    /// <summary>How a <see cref="SmartDockProtocol"/> request ended, as the C ABI numbers them (SHIMMER_SMARTDOCK_).</summary>
    public enum SmartDockOutcome
    {
        Complete = Abi.SmartDockComplete,
        /// <summary>The base answered E.</summary>
        Refused = Abi.SmartDockRefused,
        /// <summary>No answer within 1000 ms, or 10000 ms for a slot change.</summary>
        Unanswered = Abi.SmartDockUnanswered,
        /// <summary>The answer does not hold what it holds.</summary>
        MalformedReply = Abi.SmartDockMalformedReply,
        /// <summary>A slot change the base answered with another slot, or none.</summary>
        OtherSlot = Abi.SmartDockOtherSlot,
        /// <summary>The link was lost, or the protocol failed, first.</summary>
        Unfinished = Abi.SmartDockUnfinished,
    }

    /// <summary>How a base routes a slot to the Shimmer's UART, as the C ABI numbers them (SHIMMER_SMARTDOCK_SLOT_).</summary>
    public enum SlotAccess
    {
        /// <summary>The Shimmer's UART only; the slot settles for 1500 ms.</summary>
        WithoutSdCard = Abi.SlotWithoutSdCard,
        /// <summary>The Shimmer's UART, and its SD card as a USB drive; the slot settles for 6000 ms.</summary>
        WithSdCard = Abi.SlotWithSdCard,
    }

    /// <summary>The slot a base routes to the Shimmer's UART, numbered from 1.</summary>
    public sealed record ActiveSlot(int Slot, SlotAccess Access)
    {
        /// <summary>The slot an <see cref="EventType.ActiveSlot"/> event says is routed; null for none, and for any other event.</summary>
        public static ActiveSlot? Of(Event e) => e.Carried<ActiveSlot>();

        /// <summary>From ActiveSlot's two values; null for none (0 and -1).</summary>
        internal static ActiveSlot? FromValues(double[] v) =>
            (int)v[0] == 0 ? null : new ActiveSlot((int)v[0], (SlotAccess)(int)v[1]);

        /// <summary>The slot and the access as the C ABI gives them; 0 and -1 for none.</summary>
        public static double[] ValuesOf(ActiveSlot? active) =>
            active == null ? new[] { 0.0, -1.0 } : new[] { (double)active.Slot, (int)active.Access };
    }

    /// <summary>
    /// How a <see cref="SmartDockProtocol"/> request ended: every call but Connect ends with exactly
    /// one, in the order the calls were made. One not complete is a result, not a failure.
    /// </summary>
    public sealed record SmartDockResult(SmartDockRequest Request, SmartDockOutcome Outcome, string Message)
    {
        /// <summary>How a base's request ended, as a <see cref="EventType.SmartDockResult"/> event says; null for any other event.</summary>
        public static SmartDockResult? Of(Event e) => e.Carried<SmartDockResult>();

        public bool Complete => Outcome == SmartDockOutcome.Complete;

        /// <summary>The request and the outcome, as the C ABI gives them.</summary>
        public double[] Values => new[] { (double)(int)Request, (int)Outcome };

        internal static SmartDockResult FromValues(double[] v, string message) =>
            new SmartDockResult((SmartDockRequest)(int)v[0], (SmartDockOutcome)(int)v[1], message);
    }

    /// <summary>A base's versions, as it answers SDV$: Hardware 1 is a Base15, 2 a Base6.</summary>
    public sealed record SmartDockVersion(int Hardware, int FirmwareIdentifier, int Major, int Minor, int Internal)
    {
        public const int Base15 = 1;
        public const int Base6 = 2;

        /// <summary>"Base15", "Base6", or "unknown base".</summary>
        public string Name => Hardware == Base15 ? "Base15" : Hardware == Base6 ? "Base6" : "unknown base";

        /// <summary>The firmware's version, e.g. "0.5.0".</summary>
        public string FirmwareText => $"{Major}.{Minor}.{Internal}";
    }

    /// <summary>
    /// A multi-slot dock's own protocol (C ABI 18): a Base6's or a Base15's command port, as Consensys's
    /// SmartDockUart and SmartDockUartListener speak it. ASCII commands, each answered with one line: the
    /// base's version, which slots hold a Shimmer, which slot is routed to the Shimmer's UART, and
    /// routing a slot, with or without its SD card, or none.
    /// </summary>
    /// <remarks>
    /// <para>Driven as <see cref="LogAndStream.DockProtocol"/> is: the host opens the command port (bindings/HOST.md
    /// says how), calls <see cref="Connect"/>, passes every chunk it reads to <see cref="Receive"/>,
    /// calls <see cref="Tick"/> when <see cref="NextDeadline"/> is due, writes each of an
    /// <see cref="Output"/>'s writes as one write, and calls <see cref="LinkLost"/> when the port goes.
    /// Every request ends with one SmartDockResult event (<see cref="SmartDockResult.Of(Event)"/>), in the order made; calls
    /// made while one is under way wait their turn. Both clocks default to now.</para>
    /// <para>The hand-over: once <see cref="SelectSlot"/> has ended complete, the base's other port, the
    /// Shimmer's UART, is that slot's Shimmer's. The host connects a new <see cref="LogAndStream.DockProtocol"/> on
    /// it, and ends that one with its LinkLost before it makes the next slot change.</para>
    /// <para>Not thread-safe: one thread at a time. One object serves one base; dispose of it when done.</para>
    /// </remarks>
    public sealed class SmartDockProtocol : IDisposable
    {
        private readonly SmartDockHandle _b;

        public SmartDockProtocol()
        {
            Library.EnsureLoaded();
            _b = Native.shimmer_host_core_smartdock_new();
            if (_b.IsInvalid) throw new OutOfMemoryException("the shimmer-host-core library could not make a base");
        }

        // --- Calls from the host ------------------------------------------------------------

        /// <summary>Call once the command port is open: SDV$ (a Base15's or a Base6's hardware), then
        /// SDQ$; an Occupancy, Ready and Initialised naming the base, or an Error and Failed.</summary>
        public Output Connect(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_smartdock_connect, monotonicMs, wallMs);

        /// <summary>Bytes read from the command port, in the order they arrived.</summary>
        public Output Receive(byte[] data, long? monotonicMs = null, long? wallMs = null) =>
            Call((b, m, w) => Native.shimmer_host_core_smartdock_receive(b, data, (uint)data.Length, m, w), monotonicMs, wallMs);

        /// <summary>Call when <see cref="NextDeadline"/> is due: a command unanswered, a command to send again, or a slot settled.</summary>
        public Output Tick(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_smartdock_tick, monotonicMs, wallMs);

        /// <summary>The command port went: every request not yet ended ends unfinished; Disconnected for good.</summary>
        public Output LinkLost(string? reason, long? monotonicMs = null, long? wallMs = null)
        {
            var z = reason == null ? null : Utf8.Z(reason);
            return Call((b, m, w) => Native.shimmer_host_core_smartdock_link_lost(b, z, m, w), monotonicMs, wallMs);
        }

        /// <summary>SDQ$, as SmartDockUart.getQueryConnectedSlots: an Occupancy, then its result.</summary>
        public Output ReadOccupancy(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_smartdock_read_occupancy, monotonicMs, wallMs);

        /// <summary>SDP$, as SmartDockUart.getSmartDockActiveSlot: an ActiveSlot, then its result.</summary>
        public Output ReadActiveSlot(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_smartdock_read_active_slot, monotonicMs, wallMs);

        /// <summary>
        /// Routes <paramref name="slot"/> (from 1) to the Shimmer's UART, as SmartDockUart.setSmartDockActiveSlot:
        /// SDP,NN$ without its SD card, SDC,NN$ with it. Once the base confirms it and it has settled
        /// (1500 ms, or 6000 ms with the SD card), an ActiveSlot and its result. A slot the base does not
        /// have fails the protocol.
        /// </summary>
        public Output SelectSlot(uint slot, SlotAccess access, long? monotonicMs = null, long? wallMs = null) =>
            Call((b, m, w) => Native.shimmer_host_core_smartdock_select_slot(b, slot, (int)access, m, w), monotonicMs, wallMs);

        /// <summary>SDD$, routing no slot: an ActiveSlot of none, then its result.</summary>
        public Output DisconnectAllSlots(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_smartdock_disconnect_all_slots, monotonicMs, wallMs);

        // --- Queries ---------------------------------------------------------------------------

        /// <summary>Disconnected, Connecting, Ready or Failed.</summary>
        public State State
        {
            get
            {
                var code = Native.shimmer_host_core_smartdock_state(Handle);
                Library.Check(code, "base");
                return (State)code;
            }
        }

        /// <summary>When to call <see cref="Tick"/> next, on the monotonic clock; null if nothing is pending.</summary>
        public long? NextDeadline
        {
            get
            {
                var d = Native.shimmer_host_core_smartdock_next_deadline(Handle);
                return d < 0 ? (long?)null : d;
            }
        }

        /// <summary>The base's versions, as SDV$ gave them; null before.</summary>
        public SmartDockVersion? SmartDockVersion
        {
            get
            {
                var items = Enumerable.Range(0, 5).Select(i => Native.shimmer_host_core_smartdock_base(Handle, Abi.DeviceHardwareVersion + i)).ToArray();
                if (items.Min() < 0) return null;
                return new SmartDockVersion(items[0], items[1], items[2], items[3], items[4]);
            }
        }

        /// <summary>How many slots the base has: 15 or 6 once identified, else 0.</summary>
        public int SlotCount
        {
            get
            {
                var count = Native.shimmer_host_core_smartdock_slot_count(Handle);
                Library.Check(count, "base");
                return count;
            }
        }

        public void Dispose() => _b.Dispose();

        // --- Internals -------------------------------------------------------------------------

        private SmartDockHandle Handle
        {
            get
            {
                if (_b.IsClosed) throw new ObjectDisposedException(nameof(SmartDockProtocol));
                return _b;
            }
        }

        private Output Call(Func<SmartDockHandle, ulong, ulong, int> f, long? monotonicMs, long? wallMs)
        {
            var b = Handle;
            var m = (ulong)(monotonicMs ?? Library.MonotonicMs());
            var w = (ulong)(wallMs ?? Library.WallMs());
            Library.Check(f(b, m, w), "base");
            return Drain(b);
        }

        private static unsafe Output Drain(SmartDockHandle b)
        {
            List<byte[]>? writes = null;
            while (true)
            {
                var ptr = Native.shimmer_host_core_smartdock_next_write(b, out var len);
                if (ptr == null) break;
                (writes ??= new List<byte[]>()).Add(Utf8.Bytes(ptr, len));
            }
            List<Event>? events = null;
            while (true)
            {
                var kind = Native.shimmer_host_core_smartdock_next_event(b);
                if (kind == Abi.EventNone) break;
                (events ??= new List<Event>()).Add(ReadEvent(b, kind));
            }
            if (writes == null && events == null) return Output.Empty;
            return new Output((IReadOnlyList<byte[]>?)writes ?? Array.Empty<byte[]>(), (IReadOnlyList<Event>?)events ?? Array.Empty<Event>());
        }

        private static unsafe Event ReadEvent(SmartDockHandle b, int kind)
        {
            double[] Values() { var v = Native.shimmer_host_core_smartdock_event_values(b, out var n); return Utf8.Doubles(v, n); }
            string Text() => Utf8.Read(Native.shimmer_host_core_smartdock_event_text(b)) ?? "";

            switch (kind)
            {
                case Abi.EventStateChanged:
                    return new Event(EventType.StateChanged) { State = (State)Native.shimmer_host_core_smartdock_event_state(b) };
                case Abi.EventOccupancy:
                {
                    var v = Values();
                    return new Event(EventType.Occupancy) { Values = v, Occupancy = v.Select(x => x != 0).ToArray() };
                }
                case Abi.EventActiveSlot:
                {
                    var v = Values();
                    return new Event(EventType.ActiveSlot) { Values = v }.With(ActiveSlot.FromValues(v));
                }
                case Abi.EventSmartDockRestarted:
                    return new Event(EventType.SmartDockRestarted);
                case Abi.EventSmartDockResult:
                {
                    var v = Values();
                    var message = Text();
                    return new Event(EventType.SmartDockResult) { Values = v, Message = message }.With(SmartDockResult.FromValues(v, message));
                }
                case Abi.EventInitialised:
                case Abi.EventError:
                case Abi.EventDiscarded:
                case Abi.EventLinkLost:
                    return new Event((EventType)kind) { Message = Text() };
                default:
                    throw new ShimmerLibraryException($"unknown base event kind {kind} from the shimmer-host-core library");
            }
        }
    }
}
