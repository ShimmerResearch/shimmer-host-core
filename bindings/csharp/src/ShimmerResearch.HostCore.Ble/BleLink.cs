using System;
using System.Collections.Generic;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using ShimmerResearch.HostCore.If820;

namespace ShimmerResearch.HostCore.Ble
{
    /// <summary>
    /// A Shimmer3 or Shimmer3R over BLE (bindings/HOST.md): its serial service, found among those the
    /// device offers rather than from its name, subscribed to notifications; data out as writes without
    /// response, each no longer than the link carries. The Shimmer3R's IF820 offers Infineon's CYSPP, the
    /// Shimmer3's RN4678 Microchip's transparent UART; both carry the LogAndStream bytes as Bluetooth
    /// Classic does.
    /// </summary>
    /// <remarks>
    /// <code>
    /// var ble = new WinRtBle();                                   // Windows
    /// var found = await ble.ScanAsync(TimeSpan.FromSeconds(8));   // the Shimmers advertising
    /// await using var session = new ShimmerSession(new BleLink(ble, found[0].Address, found[0].Name));
    /// await session.OpenAsync();
    /// </code>
    /// </remarks>
    public sealed class BleLink : ILink, IKeepAliveLink
    {
        /// <summary>BLE does not slow when it is left quiet: a session runs it without the keep-alive.</summary>
        public bool KeepAlive => false;

        /// <summary>The opcode and handle in each ATT packet, out of the MTU.</summary>
        public const int AttHeader = 3;
        /// <summary>What one write without response carries on the smallest MTU (23).</summary>
        public const int MinWrite = 20;

        private readonly object _gate = new object();
        private readonly IBleCentral _central;
        private readonly int _openTimeoutMs;
        private readonly int _retryMs;
        private readonly Action<string> _log;
        private IBleConnection? _connection;
        private Action<string>? _onLost;
        private bool _opened;
        private bool _closed;
        private bool _lostSent;
        /// <summary>The update channel's own hearing of a loss.</summary>
        internal Action? UpdateLost;

        /// <param name="address">The device's address ("E8:CB:ED:5A:2F:31"), or the platform's id for it.</param>
        /// <param name="name">Its advertised name, for showing; the address if not given.</param>
        /// <param name="openTimeoutMs">How long opening keeps trying: a device can take a few seconds after one link closes to take the next.</param>
        /// <param name="log">Hears of retries and of what the link could not do (best effort).</param>
        public BleLink(IBleCentral central, string address, string? name = null, int openTimeoutMs = 45000, int retryMs = 5000, Action<string>? log = null)
        {
            _central = central;
            Address = address;
            Name = name ?? address;
            _openTimeoutMs = openTimeoutMs;
            _retryMs = retryMs;
            _log = log ?? (_ => { });
        }

        public string Name { get; }

        public string Address { get; }

        /// <summary>"BLE" until open; then "BLE, MTU 515", with the connection interval where the platform gives it.</summary>
        public string Description
        {
            get
            {
                var c = Connection;
                if (c == null) return "BLE";
                var interval = c.ConnectionIntervalMs;
                return $"BLE, MTU {c.Mtu}" + (interval == null ? "" : $", {interval.Value:0.##} ms");
            }
        }

        /// <summary>The serial service in use, once open.</summary>
        public GattProfile? Profile { get; private set; }

        /// <summary>What one write without response carries, once open: longer writes go in pieces.</summary>
        public int WriteSize { get; private set; } = MinWrite;

        /// <summary>Values on CYSPP's RX flow characteristic.</summary>
        public int FlowIndications { get; private set; }

        internal IBleConnection? Connection { get { lock (_gate) return _connection; } }

        internal IBleCentral Central => _central;

