using System;
using System.Collections.Generic;
using ShimmerResearch.LogAndStream.Interop;

namespace ShimmerResearch.LogAndStream
{
    /// <summary>A write to make to a Verisense: with response (acknowledged at the ATT layer) for a stream's stop, else without.</summary>
    public sealed record VerisenseWrite(byte[] Data, bool WithResponse);

    /// <summary>What a Verisense session event is.</summary>
    public enum VerisenseEventKind
    {
        /// <summary>The state changed: see <see cref="VerisenseEvent.State"/>.</summary>
        StateChanged = Abi.EventStateChanged,
        /// <summary>The session failed: see <see cref="VerisenseEvent.Cause"/> and the text. It is now FAILED.</summary>
        Error = Abi.EventError,
        /// <summary>Something dropped or ignored, for information: the text.</summary>
        Discarded = Abi.EventDiscarded,
        /// <summary>The bootstrap read both configurations: see <see cref="VerisenseSession.Production"/> and <see cref="VerisenseSession.Operational"/>.</summary>
        Ready = Abi.EventVerisenseReady,
        /// <summary>A request's end: <see cref="VerisenseEvent.Request"/>, <see cref="VerisenseEvent.Complete"/> and the text.</summary>
        Result = Abi.EventVerisenseResult,
        /// <summary>A stream payload, as the device sent it: <see cref="VerisenseEvent.Data"/>.</summary>
        Stream = Abi.EventVerisenseStream,
        /// <summary>A data response taken in the transfer: <see cref="VerisenseEvent.Index"/> and its whole payload, <see cref="VerisenseEvent.Data"/>.</summary>
        SyncData = Abi.EventVerisenseSyncData,
        /// <summary>The transfer's end: <see cref="VerisenseEvent.Complete"/>, <see cref="VerisenseEvent.Payloads"/> and the text.</summary>
        SyncResult = Abi.EventVerisenseSyncResult,
    }

    /// <summary>The request a Verisense session's <see cref="VerisenseEventKind.Result"/> ends.</summary>
    public enum VerisenseRequest
    {
        StartStreaming = Abi.VerisenseSessionStartStreaming,
        StopStreaming = Abi.VerisenseSessionStopStreaming,
        WriteOperationalConfig = Abi.VerisenseSessionWriteOperationalConfig,
    }

    /// <summary>Why a Verisense session failed, as <see cref="VerisenseConnectRetry"/> weighs it.</summary>
    public enum VerisenseCause
    {
        /// <summary>A reply did not come in its time.</summary>
        Timeout = Abi.VerisenseCauseTimeout,
        LinkLost = Abi.VerisenseCauseLinkLost,
        /// <summary>A reply of another property than the request's.</summary>
        UnexpectedReply = Abi.VerisenseCauseUnexpectedReply,
        /// <summary>An answer the session cannot go on from (or a call out of place).</summary>
        Refused = Abi.VerisenseCauseRefused,
    }

    /// <summary>One Verisense session event. <see cref="Kind"/> says which properties it has.</summary>
    public sealed record VerisenseEvent(VerisenseEventKind Kind)
    {
        public State? State { get; init; }
        public VerisenseCause? Cause { get; init; }
        public VerisenseRequest? Request { get; init; }
        public bool Complete { get; init; }
        public int Index { get; init; }
        public int Payloads { get; init; }
        public byte[] Data { get; init; } = Array.Empty<byte>();
        public string Text { get; init; } = "";
    }

    /// <summary>What a Verisense session call produced: the writes to make, in order, then the events.</summary>
    public sealed record VerisenseOutput(IReadOnlyList<VerisenseWrite> Writes, IReadOnlyList<VerisenseEvent> Events);

    /// <summary>
    /// A Verisense over one link (its BLE link, or a USB serial port), as the library runs it: the
    /// bootstrap (the production configuration read, then the operational one), streaming, the
    /// operational configuration's write (with the firmware's comms interlock and the Bluetooth-off
    /// guard), and the logged data's transfer.
    /// </summary>
    /// <remarks>
    /// No I/O and no timers of its own: each call takes the monotonic time and returns the writes to
    /// make and the events; the host calls <see cref="Tick"/> at <see cref="NextDeadline"/>. Its states
    /// are the protocol's: CONNECTING for the bootstrap, TRANSFERRING for the transfer. A call out of
    /// place fails it. Not thread-safe; dispose of it when done.
    /// </remarks>
    public sealed class VerisenseSession : IDisposable
    {
        private readonly VerisenseSessionHandle _s;

        public VerisenseSession()
        {
            Library.EnsureLoaded();
            _s = Native.shimmer_logandstream_verisense_session_new();
            if (_s.IsInvalid) throw new OutOfMemoryException("the shimmer-logandstream library could not make a Verisense session");
        }

