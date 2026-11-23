using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;

namespace ShimmerResearch.LogAndStream
{
    /// <summary>
    /// A Shimmer that answers from conformance traces (conformance/traces): an <see cref="ILink"/> for
    /// trying a host, an app or a test with no hardware on the desk.
    /// </summary>
    /// <remarks>
    /// <para>A trace records a real device's side of a session: after each write the protocol made, the
    /// bytes the device sent back, with their times. When the host writes, the sensor finds that write
    /// in the traces and sends back what the device sent after it, at the pace it was sent. A write
    /// made more than once is answered as the first trace that recorded it answered it each time, in
    /// turn, the last answer again after that. A write it has no record of goes unanswered, as a real
    /// device would leave a command it did not understand; one with the time in it (SET_RWC) is matched
    /// by its opcode.</para>
    /// <para>It is not a simulation: it answers what was recorded. A STOP it has no record of is answered
    /// with the ACK a Shimmer3R sends under the 1-byte link CRC the recorded handshake asks for, and a
    /// stream is sent cut to whole packets, so that a STOP after all of it is acknowledged too.</para>
    /// <para>Its replies come in order on one thread of its own. Dispose of it (or close it) when done.</para>
    /// <code>
    /// var sensor = RecordedSensor.ForCapture(Path.Combine(repo, "conformance", "traces"));
    /// await using var session = new ShimmerSession(sensor);
    /// await session.OpenAsync();
    /// </code>
    /// </remarks>
    public sealed class RecordedSensor : ILink, IDisposable
    {
        /// <summary>
        /// The traces bindings/CAPTURE.md has the recorded sensor answer from, in order: a Shimmer3R
        /// (GSR+, recorded on LogAndStream v1.01.016 and answering as v1.01.022, 51.2 Hz).
        /// </summary>
        public static readonly IReadOnlyList<string> CaptureTraces = new[]
        {
            "if820_shimmer3r_v1_01_022", "shimmer3r_session", "status_read_on_demand_while_ready",
            "config_sampling_rate_written", "data_rate_test", "factory_test_leds", "factory_test_chips_pass",
            "factory_test_everything_fail", "clock_read_and_set", "bt_version_read", "red_led_toggled",
            "logging_started", "logging_stopped", "sd_log_config_updated", "calibration_written",
            "sd_card_browsed", "sd_card_companions", "names_view",
        };

        /// <summary>The recorded sensor Shimmer Capture offers, from the traces in <paramref name="tracesDirectory"/>.</summary>
        public static RecordedSensor ForCapture(string tracesDirectory, string name = "Shimmer3R-2F31 (recorded)") =>
            new RecordedSensor(CaptureTraces.Select(t => File.ReadAllText(Path.Combine(tracesDirectory, t + ".trace"))), name);

        private const byte StartStreaming = 0x07;
        private const byte StopStreaming = 0x20;
        private const byte Ack = 0xFF;
        private const byte DataPacket = 0x00;
        /// <summary>ACK, then the low byte of its CRC-16: the Shimmer3R's reply to a STOP under a 1-byte link CRC.</summary>
        private static readonly byte[] StopReply = { 0xFF, 0xF4 };

        private sealed class Reply
        {
            public Reply(byte[] bytes, long afterMs) { Bytes = bytes; AfterMs = afterMs; }
            public byte[] Bytes { get; }
            /// <summary>After the write, on the trace's clock.</summary>
            public long AfterMs { get; }
        }

        private sealed class Exchange
        {
            public Exchange(string write) { Write = write; }
            public string Write { get; }
            public List<Reply> Replies { get; } = new List<Reply>();
        }

        /// <summary>A start's stream, while its replies are being sent.</summary>
        private sealed class Stream
        {
            public List<Reply> Replies = new List<Reply>();
            public int Lead;
            public int? PacketBytes;
            public int Next;
            public long Sent;
        }

