using System;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;

namespace ShimmerResearch.LogAndStream.Ble
{
    /// <summary>
    /// A platform's BLE central: what <see cref="BleLink"/> needs of a Bluetooth stack to reach a device.
    /// <c>WinRtBle</c> (on Windows) is Windows'; a test, or another platform, gives its own.
    /// </summary>
    public interface IBleCentral
    {
        /// <summary>Connects to a device by its address (or the platform's id for it), its services discovered afresh.</summary>
        Task<IBleConnection> ConnectAsync(string address, CancellationToken cancellationToken = default);
    }

    /// <summary>One connection to one device: its services and characteristics, by UUID.</summary>
    public interface IBleConnection : IDisposable
    {
        /// <summary>The services the device offers.</summary>
        IReadOnlyCollection<Guid> Services { get; }

        /// <summary>The ATT MTU as negotiated; 23 if the platform does not say.</summary>
        int Mtu { get; }

        /// <summary>What one write without response to <paramref name="characteristic"/> may carry; 0 if the platform does not say.</summary>
        int MaxWriteWithoutResponse(Guid service, Guid characteristic);

        /// <summary>Whether the connection is up.</summary>
        bool IsConnected { get; }

        /// <summary>The connection dropped, not at <see cref="DisconnectAsync"/>'s asking. Raised once, on any thread.</summary>
        event Action? Disconnected;

        /// <summary>Subscribes to a characteristic's notifications (or indications, where it has only those); each value to <paramref name="onValue"/>, in order.</summary>
        Task SubscribeAsync(Guid service, Guid characteristic, Action<byte[]> onValue);

        Task UnsubscribeAsync(Guid service, Guid characteristic);

        /// <summary>Writes a value: with response, completing once the device has taken it; or without, once the platform has.</summary>
        Task WriteAsync(Guid service, Guid characteristic, byte[] value, bool withResponse);

        /// <summary>Ends the connection; <see cref="Disconnected"/> is not raised for it.</summary>
        Task DisconnectAsync();

        /// <summary>The connection interval in use, in ms, where the platform gives it; null if not.</summary>
        double? ConnectionIntervalMs { get; }
    }

    /// <summary>A Shimmer a scan found: its advertised name, its address, and the signal's strength.</summary>
    public sealed record BleDevice(string Name, string Address, int Rssi);

    /// <summary>A Bluetooth module's serial service: where data comes in and goes out (bindings/HOST.md).</summary>
    /// <param name="Notify">Device to host, as notifications.</param>
    /// <param name="Write">Host to device, written without response.</param>
    /// <param name="Flow">Flow control the host subscribes to, where the module has it.</param>
    /// <param name="MaxWrite">The most bytes the module takes in one write, where that is less than the link carries; null for no limit of its own.</param>
    public sealed record GattProfile(string Name, Guid Service, Guid Notify, Guid Write, Guid? Flow, int? MaxWrite = null)
    {
        /// <summary>Shimmer3R: CYSPP's Unacknowledged Data characteristic (CA102) carries both directions; its RX flow characteristic (CA103) is subscribed to as well, best effort. Writes go in pieces of at most <see cref="ShimmerGatt.Shimmer3RMaxWrite"/> bytes.</summary>
        public static readonly GattProfile Shimmer3R = new GattProfile("IF820 CYSPP", ShimmerGatt.Shimmer3RService, ShimmerGatt.Shimmer3RData, ShimmerGatt.Shimmer3RData, ShimmerGatt.Shimmer3RRxFlow, ShimmerGatt.Shimmer3RMaxWrite);

        /// <summary>Shimmer3 (RN4678): data comes on the transparent UART's TX characteristic and goes out on its RX one.</summary>
        public static readonly GattProfile Shimmer3 = new GattProfile("RN4678 transparent UART", ShimmerGatt.Shimmer3Service, ShimmerGatt.Shimmer3Notify, ShimmerGatt.Shimmer3Write, null);

        public static readonly IReadOnlyList<GattProfile> All = new[] { Shimmer3R, Shimmer3 };

        /// <summary>The serial service among a device's services; null if it offers neither.</summary>
        public static GattProfile? Of(IReadOnlyCollection<Guid> services)
        {
            foreach (var p in All)
                foreach (var s in services)
                    if (s == p.Service) return p;
            return null;
        }
    }
}