        /// <summary>The link is open: the bootstrap.</summary>
        public VerisenseOutput Connect(long monotonicMs) => Drain(Native.shimmer_logandstream_verisense_session_connect(Handle, (ulong)monotonicMs));

        /// <summary>Bytes from the link, each notification as it arrived.</summary>
        public VerisenseOutput Receive(byte[] data, long monotonicMs) =>
            Drain(Native.shimmer_logandstream_verisense_session_receive(Handle, data, (uint)data.Length, (ulong)monotonicMs));

        /// <summary>The deadline has come.</summary>
        public VerisenseOutput Tick(long monotonicMs) => Drain(Native.shimmer_logandstream_verisense_session_tick(Handle, (ulong)monotonicMs));

        /// <summary>The link went, not at the session's asking.</summary>
        public VerisenseOutput LinkLost(long monotonicMs) => Drain(Native.shimmer_logandstream_verisense_session_link_lost(Handle, (ulong)monotonicMs));

        /// <summary>Starts the stream, from READY: its ACK makes it STREAMING.</summary>
        public VerisenseOutput StartStreaming(long monotonicMs) =>
            Drain(Native.shimmer_logandstream_verisense_session_start_streaming(Handle, (ulong)monotonicMs));

        /// <summary>Stops the stream: written with response, READY at once, its ACK not waited for.</summary>
        public VerisenseOutput StopStreaming(long monotonicMs) =>
            Drain(Native.shimmer_logandstream_verisense_session_stop_streaming(Handle, (ulong)monotonicMs));

        /// <summary>Writes an operational configuration, from READY; what the interlock and guard changed is in the result's text.</summary>
        public VerisenseOutput WriteOperationalConfig(byte[] config, long monotonicMs) =>
            Drain(Native.shimmer_logandstream_verisense_session_write_operational_config(Handle, config, (uint)config.Length, (ulong)monotonicMs));

        /// <summary>Transfers the logged data, from READY: each data response handed over as it passes its CRC.</summary>
        public VerisenseOutput Sync(long monotonicMs) => Drain(Native.shimmer_logandstream_verisense_session_sync(Handle, (ulong)monotonicMs));

        public State State
        {
            get
            {
                var code = Native.shimmer_logandstream_verisense_session_state(Handle);
                Library.Check(code, "VerisenseSession");
                return (State)code;
            }
        }

        /// <summary>When to <see cref="Tick"/>, on the monotonic clock; null for no deadline.</summary>
        public long? NextDeadline
        {
            get
            {
                var d = Native.shimmer_logandstream_verisense_session_next_deadline(Handle);
                return d < 0 ? (long?)null : d;
            }
        }

        /// <summary>The production configuration the device reported, as named fields (as a payload's); null before the bootstrap read it, or where it is erased.</summary>
        public ReportFields? Production
        {
            get
            {
                var s = Handle;
                var count = Native.shimmer_logandstream_verisense_session_production_field_count(s);
                if (count == 0) return null;
                var fields = new List<KeyValuePair<string, object>>((int)count);
                for (uint i = 0; i < count; i++)
                {
                    var key = Utf8.Read(Native.shimmer_logandstream_verisense_session_production_field_key(s, i)) ?? "";
                    var text = Utf8.Read(Native.shimmer_logandstream_verisense_session_production_field_text(s, i));
                    object value = text ?? (object)Native.shimmer_logandstream_verisense_session_production_field_number(s, i);
                    fields.Add(new KeyValuePair<string, object>(key, value));
                }
                return new ReportFields(fields);
            }
        }

        /// <summary>The operational configuration as last read or written; null before, or where it is erased.</summary>
        public unsafe byte[]? Operational
        {
            get
            {
                var p = Native.shimmer_logandstream_verisense_session_operational(Handle, out var len);
                return p == null ? null : Utf8.Bytes(p, len);
            }
        }

        public void Dispose() => _s.Dispose();

        private VerisenseSessionHandle Handle
        {
            get
            {
                if (_s.IsClosed) throw new ObjectDisposedException(nameof(VerisenseSession));
                return _s;
            }
        }