        private readonly Dictionary<string, List<Exchange>> _byWrite = new Dictionary<string, List<Exchange>>();
        private readonly Dictionary<byte, List<Exchange>> _byOpcode = new Dictionary<byte, List<Exchange>>();
        private readonly Dictionary<object, int> _answered = new Dictionary<object, int>();
        private readonly List<byte[]> _writes = new List<byte[]>();
        private readonly object _gate = new object();
        private readonly int _minReplyMs;
        internal readonly OrderedScheduler Scheduler = new OrderedScheduler();
        private Action<byte[]>? _onBytes;
        private Action<string>? _onLost;
        private Stream? _stream;
        private bool _opened;
        private bool _closed;

        /// <param name="traces">The text of each trace, the first taking precedence where two record a write.</param>
        /// <param name="name">The device's name, for showing.</param>
        /// <param name="minReplyMs">The least time before a reply, so that none arrives inside the write that asked for it.</param>
        public RecordedSensor(IEnumerable<string> traces, string name = "Shimmer3R (recorded)", int minReplyMs = 2)
        {
            Name = name;
            _minReplyMs = minReplyMs;
            foreach (var trace in traces)
            {
                var own = new Dictionary<string, List<Exchange>>();
                var ownByOpcode = new Dictionary<byte, List<Exchange>>();
                foreach (var e in ExchangesOf(trace))
                {
                    Add(own, e.Write, e);
                    Add(ownByOpcode, Convert.ToByte(e.Write.Substring(0, 2), 16), e);
                }
                foreach (var kv in own) if (!_byWrite.ContainsKey(kv.Key)) _byWrite[kv.Key] = kv.Value;
                foreach (var kv in ownByOpcode) if (!_byOpcode.ContainsKey(kv.Key)) _byOpcode[kv.Key] = kv.Value;
            }
            if (!_byOpcode.ContainsKey(StopStreaming))
            {
                var stop = new Exchange("20");
                stop.Replies.Add(new Reply(StopReply, 10));
                _byOpcode[StopStreaming] = new List<Exchange> { stop };
            }
        }

        public string Name { get; }

        public string Description => "Recorded";

        /// <summary>Every write the host made, in order.</summary>
        public IReadOnlyList<byte[]> Writes { get { lock (_gate) return _writes.ToArray(); } }

        public Task OpenAsync(Action<byte[]> onBytes, Action<string> onLost, CancellationToken cancellationToken = default)
        {
            lock (_gate)
            {
                if (_opened) return Task.FromException(new InvalidOperationException("a link is opened once"));
                if (_closed) return Task.FromException(new InvalidOperationException("the link is closed"));
                _opened = true;
                _onBytes = onBytes;
                _onLost = onLost;
            }
            return Task.CompletedTask;
        }

        public Task WriteAsync(byte[] bytes)
        {
            lock (_gate)
            {
                if (_closed) return Task.FromException(new IOException("the link is closed"));
                _writes.Add((byte[])bytes.Clone());
                var hex = Hex(bytes);
                // A write with the time in it (SET_RWC) never matches a recording exactly: then its opcode does.
                var exchange = Next(_byWrite, hex, hex) ?? Next(_byOpcode, bytes[0], bytes[0]);
                // A STOP ends the stream being sent, after the packet in flight, as the firmware does: a
                // packet cut short would swallow the STOP's ACK.
                var tail = bytes[0] == StopStreaming ? EndStream() : null;
                if (tail != null) Send(tail, 0, null);
                if (exchange == null) return Task.CompletedTask;
                var replies = exchange.Replies;
                Stream? stream = null;
                if (bytes[0] == StartStreaming)
                {
                    var lead = replies.Count > 0 && replies[0].Bytes.Length > 0 && replies[0].Bytes[0] == Ack ? 1 : 0;
                    var packetBytes = PacketLength(replies);
                    replies = WholePackets(replies, lead, packetBytes);
                    stream = new Stream { Replies = replies, Lead = lead, PacketBytes = packetBytes };
                    _stream = stream;
                }
                for (var i = 0; i < replies.Count; i++)
                {
                    var index = i;
                    var reply = replies[i];
                    Send(reply.Bytes, reply.AfterMs + (tail != null ? 1 : 0), () =>
                    {
                        if (stream != null && _stream == stream)
                        {
                            stream.Next = index + 1;
                            if (index >= stream.Lead) stream.Sent += reply.Bytes.Length;
                        }
                    });
                }
            }
            return Task.CompletedTask;
        }

