using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using ShimmerResearch.HostCore.If820;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore
{
    /// <summary>What a recorded device answers, from its traces (SHIMMER_RECORDED_*).</summary>
    public enum RecordedProtocol
    {
        /// <summary>LogAndStream over Bluetooth: a Shimmer3 or Shimmer3R.</summary>
        LogAndStream = Abi.RecordedLogAndStream,
        /// <summary>The dock protocol, on a USB port (the dock traces).</summary>
        Dock = Abi.RecordedDock,
        /// <summary>A base's command port (the smart dock traces).</summary>
        SmartDock = Abi.RecordedSmartDock,
        /// <summary>A Verisense over BLE (the Verisense session traces).</summary>
        Verisense = Abi.RecordedVerisense,
    }

    /// <summary>How the recorded Bluetooth module update channel behaves: a healthy IF820's by default. A setting left null stays as it is.</summary>
    public sealed class RecordedUpdateOptions
    {
        /// <summary>A data write longer than this many bytes is never written, as on a link short of airtime; 0 for none.</summary>
        public int? StallAbove { get; set; }

        /// <summary>Each data byte takes this many milliseconds to write.</summary>
        public int? ByteDelayMs { get; set; }

        /// <summary>After the module restarts, the device reports its old version for one more connection.</summary>
        public bool? LateRestart { get; set; }

        /// <summary>The module refuses every VERIFY.</summary>
        public bool? RefuseVerify { get; set; }
    }

    /// <summary>The writes a <see cref="RecordedDevice.HoldReplies"/> holds.</summary>
    public sealed class HeldReplies
    {
        private readonly RecordedDevice _device;
        private readonly uint _id;

        internal HeldReplies(RecordedDevice device, uint id) { _device = device; _id = id; }

        /// <summary>How many writes are held, not yet answered.</summary>
        public int Held => _device.HeldCount(_id);

        /// <summary>Answers each held write, in order, as if it had just been made, unless its link has since ended; and holds no more.</summary>
        public void Release() => _device.Release(_id);
    }

    /// <summary>
    /// One device answering from conformance traces (conformance/traces), across the links a host opens
    /// to it: a Shimmer3 or Shimmer3R, a dock, a base or a Verisense, for trying a host, an app or a test
    /// with no hardware on the desk. It is the core's recorded sensor (C ABI 25, <c>recorded_*</c>,
    /// bindings/HOST.md): what it answers, and how, is the library's. This class only keeps time and
    /// moves bytes.
    /// </summary>
    /// <remarks>
    /// <para>It answers what was recorded: each write as the first trace that recorded it answered it,
    /// in turn, the last answer again after that, else as the first recorded write of its kind, else not
    /// at all. A stream is cut to whole packets, and a STOP ends it after the packet in flight. What a
    /// replay cannot give, the device keeps, across its links, as a LogAndStream device does: the link's
    /// checksum mode (each new link starts with none), its memory read back as written, its clock, its
    /// red LED, and the Bluetooth module's version after an update. A write its state takes and no
    /// recording makes is acknowledged.</para>
    /// <para>Each link (<see cref="Link"/>, a <see cref="RecordedSensor"/>) is one connection, opened
    /// once; opening another ends the one open, with no <c>onLost</c>. The test hooks
    /// (<see cref="HoldReplies"/>, <see cref="FailNext(byte[], byte[])"/>, <see cref="Push"/>,
    /// <see cref="Drop"/>) are the device's, so they last across reconnects.</para>
    /// <para>Its replies come in order on one thread of its own. Dispose of it when done: that ends
    /// every link to it.</para>
    /// <code>
    /// using var device = new RecordedDevice(traces);
    /// await using (var s = new ShimmerSession(device.Link())) { await s.OpenAsync(); await s.ToggleLedAsync(); }
    /// await using var again = new ShimmerSession(device.Link());
    /// await again.OpenAsync();   // the same device: its red LED still on
    /// </code>
    /// </remarks>
    public sealed class RecordedDevice : IDisposable
    {
        internal readonly object Gate = new object();
        internal readonly OrderedScheduler Scheduler = new OrderedScheduler();
        private readonly RecordedSensorHandle _handle;
        private readonly List<byte[]> _writes = new List<byte[]>();
        private RecordedSensor? _open;
        private RecordedUpdateChannel? _update;
        /// <summary>The update channel's open, reconnect or write being made: the UPDATE_ action that call returns is its.</summary>
        private TaskCompletionSource<If820Service>? _opening;
        private TaskCompletionSource<bool>? _writing;
        /// <summary>One more at each CANCEL: a SEND scheduled before it, and already falling due, is not delivered.</summary>
        private long _generation;
        private bool _disposed;

        /// <param name="traces">The text of each trace, the first taking precedence where two record a write.</param>
        /// <param name="name">The device's name, for showing: "Verisense (recorded)" or "Shimmer3R (recorded)" by default.</param>
        /// <param name="minReplyMs">The least time before a reply, so that none arrives inside the write that asked for it.</param>
        /// <exception cref="ArgumentException">A text that is not a trace, or a Verisense's among a Shimmer's.</exception>
        public RecordedDevice(IEnumerable<string> traces, string? name = null, int minReplyMs = 2)
        {
            if (traces == null) throw new ArgumentNullException(nameof(traces));
            Library.EnsureLoaded();
            _handle = Native.shimmer_host_core_recorded_new();
            if (_handle.IsInvalid) throw new ShimmerLibraryException("the shimmer-host-core library could not make a recorded sensor");
            try
            {
                foreach (var trace in traces)
                {
                    if (Native.shimmer_host_core_recorded_add_trace(_handle, Utf8.Z(trace ?? "")) < 0)
                        throw new ArgumentException(
                            $"not a trace the recorded sensor answers from, or a Verisense's among a Shimmer's: \"{(trace ?? "").Split('\n')[0].TrimEnd('\r')}\"",
                            nameof(traces));
                }
                Protocol = Native.shimmer_host_core_recorded_answers(_handle) switch
                {
                    Abi.RecordedDock => RecordedProtocol.Dock,
                    Abi.RecordedSmartDock => RecordedProtocol.SmartDock,
                    Abi.RecordedVerisense => RecordedProtocol.Verisense,
                    _ => RecordedProtocol.LogAndStream,
                };
                Library.Check(Native.shimmer_host_core_recorded_set_option(_handle, Abi.RecordedMinReplyMs, (ulong)Math.Max(0, minReplyMs)), "recorded sensor");
            }
            catch
            {
                _handle.Dispose();
                throw;
            }
            Name = name ?? (Protocol == RecordedProtocol.Verisense ? "Verisense (recorded)" : "Shimmer3R (recorded)");
        }

        /// <summary>The device's name, for showing.</summary>
        public string Name { get; }

        /// <summary>What it answers, from its traces.</summary>
        public RecordedProtocol Protocol { get; }

        /// <summary>Every write any of its links made, in order.</summary>
        public IReadOnlyList<byte[]> Writes { get { lock (Gate) return _writes.ToArray(); } }

        /// <summary>A link for one connection: answered afresh, with no link checksum, the device's state kept.</summary>
        public RecordedSensor Link() => new RecordedSensor(this, ownsDevice: false);

        /// <summary>
        /// Holds the answers to every write that starts with <paramref name="match"/> (a byte, the write's
        /// first: a LogAndStream opcode, a Verisense request's header; or the bytes it starts with) from now
        /// until released, whichever link makes it: the write is taken, and answered only on
        /// <see cref="HeldReplies.Release"/>, if its link is still open.
        /// </summary>
        public HeldReplies HoldReplies(params byte[] match)
        {
            if (match == null || match.Length == 0) throw new ArgumentException("a hold matches at least one byte", nameof(match));
            lock (Gate)
            {
                ThrowIfDisposed();
                return new HeldReplies(this, Native.shimmer_host_core_recorded_hold(_handle, match, (uint)match.Length));
            }
        }

        /// <summary>
        /// Answers the next write that starts with <paramref name="match"/> with <paramref name="reply"/>
        /// instead of its recording, which is left for the write after it: a NACK, a reply cut short,
        /// another property's. Once. On LogAndStream the reply is a frame given without the link's
        /// checksum, which the device adds.
        /// </summary>
        public void FailNext(byte[] match, byte[] reply)
        {
            if (match == null || match.Length == 0) throw new ArgumentException("a match is at least one byte", nameof(match));
            if (reply == null) throw new ArgumentNullException(nameof(reply));
            lock (Gate)
            {
                ThrowIfDisposed();
                Library.Check(Native.shimmer_host_core_recorded_fail_next(_handle, match, (uint)match.Length, reply, (uint)reply.Length), "recorded sensor");
            }
        }

        /// <summary>Answers the next write whose first byte is <paramref name="opcode"/> with <paramref name="reply"/> (<see cref="FailNext(byte[], byte[])"/>).</summary>
        public void FailNext(byte opcode, byte[] reply) => FailNext(new[] { opcode }, reply);

        /// <summary>
        /// The device sends these bytes now, unasked: a status push, an event record. On LogAndStream
        /// they are a frame without the link's checksum, which the device adds. Nothing if no link is open.
        /// </summary>
        public void Push(params byte[] bytes)
        {
            if (bytes == null) throw new ArgumentNullException(nameof(bytes));
            lock (Gate)
            {
                ThrowIfDisposed();
                Library.Check(Native.shimmer_host_core_recorded_push(_handle, bytes, (uint)bytes.Length, Now()), "recorded sensor");
                CarryOut();
            }
        }

        /// <summary>Drops the open link, as a device going out of range would: its <c>onLost</c> gets the reason, and writes fail. False if none is open.</summary>
        public bool Drop(string reason = "the link dropped")
        {
            lock (Gate)
            {
                if (_disposed || _open == null) return false;
                Library.Check(Native.shimmer_host_core_recorded_drop(_handle, Utf8.Z(reason ?? "the link dropped")), "recorded sensor");
                CarryOut();
                return true;
            }
        }

        /// <summary>What the Bluetooth module reports after an update has been verified and it has restarted.</summary>
        public void SetVersionAfterUpdate(string text)
        {
            if (text == null) throw new ArgumentNullException(nameof(text));
            lock (Gate)
            {
                ThrowIfDisposed();
                Library.Check(Native.shimmer_host_core_recorded_set_version_after_update(_handle, Utf8.Z(text)), "recorded sensor");
            }
        }

        /// <summary>How the module update channel behaves: each setting given changes, the rest stay.</summary>
        public void SetUpdateOptions(RecordedUpdateOptions options)
        {
            if (options == null) throw new ArgumentNullException(nameof(options));
            lock (Gate)
            {
                ThrowIfDisposed();
                Set(Abi.RecordedUpdateStallAbove, options.StallAbove);
                Set(Abi.RecordedUpdateByteDelayMs, options.ByteDelayMs);
                Set(Abi.RecordedUpdateLateRestart, options.LateRestart == null ? (int?)null : options.LateRestart.Value ? 1 : 0);
                Set(Abi.RecordedUpdateRefuseVerify, options.RefuseVerify == null ? (int?)null : options.RefuseVerify.Value ? 1 : 0);
            }

            void Set(int option, int? value)
            {
                if (value != null)
                    Library.Check(Native.shimmer_host_core_recorded_set_option(_handle, option, (ulong)Math.Max(0, value.Value)), "recorded sensor");
            }
        }

        /// <summary>Frees the core's device and stops its replies: every link to it is over.</summary>
        public void Dispose()
        {
            lock (Gate)
            {
                if (_disposed) return;
                _disposed = true;
                _open?.Ended();
                _open = null;
                Scheduler.Dispose();
                _handle.Dispose();
            }
        }

        // --- What its links and update channels call --------------------------------------------------

        /// <summary>A link opens: the one open before it is over. Under Gate.</summary>
        internal void Opened(RecordedSensor link)
        {
            ThrowIfDisposed();
            if (_open != null && _open != link)
            {
                _open.Ended();
                _generation++;
                Scheduler.CancelAll();
            }
            _open = link;
            Library.Check(Native.shimmer_host_core_recorded_open(_handle, Now()), "recorded sensor");
            CarryOut();
        }

        /// <summary>A link writes. Under Gate.</summary>
        internal void Written(RecordedSensor link, byte[] bytes)
        {
            if (_disposed || _open != link) throw new IOException("the link is closed");
            _writes.Add((byte[])bytes.Clone());
            var code = Native.shimmer_host_core_recorded_write(_handle, bytes, (uint)bytes.Length, Now());
            if (code == Abi.ErrorRefused) throw new IOException("the link is closed");
            Library.Check(code, "recorded sensor");
            CarryOut();
        }

        /// <summary>A link closes. Under Gate.</summary>
        internal void Closed(RecordedSensor link)
        {
            if (_disposed || _open != link) return;
            _open = null;
            Library.Check(Native.shimmer_host_core_recorded_close(_handle), "recorded sensor");
            CarryOut();
        }

        /// <summary>Whether this link is the one open. Under Gate.</summary>
        internal bool IsOpen(RecordedSensor link) => !_disposed && _open == link;

        internal int HeldCount(uint hold)
        {
            lock (Gate) return _disposed ? 0 : (int)Native.shimmer_host_core_recorded_held(_handle, hold);
        }

        internal void Release(uint hold)
        {
            lock (Gate)
            {
                if (_disposed) return;
                Library.Check(Native.shimmer_host_core_recorded_release(_handle, hold, Now()), "recorded sensor");
                CarryOut();
            }
        }

        /// <summary>The update channel opens, or opens again after a stall (<paramref name="reconnect"/>): completes once the device says so.</summary>
        internal Task<If820Service> UpdateOpen(RecordedUpdateChannel channel, bool reconnect)
        {
            var opening = new TaskCompletionSource<If820Service>(TaskCreationOptions.RunContinuationsAsynchronously);
            lock (Gate)
            {
                ThrowIfDisposed();
                _update = channel;
                _opening = opening;
                try
                {
                    Library.Check(reconnect
                        ? Native.shimmer_host_core_recorded_update_reconnect(_handle, Now())
                        : Native.shimmer_host_core_recorded_update_open(_handle, Now()), "recorded sensor");
                    CarryOut();
                }
                finally
                {
                    _opening = null;
                }
            }
            return opening.Task;
        }

        /// <summary>A write to the update channel: completes once the device has written it; never, for one it stalls on.</summary>
        internal Task UpdateWrite(bool toData, byte[] bytes)
        {
            var writing = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
            lock (Gate)
            {
                ThrowIfDisposed();
                _writing = writing;
                try
                {
                    Library.Check(Native.shimmer_host_core_recorded_update_write(_handle, toData ? 1 : 0, bytes, (uint)bytes.Length, Now()), "recorded sensor");
                    CarryOut();
                }
                finally
                {
                    _writing = null;
                }
            }
            return writing.Task;
        }

        internal void UpdateClose(RecordedUpdateChannel channel)
        {
            lock (Gate)
            {
                if (_disposed) return;
                Library.Check(Native.shimmer_host_core_recorded_update_close(_handle), "recorded sensor");
                if (_update == channel) _update = null;
            }
        }

        // --- The core's actions ----------------------------------------------------------------------

        /// <summary>Carries out what the device does, in order: every action the last call returned. Under Gate.</summary>
        private void CarryOut()
        {
            for (var kind = Native.shimmer_host_core_recorded_next_action(_handle);
                 kind != Abi.RecordedActionNone;
                 kind = Native.shimmer_host_core_recorded_next_action(_handle))
            {
                var after = (long)Math.Min(Native.shimmer_host_core_recorded_action_after_ms(_handle), (ulong)int.MaxValue);
                switch (kind)
                {
                    case Abi.RecordedActionSend:
                    {
                        var id = Native.shimmer_host_core_recorded_action_id(_handle);
                        byte[] bytes;
                        unsafe
                        {
                            var p = Native.shimmer_host_core_recorded_action_bytes(_handle, out var len);
                            bytes = Utf8.Bytes(p, len);
                        }
                        var link = _open;
                        var generation = _generation;
                        if (link != null) Scheduler.Schedule(after, () => Deliver(link, generation, id, bytes));
                        break;
                    }
                    case Abi.RecordedActionCancel:
                        _generation++;
                        Scheduler.CancelAll();
                        break;
                    case Abi.RecordedActionLost:
                    {
                        var reason = ReasonOf();
                        var link = _open;
                        _open = null;
                        link?.Lost(reason);
                        break;
                    }
                    case Abi.RecordedActionDropAfter:
                    {
                        var reason = ReasonOf();
                        Scheduler.Schedule(after, () => Drop(reason), cancellable: false);
                        break;
                    }
                    case Abi.RecordedActionUpdateOpened:
                    {
                        var opening = _opening;
                        _opening = null;
                        Scheduler.Schedule(after, () => opening?.TrySetResult(If820Service.Plain), cancellable: false);
                        break;
                    }
                    case Abi.RecordedActionUpdateWritten:
                    {
                        var writing = _writing;
                        _writing = null;
                        Scheduler.Schedule(after, () => writing?.TrySetResult(true), cancellable: false);
                        break;
                    }
                    case Abi.RecordedActionUpdateStatus:
                    {
                        var channel = _update;
                        var status = Native.shimmer_host_core_recorded_action_status(_handle);
                        Scheduler.Schedule(after, () => channel?.Status(status), cancellable: false);
                        break;
                    }
                }
            }
        }

        /// <summary>A SEND falls due: reported sent, then delivered; not if cancelled, or its link has ended, since.</summary>
        private void Deliver(RecordedSensor link, long generation, uint id, byte[] bytes)
        {
            Action<byte[]>? onBytes;
            lock (Gate)
            {
                if (_disposed || generation != _generation || _open != link) return;
                // Reported sent as it goes, before the host has it: a STOP made in answer then finds the
                // stream where it got to.
                Library.Check(Native.shimmer_host_core_recorded_sent(_handle, id), "recorded sensor");
                CarryOut();
                onBytes = link.OnBytes;
            }
            onBytes?.Invoke(bytes);
        }

        private string ReasonOf()
        {
            var text = Utf8.Read(Native.shimmer_host_core_recorded_action_text(_handle));
            return string.IsNullOrEmpty(text) ? "the link dropped" : text!;
        }

        private static ulong Now() => (ulong)Math.Max(0, Library.MonotonicMs());

        private void ThrowIfDisposed()
        {
            if (_disposed) throw new ObjectDisposedException(nameof(RecordedDevice));
        }
    }

    /// <summary>
    /// A link to a recorded device (<see cref="RecordedDevice"/>) for one connection: an
    /// <see cref="ILink"/> for trying a host, an app or a test with no hardware on the desk
    /// (bindings/HOST.md, the Recorded link).
    /// </summary>
    /// <remarks>
    /// <para><c>new RecordedSensor(traces)</c> is a device of its own and its first link, for a host that
    /// connects once: disposing of the link disposes of the device. <see cref="Reconnect"/> (or
    /// <see cref="RecordedDevice.Link"/>) makes a new link to the same device, which keeps its state across
    /// them: what was written to its memory, its clock, its red LED and its test hooks.</para>
    /// <para>It answers what was recorded, as the core's recorded sensor does (C ABI 25,
    /// <see cref="RecordedDevice"/>): each write as the first trace that recorded it answered it, in
    /// turn, the last answer again after that, else as the first recorded write of its kind, else not at
    /// all.</para>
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

        /// <summary>The recorded sensor Shimmer Capture offers, from the traces in <paramref name="tracesDirectory"/>
        /// (conformance/traces, each in its family's folder, or a folder of them all).</summary>
        public static RecordedSensor ForCapture(string tracesDirectory, string name = "Shimmer3R-2F31 (recorded)") =>
            new RecordedSensor(CaptureTraces.Select(t => File.ReadAllText(FindTrace(tracesDirectory, t))), name);

        /// <summary>A trace's file by its name, in <paramref name="directory"/> or a folder under it.</summary>
        private static string FindTrace(string directory, string name) =>
            Directory.EnumerateFiles(directory, name + ".trace", SearchOption.AllDirectories).FirstOrDefault()
                ?? throw new FileNotFoundException($"no trace {name} in {directory}");

        private readonly bool _ownsDevice;
        private readonly List<byte[]> _writes = new List<byte[]>();
        private Action<string>? _onLost;
        private bool _opened;
        private bool _closed;
        private bool _closedByHost;

        /// <summary>A device of its own, answering from <paramref name="traces"/>, and its first link.</summary>
        /// <param name="traces">The text of each trace, the first taking precedence where two record a write.</param>
        /// <param name="name">The device's name, for showing.</param>
        /// <param name="minReplyMs">The least time before a reply, so that none arrives inside the write that asked for it.</param>
        public RecordedSensor(IEnumerable<string> traces, string name = "Shimmer3R (recorded)", int minReplyMs = 2)
            : this(new RecordedDevice(traces, name, minReplyMs), ownsDevice: true)
        {
        }

        internal RecordedSensor(RecordedDevice device, bool ownsDevice)
        {
            Device = device;
            _ownsDevice = ownsDevice;
        }

        /// <summary>The device it is a link to.</summary>
        public RecordedDevice Device { get; }

        public string Name => Device.Name;

        public string Description => "Recorded";

        /// <summary>What it answers, from its traces.</summary>
        public RecordedProtocol Protocol => Device.Protocol;

        /// <summary>Every write the host made on this link, in order.</summary>
        public IReadOnlyList<byte[]> Writes { get { lock (Device.Gate) return _writes.ToArray(); } }

        /// <summary>Where the bytes the device sends go, while the link is open. Under the device's Gate.</summary>
        internal Action<byte[]>? OnBytes { get; private set; }

        public Task OpenAsync(Action<byte[]> onBytes, Action<string> onLost, CancellationToken cancellationToken = default)
        {
            lock (Device.Gate)
            {
                if (_opened) return Task.FromException(new InvalidOperationException("a link is opened once"));
                if (_closed) return Task.FromException(new InvalidOperationException("the link is closed"));
                _opened = true;
                OnBytes = onBytes;
                _onLost = onLost;
                try
                {
                    Device.Opened(this);
                }
                catch (Exception e)
                {
                    _closed = true;
                    OnBytes = null;
                    return Task.FromException(e);
                }
            }
            return Task.CompletedTask;
        }

        public Task WriteAsync(byte[] bytes)
        {
            if (bytes == null) return Task.FromException(new ArgumentNullException(nameof(bytes)));
            lock (Device.Gate)
            {
                if (_closed || !_opened) return Task.FromException(new IOException("the link is closed"));
                _writes.Add((byte[])bytes.Clone());
                try
                {
                    Device.Written(this, bytes);
                }
                catch (Exception e)
                {
                    return Task.FromException(e);
                }
            }
            return Task.CompletedTask;
        }

        public Task CloseAsync()
        {
            lock (Device.Gate)
            {
                _closedByHost = true;
                if (_closed) return Task.CompletedTask;
                _closed = true;
                OnBytes = null;
                try
                {
                    Device.Closed(this);
                }
                catch (Exception e)
                {
                    return Task.FromException(e);
                }
            }
            return Task.CompletedTask;
        }

        /// <summary>Closes the link; and, for a sensor made from traces, disposes of its device.</summary>
        public void Dispose()
        {
            CloseAsync();
            if (_ownsDevice) Device.Dispose();
        }

        /// <summary>A new link to the same device, for the host's next connection: the device's state and hooks kept (<see cref="RecordedDevice.Link"/>).</summary>
        public RecordedSensor Reconnect() => Device.Link();

        /// <summary>
        /// A Bluetooth module update channel answering as a healthy IF820 would (bindings/CAPTURE.md):
        /// any image taken, checked against VERIFY's CRC-32, and after a good VERIFY the module restarts,
        /// which drops the link. <see cref="SetUpdateOptions"/> makes it less healthy.
        /// </summary>
        public IUpdateChannel? ModuleUpdate() => new RecordedUpdateChannel(Device);

        /// <summary>The link drops, as a device going out of range would: <c>onLost</c>, once, and writes fail.</summary>
        public void Drop(string reason = "the link dropped")
        {
            lock (Device.Gate)
            {
                if (Device.IsOpen(this)) Device.Drop(reason);
                else if (!_opened) _closed = true; // never opened, and now never will be
            }
        }

        /// <summary>Holds the answers to the writes matching <paramref name="match"/> until released (<see cref="RecordedDevice.HoldReplies"/>).</summary>
        public HeldReplies HoldReplies(params byte[] match) => Device.HoldReplies(match);

        /// <summary>Answers the next write matching <paramref name="match"/> with <paramref name="reply"/> (<see cref="RecordedDevice.FailNext(byte[], byte[])"/>).</summary>
        public void FailNext(byte[] match, byte[] reply) => Device.FailNext(match, reply);

        /// <summary>Answers the next write whose first byte is <paramref name="opcode"/> with <paramref name="reply"/> (<see cref="RecordedDevice.FailNext(byte[], byte[])"/>).</summary>
        public void FailNext(byte opcode, byte[] reply) => Device.FailNext(opcode, reply);

        /// <summary>The device sends these bytes now, unasked (<see cref="RecordedDevice.Push"/>).</summary>
        public void Push(params byte[] bytes) => Device.Push(bytes);

        /// <summary>What the Bluetooth module reports after an update (<see cref="RecordedDevice.SetVersionAfterUpdate"/>).</summary>
        public void SetVersionAfterUpdate(string text) => Device.SetVersionAfterUpdate(text);

        /// <summary>How the module update channel behaves (<see cref="RecordedDevice.SetUpdateOptions"/>).</summary>
        public void SetUpdateOptions(RecordedUpdateOptions options) => Device.SetUpdateOptions(options);

        /// <summary>The device dropped the link: <c>onLost</c> on the device's thread, after what it has sent, unless the host has closed the link by then. Under the device's Gate.</summary>
        internal void Lost(string reason)
        {
            if (_closed) return;
            _closed = true;
            OnBytes = null;
            var onLost = _onLost;
            Device.Scheduler.Schedule(0, () =>
            {
                lock (Device.Gate)
                {
                    if (_closedByHost) return;
                }
                onLost?.Invoke(reason);
            }, cancellable: false);
        }

        /// <summary>Another link to the device opened, or the device was disposed of: this one is over, with no <c>onLost</c>. Under the device's Gate.</summary>
        internal void Ended()
        {
            _closed = true;
            OnBytes = null;
        }
    }

    /// <summary>The recorded device's Bluetooth module update channel: the core's module, on the device's thread.</summary>
    internal sealed class RecordedUpdateChannel : IUpdateChannel
    {
        private readonly RecordedDevice _device;
        private Action<int>? _onStatus;
        private bool _closed;

        public RecordedUpdateChannel(RecordedDevice device) { _device = device; }

        public Task<If820Service> OpenAsync(Action<int> onStatus, Action onLost)
        {
            lock (_device.Gate)
            {
                _onStatus = onStatus;
                _closed = false;
            }
            return Call(() => _device.UpdateOpen(this, reconnect: false));
        }

        public Task<If820Service> ReconnectAsync() => Call(() => _device.UpdateOpen(this, reconnect: true));

        public Task WriteAsync(bool toData, byte[] bytes)
        {
            try
            {
                return _device.UpdateWrite(toData, bytes);
            }
            catch (Exception e)
            {
                return Task.FromException(e);
            }
        }

        public void Drop() => _device.Drop("the link was dropped for the Bluetooth module's update");

        public Task CloseAsync()
        {
            lock (_device.Gate) _closed = true;
            try
            {
                _device.UpdateClose(this);
            }
            catch (Exception e)
            {
                return Task.FromException(e);
            }
            return Task.CompletedTask;
        }

        /// <summary>A status from the module, on the device's thread; none once the channel is closed.</summary>
        internal void Status(int status)
        {
            Action<int>? onStatus;
            lock (_device.Gate)
            {
                if (_closed) return;
                onStatus = _onStatus;
            }
            onStatus?.Invoke(status);
        }

        /// <summary>A call into the device, its failure a failed task rather than a throw.</summary>
        private static Task<T> Call<T>(Func<Task<T>> call)
        {
            try
            {
                return call();
            }
            catch (Exception e)
            {
                return Task.FromException<T>(e);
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

        /// <param name="cancellable">Dropped by <see cref="CancelAll"/>: a link's replies are; its loss, a delayed drop and an update channel's news are not.</param>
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
