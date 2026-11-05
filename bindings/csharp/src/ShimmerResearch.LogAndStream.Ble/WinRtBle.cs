#if WINDOWS
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices.WindowsRuntime;
using System.Threading;
using System.Threading.Tasks;
using Windows.Devices.Bluetooth;
using Windows.Devices.Bluetooth.Advertisement;
using Windows.Devices.Bluetooth.GenericAttributeProfile;
using Windows.Foundation.Metadata;

namespace ShimmerResearch.LogAndStream.Ble
{
    /// <summary>
    /// Windows' own Bluetooth stack (WinRT, Windows 10 2004 or later) as a BLE central: a scan for the
    /// Shimmers advertising, and connections for <see cref="BleLink"/>.
    /// </summary>
    public sealed class WinRtBle : IBleCentral
    {
        /// <param name="shortInterval">
        /// On Windows 11, ask for Windows' throughput-optimized connection parameters (a 15 ms interval)
        /// and hold the request while connected, as the Python binding and shimmerble do. Measured on a
        /// Shimmer3R at 51.2 Hz: samples at most 29 ms late, against up to 270 ms on the interval Windows
        /// chose. Windows 10 has no such call, and the link works without it.
        /// </param>
        public WinRtBle(bool shortInterval = true) { ShortInterval = shortInterval; }

        public bool ShortInterval { get; }

        /// <summary>
        /// The Shimmers advertising, each once, strongest first: by <see cref="ShimmerNames"/>'s rule on
        /// the advertised name (Shimmer3R-XXXX-BLE; a Shimmer3's S3BLE-XXXX) or the Shimmer3R's
        /// service. The watcher gives no device name, so a Shimmer3 is listed as S3BLE-XXXX.
        /// </summary>
        public async Task<IReadOnlyList<BleDevice>> ScanAsync(TimeSpan duration, CancellationToken cancellationToken = default)
        {
            var found = new ConcurrentDictionary<ulong, BleDevice>();
            var watcher = new BluetoothLEAdvertisementWatcher { ScanningMode = BluetoothLEScanningMode.Active };
            watcher.Received += (_, a) =>
            {
                var name = a.Advertisement.LocalName;
                if (!ShimmerNames.IsShimmer(name, null, a.Advertisement.ServiceUuids)) return;
                // An advertisement without its name (a scan response comes apart) keeps the name seen before.
                var shown = ShimmerNames.Shown(name, null) ?? (found.TryGetValue(a.BluetoothAddress, out var seen) ? seen.Name : Address(a.BluetoothAddress));
                found[a.BluetoothAddress] = new BleDevice(shown, Address(a.BluetoothAddress), a.RawSignalStrengthInDBm);
            };
            watcher.Start();
            try
            {
                await Task.Delay(duration, cancellationToken).ConfigureAwait(false);
            }
            finally
            {
                watcher.Stop();
            }
            return found.Values.OrderByDescending(d => d.Rssi).ToList();
        }

        public async Task<IBleConnection> ConnectAsync(string address, CancellationToken cancellationToken = default)
        {
            var device = await BluetoothLEDevice.FromBluetoothAddressAsync(Parse(address)).AsTask(cancellationToken).ConfigureAwait(false)
                ?? throw new IOException($"Windows knows no BLE device {address}: scan for it first");
            var connection = new WinRtConnection(device);
            try
            {
                await connection.OpenAsync(ShortInterval, cancellationToken).ConfigureAwait(false);
                return connection;
            }
            catch
            {
                connection.Dispose();
                throw;
            }
        }

        public static string Address(ulong a) =>
            string.Join(":", Enumerable.Range(0, 6).Select(i => ((a >> (8 * (5 - i))) & 0xFF).ToString("X2", CultureInfo.InvariantCulture)));

        public static ulong Parse(string address) =>
            ulong.Parse(address.Replace(":", "").Replace("-", ""), NumberStyles.HexNumber, CultureInfo.InvariantCulture);
    }

    /// <summary>One WinRT connection: the device, its GATT session (held open), its services, and the subscriptions.</summary>
    internal sealed class WinRtConnection : IBleConnection
    {
        private readonly BluetoothLEDevice _device;
        private readonly Dictionary<Guid, GattDeviceService> _services = new Dictionary<Guid, GattDeviceService>();
        private readonly Dictionary<(Guid, Guid), GattCharacteristic> _characteristics = new Dictionary<(Guid, Guid), GattCharacteristic>();
        private readonly Dictionary<(Guid, Guid), Windows.Foundation.TypedEventHandler<GattCharacteristic, GattValueChangedEventArgs>> _handlers =
            new Dictionary<(Guid, Guid), Windows.Foundation.TypedEventHandler<GattCharacteristic, GattValueChangedEventArgs>>();
        private GattSession? _session;
        private IDisposable? _intervalRequest;
        private bool _disconnecting;
        private int _lostRaised;

        public WinRtConnection(BluetoothLEDevice device) { _device = device; }

        public event Action? Disconnected;

        public IReadOnlyCollection<Guid> Services => _services.Keys;

        public int Mtu => _session?.MaxPduSize ?? 23;

        public bool IsConnected => _device.ConnectionStatus == BluetoothConnectionStatus.Connected;

        public double? ConnectionIntervalMs
        {
            get
            {
                if (!ApiInformation.IsMethodPresent("Windows.Devices.Bluetooth.BluetoothLEDevice", "GetConnectionParameters")) return null;
                try { return _device.GetConnectionParameters().ConnectionInterval * 1.25; }
                catch { return null; }
            }
        }