        private unsafe VerisenseOutput Drain(int code)
        {
            Library.Check(code, "VerisenseSession");
            var s = _s;
            var writes = new List<VerisenseWrite>();
            while (true)
            {
                var p = Native.shimmer_logandstream_verisense_session_next_write(s, out var len);
                if (p == null) break;
                var data = Utf8.Bytes(p, len);
                writes.Add(new VerisenseWrite(data, Native.shimmer_logandstream_verisense_session_write_with_response(s) == 1));
            }
            var events = new List<VerisenseEvent>();
            while (true)
            {
                var kind = Native.shimmer_logandstream_verisense_session_next_event(s);
                if (kind == Abi.EventNone) break;
                var v = Utf8.Doubles(Native.shimmer_logandstream_verisense_session_event_values(s, out var count), count);
                var text = Utf8.Read(Native.shimmer_logandstream_verisense_session_event_text(s)) ?? "";
                var bytes = Utf8.Bytes(Native.shimmer_logandstream_verisense_session_event_bytes(s, out var blen), blen);
                events.Add(kind switch
                {
                    Abi.EventStateChanged => new VerisenseEvent(VerisenseEventKind.StateChanged)
                    {
                        State = (State)Native.shimmer_logandstream_verisense_session_event_state(s),
                    },
                    Abi.EventError => new VerisenseEvent(VerisenseEventKind.Error) { Cause = (VerisenseCause)(int)v[0], Text = text },
                    Abi.EventDiscarded => new VerisenseEvent(VerisenseEventKind.Discarded) { Text = text },
                    Abi.EventVerisenseReady => new VerisenseEvent(VerisenseEventKind.Ready),
                    Abi.EventVerisenseResult => new VerisenseEvent(VerisenseEventKind.Result)
                    {
                        Request = (VerisenseRequest)(int)v[0],
                        Complete = v[1] == 1,
                        Text = text,
                    },
                    Abi.EventVerisenseStream => new VerisenseEvent(VerisenseEventKind.Stream) { Data = bytes },
                    Abi.EventVerisenseSyncData => new VerisenseEvent(VerisenseEventKind.SyncData) { Index = (int)v[0], Data = bytes },
                    Abi.EventVerisenseSyncResult => new VerisenseEvent(VerisenseEventKind.SyncResult)
                    {
                        Complete = v[0] == 1,
                        Payloads = (int)v[1],
                        Text = text,
                    },
                    _ => throw new ShimmerLibraryException($"unknown Verisense event {kind} from the shimmer-logandstream library"),
                });
            }
            return new VerisenseOutput(writes, events);
        }
    }

    /// <summary>What <see cref="VerisenseConnectRetry.Failed"/> says to do.</summary>
    /// <param name="Again">Try again.</param>
    /// <param name="Cancelled">The host's own disconnect came while the attempt ran: no more.</param>
    /// <param name="Retry">With <paramref name="Again"/>, the retry about to be made, from 1.</param>
    /// <param name="Reason">With <paramref name="Again"/>, why: "request-timeout", "gatt-disconnected" or "unexpected-response-property".</param>
    public sealed record VerisenseRetry(bool Again, bool Cancelled, int Retry, string? Reason);

    /// <summary>
    /// Whether a host tries a Verisense connection again, across the sessions of each attempt: after a
    /// timeout, a lost link or an unexpected reply during the bootstrap, the retries given; never once
    /// the host itself has disconnected while an attempt ran. Not thread-safe; dispose of it when done.
    /// </summary>
    public sealed class VerisenseConnectRetry : IDisposable
    {
        /// <summary>The retries hosts make by default.</summary>
        public const int DefaultRetries = Abi.VerisenseConnectRetries;

        private readonly VerisenseConnectRetryHandle _r;

        public VerisenseConnectRetry(int retries = DefaultRetries)
        {
            if (retries < 0) throw new ArgumentOutOfRangeException(nameof(retries));
            Library.EnsureLoaded();
            _r = Native.shimmer_logandstream_verisense_connect_retry_new((uint)retries);
            if (_r.IsInvalid) throw new OutOfMemoryException("the shimmer-logandstream library could not make a connection's retries");
        }

        /// <summary>A fresh round of attempts: what came before is forgotten.</summary>
        public void Begin() => Library.Check(Native.shimmer_logandstream_verisense_connect_retry_begin(Handle), "VerisenseConnectRetry");

        /// <summary>The host disconnected: the attempt under way is the last.</summary>
        public void Cancel() => Library.Check(Native.shimmer_logandstream_verisense_connect_retry_cancel(Handle), "VerisenseConnectRetry");

        /// <summary>The attempt failed, the session's ERROR saying why, or (null) for anything else: the link did not open, Bluetooth is off.</summary>
        public VerisenseRetry Failed(VerisenseCause? cause)
        {
            var r = Handle;
            var code = Native.shimmer_logandstream_verisense_connect_retry_failed(r, cause == null ? -1 : (int)cause.Value);
            Library.Check(code, "VerisenseConnectRetry");
            return code == Abi.VerisenseRetryAgain
                ? new VerisenseRetry(true, false, (int)Native.shimmer_logandstream_verisense_connect_retry_again(r),
                    Utf8.Read(Native.shimmer_logandstream_verisense_connect_retry_reason(r)))
                : new VerisenseRetry(false, code == Abi.VerisenseRetryCancelled, 0, null);
        }

        public void Dispose() => _r.Dispose();

        private VerisenseConnectRetryHandle Handle
        {
            get
            {
                if (_r.IsClosed) throw new ObjectDisposedException(nameof(VerisenseConnectRetry));
                return _r;
            }
        }
    }
}
