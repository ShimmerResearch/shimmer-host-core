using System;
using System.Threading.Tasks;
using ShimmerResearch.HostCore.If820;

namespace ShimmerResearch.HostCore
{
    /// <summary>
    /// A Shimmer3R's Bluetooth module update channel: Infineon's OTA firmware upgrade service, beside
    /// the serial service on the same BLE connection (bindings/HOST.md). It only reaches the service;
    /// <see cref="LogAndStream.ShimmerSession.UpdateModuleAsync"/> runs the library's update over it.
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
}
