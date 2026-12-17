using System;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore.LogAndStream
{
    /// <summary>
    /// A Shimmer3 or Shimmer3R's Lab Streaming Layer stream (C ABI 45): the description a connected
    /// device becomes. The clock that stamps its samples and the outlet are <see cref="StreamClock"/> and
    /// <see cref="LslOutlet"/>.
    /// </summary>
    public static class LslStream
    {
        /// <summary>
        /// The stream of a device whose handshake has finished. <paramref name="name"/> and
        /// <paramref name="streamType"/> replace the <c>Shimmer_XXXX</c> name and <c>Sensor_Data</c> type
        /// where given. The description holds the channels and the rate as they are now: after a
        /// configuration write that changes them, describe again and open a new outlet.
        /// </summary>
        /// <exception cref="InvalidOperationException">Until the handshake has read the channel list.</exception>
        public static StreamDescription Describe(LogAndStreamProtocol protocol, string? name = null, string? streamType = null)
        {
            if (protocol is null) throw new ArgumentNullException(nameof(protocol));
            Library.EnsureLoaded();
            var d = Native.shimmer_host_core_logandstream_stream_describe(
                protocol.NativeHandle,
                name is null ? null : Utf8.Z(name),
                streamType is null ? null : Utf8.Z(streamType));
            if (d.IsInvalid) throw new InvalidOperationException("no stream for this device: it has no channels (its handshake has not finished) or its handle failed");
            return new StreamDescription(d);
        }
    }
}
