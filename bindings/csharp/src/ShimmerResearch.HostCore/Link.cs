using System;
using System.Threading;
using System.Threading.Tasks;

namespace ShimmerResearch.HostCore
{
    /// <summary>
    /// A byte link to one device: all a <see cref="LogAndStream.ShimmerSession"/> needs from a transport, as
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
    /// A link that says whether a <see cref="LogAndStream.ShimmerSession"/> keeps it awake while it is quiet
    /// (<see cref="LogAndStream.LogAndStreamProtocol.KeepAlive"/>). A link that is not one is kept awake, as a byte
    /// stream (Bluetooth Classic, USB) needs: it slows when left quiet. BLE does not, and its
    /// <c>BleLink</c> says false.
    /// </summary>
    public interface IKeepAliveLink
    {
        /// <summary>Whether the session keeps this link awake while it is quiet.</summary>
        bool KeepAlive { get; }
    }
}