        /// <summary>
        /// Connects, finds the device's serial service and subscribes to it. An attempt that fails is
        /// closed and tried again, for up to the open timeout: while Windows still holds a link for a
        /// process that ended it withholds the service, and a device can take a few seconds after one
        /// link closes to take the next.
        /// </summary>
        /// <exception cref="IOException">The link never opened; the message says why.</exception>
        public async Task OpenAsync(Action<byte[]> onBytes, Action<string> onLost, CancellationToken cancellationToken = default)
        {
            lock (_gate)
            {
                if (_opened) throw new InvalidOperationException("a link is opened once");
                if (_closed) throw new InvalidOperationException("the link is closed");
                _opened = true;
                _onLost = onLost;
            }
            var giveUp = DateTime.UtcNow.AddMilliseconds(_openTimeoutMs);
            while (true)
            {
                cancellationToken.ThrowIfCancellationRequested();
                IBleConnection? c = null;
                string why;
                try
                {
                    c = await _central.ConnectAsync(Address, cancellationToken).ConfigureAwait(false);
                    var profile = GattProfile.Of(c.Services);
                    if (profile != null)
                    {
                        await c.SubscribeAsync(profile.Service, profile.Notify, onBytes).ConfigureAwait(false);
                        if (profile.Flow != null)
                        {
                            try
                            {
                                await c.SubscribeAsync(profile.Service, profile.Flow.Value, _ => FlowIndications++).ConfigureAwait(false);
                            }
                            catch (Exception e)
                            {
                                _log($"not subscribed to {profile.Name}'s RX flow: {e.Message}");
                            }
                        }
                        var size = c.MaxWriteWithoutResponse(profile.Service, profile.Write);
                        bool closed;
                        lock (_gate)
                        {
                            closed = _closed;
                            if (!closed)
                            {
                                _connection = c;
                                Profile = profile;
                                WriteSize = Math.Max(MinWrite, size > 0 ? size : c.Mtu - AttHeader);
                            }
                        }
                        if (closed)
                        {
                            await Quietly(c.DisconnectAsync()).ConfigureAwait(false);
                            c.Dispose();
                            throw new InvalidOperationException("the link was closed while it opened");
                        }
                        c.Disconnected += Lost;
                        if (!c.IsConnected) Lost();
                        return;
                    }
                    why = "neither serial service is offered (Windows withholds it while it holds an earlier link)";
                }
                catch (InvalidOperationException) { throw; }
                catch (OperationCanceledException) { throw; }
                catch (Exception e)
                {
                    why = $"{e.GetType().Name}: {e.Message}";
                }
                if (c != null)
                {
                    await Quietly(c.DisconnectAsync()).ConfigureAwait(false);
                    c.Dispose();
                }
                if (DateTime.UtcNow >= giveUp) throw new IOException(why);
                _log($"{why}; trying again in {_retryMs / 1000.0:0.#} s");
                await Task.Delay(_retryMs, cancellationToken).ConfigureAwait(false);
            }
        }

        /// <summary>
        /// One protocol write, in pieces of at most <see cref="WriteSize"/> bytes, in order: a write without
        /// response longer than the link carries is refused or cut short. The firmware reads the pieces as
        /// one stream, as it reads Bluetooth Classic.
        /// </summary>
        public async Task WriteAsync(byte[] bytes)
        {
            IBleConnection c;
            GattProfile profile;
            int step;
            lock (_gate)
            {
                if (_closed || _lostSent) throw new IOException("the link is closed");
                c = _connection ?? throw new InvalidOperationException("the link is not open");
                profile = Profile!;
                step = WriteSize;
            }
            for (var i = 0; i < bytes.Length; i += step)
            {
                var piece = new byte[Math.Min(step, bytes.Length - i)];
                Buffer.BlockCopy(bytes, i, piece, 0, piece.Length);
                await c.WriteAsync(profile.Service, profile.Write, piece, false).ConfigureAwait(false);
            }
        }