        public int MaxWriteWithoutResponse(Guid service, Guid characteristic) => 0;

        public async Task OpenAsync(bool shortInterval, CancellationToken cancellationToken)
        {
            _session = await GattSession.FromDeviceIdAsync(_device.BluetoothDeviceId).AsTask(cancellationToken).ConfigureAwait(false);
            _session.MaintainConnection = true;
            var result = await _device.GetGattServicesAsync(BluetoothCacheMode.Uncached).AsTask(cancellationToken).ConfigureAwait(false);
            if (result.Status != GattCommunicationStatus.Success) throw new IOException($"the device's services could not be read: {result.Status}");
            foreach (var s in result.Services) _services[s.Uuid] = s;
            _device.ConnectionStatusChanged += OnStatus;
            if (shortInterval && ApiInformation.IsMethodPresent("Windows.Devices.Bluetooth.BluetoothLEDevice", "RequestPreferredConnectionParameters"))
            {
                try { _intervalRequest = _device.RequestPreferredConnectionParameters(BluetoothLEPreferredConnectionParameters.ThroughputOptimized); }
                catch { /* best effort */ }
            }
            // The MTU is exchanged after the connection: wait a moment for it, so the writes are as long as the link carries.
            for (var i = 0; i < 20 && _session.MaxPduSize <= 23; i++) await Task.Delay(50, cancellationToken).ConfigureAwait(false);
        }

        public async Task SubscribeAsync(Guid service, Guid characteristic, Action<byte[]> onValue)
        {
            var c = await Characteristic(service, characteristic).ConfigureAwait(false);
            var kind = c.CharacteristicProperties.HasFlag(GattCharacteristicProperties.Notify)
                ? GattClientCharacteristicConfigurationDescriptorValue.Notify
                : GattClientCharacteristicConfigurationDescriptorValue.Indicate;
            Windows.Foundation.TypedEventHandler<GattCharacteristic, GattValueChangedEventArgs> handler = (_, a) => onValue(a.CharacteristicValue.ToArray());
            c.ValueChanged += handler;
            _handlers[(service, characteristic)] = handler;
            var status = await c.WriteClientCharacteristicConfigurationDescriptorAsync(kind).AsTask().ConfigureAwait(false);
            if (status != GattCommunicationStatus.Success)
            {
                c.ValueChanged -= handler;
                _handlers.Remove((service, characteristic));
                throw new IOException($"subscribing to {characteristic}: {status}");
            }
        }

        public async Task UnsubscribeAsync(Guid service, Guid characteristic)
        {
            if (!_characteristics.TryGetValue((service, characteristic), out var c)) return;
            if (_handlers.TryGetValue((service, characteristic), out var handler))
            {
                c.ValueChanged -= handler;
                _handlers.Remove((service, characteristic));
            }
            await c.WriteClientCharacteristicConfigurationDescriptorAsync(GattClientCharacteristicConfigurationDescriptorValue.None).AsTask().ConfigureAwait(false);
        }

        public async Task WriteAsync(Guid service, Guid characteristic, byte[] value, bool withResponse)
        {
            var c = await Characteristic(service, characteristic).ConfigureAwait(false);
            var result = await c.WriteValueWithResultAsync(value.AsBuffer(), withResponse ? GattWriteOption.WriteWithResponse : GattWriteOption.WriteWithoutResponse)
                .AsTask().ConfigureAwait(false);
            if (result.Status != GattCommunicationStatus.Success)
                throw new IOException($"a write to {characteristic} failed: {result.Status}" + (result.ProtocolError == null ? "" : $" (ATT error 0x{result.ProtocolError:X2})"));
        }

        public Task DisconnectAsync()
        {
            _disconnecting = true;
            Dispose();
            return Task.CompletedTask;
        }

        public void Dispose()
        {
            _disconnecting = true;
            _device.ConnectionStatusChanged -= OnStatus;
            foreach (var kv in _handlers) if (_characteristics.TryGetValue(kv.Key, out var c)) c.ValueChanged -= kv.Value;
            _handlers.Clear();
            _intervalRequest?.Dispose();
            _intervalRequest = null;
            foreach (var s in _services.Values) s.Dispose();
            _services.Clear();
            _characteristics.Clear();
            if (_session != null)
            {
                _session.MaintainConnection = false;
                _session.Dispose();
                _session = null;
            }
            _device.Dispose();
        }

        private async Task<GattCharacteristic> Characteristic(Guid service, Guid characteristic)
        {
            if (_characteristics.TryGetValue((service, characteristic), out var cached)) return cached;
            if (!_services.TryGetValue(service, out var s)) throw new IOException($"the device does not offer the service {service}");
            var result = await s.GetCharacteristicsForUuidAsync(characteristic, BluetoothCacheMode.Uncached).AsTask().ConfigureAwait(false);
            if (result.Status != GattCommunicationStatus.Success || result.Characteristics.Count == 0)
                throw new IOException($"the service {service} has no characteristic {characteristic} ({result.Status})");
            return _characteristics[(service, characteristic)] = result.Characteristics[0];
        }

        private void OnStatus(BluetoothLEDevice sender, object args)
        {
            if (_disconnecting || sender.ConnectionStatus != BluetoothConnectionStatus.Disconnected) return;
            if (Interlocked.Exchange(ref _lostRaised, 1) == 0) Disconnected?.Invoke();
        }
    }
}
#endif
