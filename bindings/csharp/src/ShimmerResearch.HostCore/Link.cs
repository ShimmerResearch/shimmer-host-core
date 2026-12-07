using System;
using System.Threading;
using System.Threading.Tasks;

namespace ShimmerResearch.HostCore
{
    /// <summary>
    /// A byte link to one device: all a <see cref="ShimmerSession"/> needs from a transport, as
    /// bindings/HOST.md defines a link in every binding. It moves bytes and does no protocol work. The
    /// session opens it.
    /// </summary>
    /// <remarks>
    /// <list type="number">
    /// <item><description><b>Bytes in, in order.</b> <c>onBytes</c> gets every byte the device sent, in order, in chunks of any size.</description></item>
    /// <item><description><b>Writes out, one at a time, in order.</b> A write may be cut into pieces no longer than the radio carries; the pieces of two writes never interleave.</description></item>
    /// <item><description><b><c>onLost</c> once,</b> for a link that ended without <see cref="CloseAsync"/>; never after it. A write that fails is a lost link.</description></item>
    /// <item><description><b>Any thread, in order.</b> The callbacks may arrive on any thread, each in order; the session serialises what it does with them.</description></item>
    /// </list>
    /// </remarks>
    public interface ILink
    {
        /// <summary>The device's name, for showing.</summary>
        string Name { get; }

        /// <summary>What the link is, for showing (bindings/CAPTURE.md's Link figure): "BLE, MTU 515", "Classic, COM5", "Recorded".</summary>
        string Description { get; }

        /// <summary>
        /// Connects, and completes once the link can carry bytes, or fails saying why; it gives up after
        /// its own time. Called once: a link is not reopened.
        /// </summary>
        Task OpenAsync(Action<byte[]> onBytes, Action<string> onLost, CancellationToken cancellationToken = default);

        /// <summary>Sends one write, and completes once the platform has taken it. A write that fails is a lost link.</summary>
        Task WriteAsync(byte[] bytes);

        /// <summary>Ends the link; <c>onLost</c> is not called. Closing again does nothing.</summary>
        Task CloseAsync();

        /// <summary>The Bluetooth module's update channel on the same device, for a Shimmer3R over BLE; null for a link without one.</summary>
        IUpdateChannel? ModuleUpdate();
    }

    /// <summary>
    /// A link that says whether a <see cref="ShimmerSession"/> keeps it awake while it is quiet
    /// (<see cref="LogAndStreamProtocol.KeepAlive"/>). A link that is not one is kept awake, as a byte
    /// stream (Bluetooth Classic, USB) needs: it slows when left quiet. BLE does not, and its
    /// <c>BleLink</c> says false.
    /// </summary>
    public interface IKeepAliveLink
    {
        /// <summary>Whether the session keeps this link awake while it is quiet.</summary>
        bool KeepAlive { get; }
    }

    /// <summary>
    /// A Shimmer3R's Bluetooth module update channel: Infineon's OTA firmware upgrade service, beside
    /// the serial service on the same BLE connection (bindings/HOST.md). It only reaches the service;
    /// <see cref="ShimmerSession.UpdateModuleAsync"/> runs the library's update over it.
    /// </summary>
    /// <remarks>
    /// Statuses arrive in order, one byte each, from <see cref="OpenAsync"/> until <see cref="CloseAsync"/> or
    /// <see cref="Drop"/>; none from a dropped connection reaches a later one. Writes go one at a time,
    /// each ending once. One update at a time per device.
    /// </remarks>
    public interface IUpdateChannel
    {
        /// <summary>
        /// Finds either service, its control point and data characteristic, and subscribes to the
        /// control point: completes with the service, or fails with an <see cref="UpdateChannelException"/>.
        /// </summary>
        Task<If820Service> OpenAsync(Action<int> onStatus, Action onLost);

        /// <summary>Writes with response to the data characteristic, or else the control point; completes once the module has taken it.</summary>
        Task WriteAsync(bool toData, byte[] bytes);

        /// <summary>Disconnects the device: the link is lost at the update's asking.</summary>
        void Drop();

        /// <summary>Connects to the same device again and opens the channel as <see cref="OpenAsync"/> did.</summary>
        Task<If820Service> ReconnectAsync();

        /// <summary>Unsubscribes, and leaves the connection as it is.</summary>
        Task CloseAsync();
    }

    /// <summary>
    /// Why an update channel did not open: <see cref="Transient"/> for the link's trouble, worth another
    /// try; not for a device with no update service.
    /// </summary>
    public class UpdateChannelException : Exception
    {
        public UpdateChannelException(string message, bool transient) : base(message) { Transient = transient; }

        public bool Transient { get; }
    }

    /// <summary>The services every BLE link finds, by their UUIDs (bindings/HOST.md).</summary>
    public static class ShimmerGatt
    {
        /// <summary>Shimmer3R, the IF820's CYSPP: CA102 notifies and takes writes without response.</summary>
        public static readonly Guid Shimmer3RService = new Guid("65333333-a115-11e2-9e9a-0800200ca100");
        public static readonly Guid Shimmer3RData = new Guid("65333333-a115-11e2-9e9a-0800200ca102");
        /// <summary>Shimmer3R's RX flow characteristic, subscribed to as well, best effort.</summary>
        public static readonly Guid Shimmer3RRxFlow = new Guid("65333333-a115-11e2-9e9a-0800200ca103");

        /// <summary>Shimmer3, the RN4678's transparent UART.</summary>
        public static readonly Guid Shimmer3Service = new Guid("49535343-fe7d-4ae5-8fa9-9fafd205e455");
        public static readonly Guid Shimmer3Notify = new Guid("49535343-1e4d-4bd9-ba61-23c647249616");
        public static readonly Guid Shimmer3Write = new Guid("49535343-8841-43f4-a8d4-ecbe34729bb3");

        /// <summary>A Shimmer3R's Bluetooth module update service (Infineon's OTA firmware upgrade), and the same for signed images. Neither is advertised.</summary>
        public static readonly Guid If820UpdateService = new Guid("ae5d1e47-5c13-43a0-8635-82ad38a1381f");
        public static readonly Guid If820SecureUpdateService = new Guid("c7261110-f425-447a-a1bd-9d7246768bd8");
        public static readonly Guid If820ControlPoint = new Guid("a3dd50bf-f7a7-4e99-838e-570a086c661b");
        public static readonly Guid If820Data = new Guid("a2e86c7a-d961-4091-b74f-2409e72efe26");

        /// <summary>Bluetooth Classic's serial port profile (SPP), which both devices offer.</summary>
        public static readonly Guid SerialPortProfile = new Guid("00001101-0000-1000-8000-00805f9b34fb");
    }
}