        /// <summary>Ends the link; <c>onLost</c> is not called. Closing again does nothing.</summary>
        public async Task CloseAsync()
        {
            IBleConnection? c;
            lock (_gate)
            {
                if (_closed) return;
                _closed = true;
                c = _connection;
                _connection = null;
            }
            if (c == null) return;
            c.Disconnected -= Lost;
            await Quietly(c.DisconnectAsync()).ConfigureAwait(false);
            c.Dispose();
        }

        /// <summary>The Bluetooth module's update channel on this device (bindings/HOST.md), for a Shimmer3R.</summary>
        public IUpdateChannel? ModuleUpdate() => new BleUpdateChannel(this);

        /// <summary>Disconnects the device at the update's asking: the link is lost, and says so.</summary>
        internal void DropForUpdate()
        {
            var c = Connection;
            if (c == null) return;
            c.Disconnected -= Lost;
            _ = Task.Run(async () =>
            {
                await Quietly(c.DisconnectAsync()).ConfigureAwait(false);
                Lost();
            });
        }

        /// <summary>The link dropped: the update hears it, then the session, once, and never after a close.</summary>
        private void Lost()
        {
            Action<string>? onLost;
            Action? updateLost;
            lock (_gate)
            {
                updateLost = UpdateLost;
                if (_closed || _lostSent) onLost = null;
                else
                {
                    _lostSent = true;
                    onLost = _onLost;
                }
            }
            updateLost?.Invoke();
            onLost?.Invoke("the BLE link was lost");
        }

        internal static async Task Quietly(Task work)
        {
            try { await work.ConfigureAwait(false); }
            catch { /* best effort */ }
        }
    }

    /// <summary>
    /// A Shimmer3R's Bluetooth module update channel over BLE: Infineon's OTA firmware upgrade service,
    /// beside the serial service on the same connection (bindings/HOST.md). It only reaches the service;
    /// <see cref="LogAndStream.ShimmerSession.UpdateModuleAsync"/> runs the library's update over it. Each open or
    /// reconnect is numbered: one that finishes after a later one began, or after the channel was dropped
    /// or closed, passes nothing on. One update at a time per device, in the process.
    /// </summary>
    public sealed class BleUpdateChannel : IUpdateChannel
    {
        private static readonly HashSet<string> Leased = new HashSet<string>();

        private readonly object _gate = new object();
        private readonly BleLink _link;
        private IBleConnection? _connection;
        private Guid _service;
        private bool _ownConnection;
        private bool _leased;
        private int _generation;
        private Action<int>? _onStatus;
        private Action? _onLost;
        private bool _dropped;
        private bool _closed;

        internal BleUpdateChannel(BleLink link) { _link = link; }

        public async Task<If820Service> OpenAsync(Action<int> onStatus, Action onLost)
        {
            var c = _link.Connection;
            if (c == null || !c.IsConnected) throw new UpdateChannelException("the device is not connected", true);
            int generation;
            lock (_gate)
            {
                if (!_leased)
                {
                    lock (Leased)
                    {
                        if (!Leased.Add(_link.Address)) throw new UpdateChannelException("another update of this device's Bluetooth module is running", false);
                    }
                    _leased = true;
                }
                _onStatus = onStatus;
                _onLost = onLost;
                generation = ++_generation;
            }
            _link.UpdateLost = () => Lost(generation);
            return await Attach(c, generation).ConfigureAwait(false);
        }

        public async Task<If820Service> ReconnectAsync()
        {
            int generation;
            lock (_gate)
            {
                if (_closed) throw new UpdateChannelException("the update channel is closed", false);
                generation = ++_generation;
                _dropped = false;
            }
            IBleConnection c;
            try
            {
                c = await _link.Central.ConnectAsync(_link.Address).ConfigureAwait(false);
            }
            catch (Exception e)
            {
                throw new UpdateChannelException($"reconnecting: {e.Message}", true);
            }
            bool stale;
            lock (_gate) stale = generation != _generation || _closed;
            if (stale)
            {
                await BleLink.Quietly(c.DisconnectAsync()).ConfigureAwait(false);
                c.Dispose();
                throw new UpdateChannelException("given up: a later attempt, or the update ended", true);
            }
            c.Disconnected += () => Lost(generation);
            lock (_gate) _ownConnection = true;
            return await Attach(c, generation).ConfigureAwait(false);
        }