        public Task CloseAsync()
        {
            lock (_gate) _closed = true;
            Scheduler.CancelAll();
            return Task.CompletedTask;
        }

        public void Dispose()
        {
            lock (_gate) _closed = true;
            Scheduler.Dispose();
        }

        /// <summary>
        /// A Bluetooth module update channel answering as a healthy IF820 would (bindings/CAPTURE.md):
        /// any image taken, checked against VERIFY's CRC-32, and after a good VERIFY the module restarts,
        /// which drops the link.
        /// </summary>
        public IUpdateChannel? ModuleUpdate() => new RecordedUpdateChannel(this);

        /// <summary>The link drops, as a device going out of range would: <c>onLost</c>, once.</summary>
        public void Drop(string reason = "the link dropped")
        {
            Action<string>? onLost;
            lock (_gate)
            {
                if (_closed) return;
                _closed = true;
                onLost = _onLost;
            }
            Scheduler.CancelAll();
            Scheduler.Schedule(0, () => onLost?.Invoke(reason), cancellable: false);
        }

        // --- Internals -------------------------------------------------------------------------

        private void Send(byte[] bytes, long afterMs, Action? then)
        {
            Scheduler.Schedule(Math.Max(_minReplyMs, afterMs), () =>
            {
                Action<byte[]>? onBytes;
                lock (_gate)
                {
                    if (_closed) return;
                    then?.Invoke();
                    onBytes = _onBytes;
                }
                onBytes?.Invoke((byte[])bytes.Clone());
            });
        }

        /// <summary>The next of a write's recorded answers, in turn, the last again after that.</summary>
        private Exchange? Next<TKey>(Dictionary<TKey, List<Exchange>> map, TKey key, object counter) where TKey : notnull
        {
            if (!map.TryGetValue(key, out var answers) || answers.Count == 0) return null;
            _answered.TryGetValue(counter, out var n);
            _answered[counter] = n + 1;
            return answers[Math.Min(n, answers.Count - 1)];
        }

        /// <summary>Stops the stream being sent; returns what is left of the packet in flight.</summary>
        private byte[]? EndStream()
        {
            var s = _stream;
            _stream = null;
            Scheduler.CancelAll();
            if (s?.PacketBytes == null) return null;
            var p = s.PacketBytes.Value;
            var remaining = (int)((p - s.Sent % p) % p);
            var tail = new List<byte>();
            for (var i = s.Next; i < s.Replies.Count && remaining > 0; i++)
            {
                var b = s.Replies[i].Bytes.Take(remaining).ToArray();
                tail.AddRange(b);
                remaining -= b.Length;
            }
            return tail.Count > 0 ? tail.ToArray() : null;
        }

        /// <summary>Every write in a trace, with what the device sent after it until the next write.</summary>
        private static List<Exchange> ExchangesOf(string trace)
        {
            var exchanges = new List<Exchange>();
            Exchange? current = null;
            long atMs = 0, callMs = 0;
            foreach (var raw in trace.Split('\n'))
            {
                var fields = raw.TrimEnd('\r').Split('\t');
                if (fields[0] == "call")
                {
                    callMs = fields.Length > 2 && long.TryParse(fields[2], NumberStyles.Integer, CultureInfo.InvariantCulture, out var t) ? t : callMs;
                    if (fields[1] == "receive" && current != null && fields.Length > 4 && fields[4].Length > 0)
                        current.Replies.Add(new Reply(Unhex(fields[4]), callMs - atMs));
                }
                else if (fields[0] == "write" && fields.Length > 1 && fields[1].Length > 0)
                {
                    current = new Exchange(fields[1]);
                    atMs = callMs;
                    exchanges.Add(current);
                }
            }
            return exchanges;
        }

