using System;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore.LogAndStream
{
    /// <summary>
    /// A Shimmer3 or Shimmer3R's Lab Streaming Layer stream (C ABI 51): the description a connected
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
        /// <exception cref="InvalidOperationException">Until the handshake has read the channel list, and
        /// where the device's MAC is unknown and no name is given: such streams could not be told apart,
        /// so give it a name.</exception>
        /// <exception cref="ArgumentException">For a name or type with a NUL character: a C string would end at it, and two names that differ only after it would become one; or with an apostrophe or a line break, which liblsl puts in quotes unescaped, so no inlet could look the stream up by it.</exception>
        public static StreamDescription Describe(LogAndStreamProtocol protocol, string? name = null, string? streamType = null)
        {
            if (protocol is null) throw new ArgumentNullException(nameof(protocol));
            if (name is not null && name.IndexOf('\0') >= 0) throw new ArgumentException("the stream's name has a NUL character", nameof(name));
            if (streamType is not null && streamType.IndexOf('\0') >= 0) throw new ArgumentException("the stream's type has a NUL character", nameof(streamType));
            if (name is not null && name.IndexOfAny(new[] { '\'', '\n', '\r' }) >= 0) throw new ArgumentException("the stream's name has an apostrophe or a line break, which liblsl cannot look up", nameof(name));
            if (streamType is not null && streamType.IndexOfAny(new[] { '\'', '\n', '\r' }) >= 0) throw new ArgumentException("the stream's type has an apostrophe or a line break, which liblsl cannot look up", nameof(streamType));
            Library.EnsureLoaded();
            var d = Native.shimmer_host_core_logandstream_stream_describe(
                protocol.NativeHandle,
                name is null ? null : Utf8.Z(name),
                streamType is null ? null : Utf8.Z(streamType));
            if (d.IsInvalid) throw new InvalidOperationException("no stream for this device: it has no channels (its handshake has not finished), or its MAC address is unknown and no name was given, or its handle failed");
            return new StreamDescription(d);
        }
    }
}