        private async Task<If820Service> Attach(IBleConnection c, int generation)
        {
            If820Service kind;
            Guid service;
            if (Has(c, ShimmerGatt.If820UpdateService)) { kind = If820Service.Plain; service = ShimmerGatt.If820UpdateService; }
            else if (Has(c, ShimmerGatt.If820SecureUpdateService)) { kind = If820Service.Secure; service = ShimmerGatt.If820SecureUpdateService; }
            else throw new UpdateChannelException("the device has no Bluetooth module update service", false);

            void OnValue(byte[] data)
            {
                Action<int>? onStatus;
                lock (_gate) onStatus = generation == _generation && !_closed && data.Length > 0 ? _onStatus : null;
                onStatus?.Invoke(data[0]);
            }

            try
            {
                await c.SubscribeAsync(service, ShimmerGatt.If820ControlPoint, OnValue).ConfigureAwait(false);
            }
            catch (Exception e)
            {
                throw new UpdateChannelException($"subscribing to the update control point: {e.Message}", true);
            }
            bool stale;
            lock (_gate)
            {
                stale = generation != _generation || _closed;
                if (!stale)
                {
                    _connection = c;
                    _service = service;
                }
            }
            if (stale)
            {
                await BleLink.Quietly(c.UnsubscribeAsync(service, ShimmerGatt.If820ControlPoint)).ConfigureAwait(false);
                throw new UpdateChannelException("given up: a later attempt, or the update ended", true);
            }
            return kind;
        }

        public Task WriteAsync(bool toData, byte[] bytes)
        {
            IBleConnection? c;
            Guid service;
            lock (_gate)
            {
                c = _closed ? null : _connection;
                service = _service;
            }
            if (c == null) return Task.FromException(new UpdateChannelException("the update channel is not open", true));
            return c.WriteAsync(service, toData ? ShimmerGatt.If820Data : ShimmerGatt.If820ControlPoint, bytes, true);
        }

        public void Drop()
        {
            IBleConnection? c;
            bool own;
            lock (_gate)
            {
                _generation++;
                _dropped = true;
                c = _connection;
                _connection = null;
                own = _ownConnection;
            }
            if (!own)
            {
                // The link's own connection: the link is lost at the update's asking, and says so.
                _link.DropForUpdate();
            }
            else if (c != null)
            {
                _ = Task.Run(async () => { await BleLink.Quietly(c.DisconnectAsync()).ConfigureAwait(false); c.Dispose(); });
            }
        }

        public async Task CloseAsync()
        {
            IBleConnection? c;
            Guid service;
            bool own, leased;
            lock (_gate)
            {
                if (_closed) return;
                _closed = true;
                _generation++;
                c = _connection;
                _connection = null;
                service = _service;
                own = _ownConnection;
                leased = _leased;
                _leased = false;
            }
            _link.UpdateLost = null;
            if (c != null)
            {
                await BleLink.Quietly(c.UnsubscribeAsync(service, ShimmerGatt.If820ControlPoint)).ConfigureAwait(false);
                if (own)
                {
                    await BleLink.Quietly(c.DisconnectAsync()).ConfigureAwait(false);
                    c.Dispose();
                }
            }
            if (leased) lock (Leased) Leased.Remove(_link.Address);
        }

        private void Lost(int generation)
        {
            Action? onLost;
            lock (_gate)
            {
                if (generation != _generation || _dropped || _closed) return;
                _dropped = true;
                onLost = _onLost;
            }
            onLost?.Invoke();
        }

        private static bool Has(IBleConnection c, Guid service)
        {
            foreach (var s in c.Services) if (s == service) return true;
            return false;
        }
    }
}