        /// <summary>The length on the wire of the data packets after a start: the period at which they begin with DATA_PACKET.</summary>
        private static int? PacketLength(List<Reply> replies)
        {
            var lead = replies.Count > 0 && replies[0].Bytes.Length > 0 && replies[0].Bytes[0] == Ack ? 1 : 0;
            var data = replies.Skip(lead).SelectMany(r => r.Bytes).ToArray();
            for (var length = 4; length <= 256; length++)
            {
                var packets = data.Length / length;
                if (packets < 20) break;
                var aligned = true;
                for (var k = 0; k < Math.Min(packets, 200) && aligned; k++) aligned = data[k * length] == DataPacket;
                if (aligned) return length;
            }
            return null;
        }

        /// <summary>A stream's replies cut to a whole number of packets, so that a STOP after all of them has its ACK seen.</summary>
        private static List<Reply> WholePackets(List<Reply> replies, int lead, int? packetBytes)
        {
            if (packetBytes == null) return replies;
            var excess = (int)(replies.Skip(lead).Sum(r => (long)r.Bytes.Length) % packetBytes.Value);
            var output = replies.ToList();
            while (excess > 0 && output.Count > lead)
            {
                var last = output[output.Count - 1];
                output.RemoveAt(output.Count - 1);
                if (last.Bytes.Length > excess) output.Add(new Reply(last.Bytes.Take(last.Bytes.Length - excess).ToArray(), last.AfterMs));
                excess -= Math.Min(excess, last.Bytes.Length);
            }
            return output;
        }

        private static void Add<TKey>(Dictionary<TKey, List<Exchange>> map, TKey key, Exchange e) where TKey : notnull
        {
            if (!map.TryGetValue(key, out var list)) map[key] = list = new List<Exchange>();
            list.Add(e);
        }

        internal static string Hex(byte[] bytes) => string.Concat(bytes.Select(b => b.ToString("x2", CultureInfo.InvariantCulture)));

        internal static byte[] Unhex(string hex)
        {
            var bytes = new byte[hex.Length / 2];
            for (var i = 0; i < bytes.Length; i++) bytes[i] = Convert.ToByte(hex.Substring(2 * i, 2), 16);
            return bytes;
        }

        /// <summary>The recorded sensor's update channel: a healthy module, answering after a few milliseconds.</summary>
        private sealed class RecordedUpdateChannel : IUpdateChannel
        {
            private const byte Download = 2;
            private const byte Verify = 3;
            private const byte Abort = 7;

            private readonly RecordedSensor _sensor;
            private readonly object _gate = new object();
            private Action<int>? _onStatus;
            private List<byte> _received = new List<byte>();
            private uint _size;
            private bool _closed;

            public RecordedUpdateChannel(RecordedSensor sensor) { _sensor = sensor; }

            public Task<If820Service> OpenAsync(Action<int> onStatus, Action onLost)
            {
                lock (_gate) _onStatus = onStatus;
                return After(30, () => If820Service.Plain);
            }

            public Task<If820Service> ReconnectAsync() => After(30, () => If820Service.Plain);

            public Task WriteAsync(bool toData, byte[] bytes)
            {
                if (toData)
                {
                    lock (_gate) _received.AddRange(bytes);
                    return After(5, () => true);
                }
                var command = bytes[0];
                int? status = 0;
                lock (_gate)
                {
                    if (command == Download)
                    {
                        _size = BitConverter.ToUInt32(bytes, 1);
                        _received = new List<byte>();
                    }
                    else if (command == Verify)
                    {
                        var image = _received.ToArray();
                        status = image.Length == _size && Crc32(image) == BitConverter.ToUInt32(bytes, 1) ? 0 : 3;
                    }
                    else if (command == Abort)
                    {
                        status = null;
                    }
                }
                return After(5, () =>
                {
                    if (status == null) return true;
                    _sensor.Scheduler.Schedule(10, cancellable: false, action: () =>
                    {
                        Action<int>? onStatus;
                        lock (_gate)
                        {
                            if (_closed && command != Verify) return;
                            onStatus = _onStatus;
                        }
                        onStatus?.Invoke(status.Value);
                        // The module restarts on its new image, dropping the link.
                        if (command == Verify && status == 0)
                            _sensor.Scheduler.Schedule(50, () => _sensor.Drop("the Bluetooth module restarted on its new firmware"), cancellable: false);
                    });
                    return true;
                });
            }

            public void Drop() => _sensor.Drop("the link was dropped for the Bluetooth module's update");

            public Task CloseAsync()
            {
                lock (_gate) _closed = true;
                return Task.CompletedTask;
            }

            private Task<T> After<T>(int ms, Func<T> value)
            {
                var done = new TaskCompletionSource<T>(TaskCreationOptions.RunContinuationsAsynchronously);
                _sensor.Scheduler.Schedule(ms, () => done.TrySetResult(value()), cancellable: false);
                return done.Task;
            }

            /// <summary>CRC-32/IEEE, which VERIFY carries.</summary>
            private static uint Crc32(byte[] bytes)
            {
                var crc = 0xFFFFFFFFu;
                foreach (var b in bytes)
                {
                    crc ^= b;
                    for (var k = 0; k < 8; k++) crc = (crc & 1) != 0 ? (crc >> 1) ^ 0xEDB88320u : crc >> 1;
                }
                return crc ^ 0xFFFFFFFFu;
            }
        }
    }

    /// <summary>
    /// Runs actions after a delay, one at a time on a thread of its own, in the order they fall due
    /// (and, for the same time, the order they were scheduled): what a recorded link needs so that its
    /// replies arrive in order, as a real link's do.
    /// </summary>
    internal sealed class OrderedScheduler : IDisposable
    {
        private readonly object _gate = new object();
        private readonly SortedDictionary<(long Due, long Seq), (Action Action, bool Cancellable)> _queue =
            new SortedDictionary<(long, long), (Action, bool)>();
        private readonly Stopwatch _clock = Stopwatch.StartNew();
        private long _seq;
        private bool _disposed;
        private Thread? _thread;

        /// <param name="cancellable">Dropped by <see cref="CancelAll"/>: a link's replies are; an update channel's answers are not.</param>
        public void Schedule(long delayMs, Action action, bool cancellable = true)
        {
            lock (_gate)
            {
                if (_disposed) return;
                _queue.Add((_clock.ElapsedMilliseconds + Math.Max(0, delayMs), _seq++), (action, cancellable));
                if (_thread == null)
                {
                    _thread = new Thread(Run) { IsBackground = true, Name = "RecordedSensor" };
                    _thread.Start();
                }
                Monitor.PulseAll(_gate);
            }
        }

        /// <summary>Drops every cancellable action not yet run.</summary>
        public void CancelAll()
        {
            lock (_gate)
            {
                foreach (var key in _queue.Where(kv => kv.Value.Cancellable).Select(kv => kv.Key).ToList()) _queue.Remove(key);
                Monitor.PulseAll(_gate);
            }
        }

        public void Dispose()
        {
            lock (_gate)
            {
                _disposed = true;
                _queue.Clear();
                Monitor.PulseAll(_gate);
            }
        }

        private void Run()
        {
            while (true)
            {
                Action action;
                lock (_gate)
                {
                    while (true)
                    {
                        if (_disposed) return;
                        if (_queue.Count > 0)
                        {
                            var first = _queue.First();
                            var wait = first.Key.Due - _clock.ElapsedMilliseconds;
                            if (wait <= 0)
                            {
                                _queue.Remove(first.Key);
                                action = first.Value.Action;
                                break;
                            }
                            Monitor.Wait(_gate, (int)Math.Min(wait, int.MaxValue));
                        }
                        else
                        {
                            Monitor.Wait(_gate);
                        }
                    }
                }
                try { action(); }
                catch (Exception e) { Trace.TraceError($"RecordedSensor: a reply's callback threw: {e}"); }
            }
        }
    }
}
