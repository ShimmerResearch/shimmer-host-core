package com.shimmerresearch.hostcore.logandstream;

import com.shimmerresearch.hostcore.StreamDescription;
import com.shimmerresearch.hostcore.internal.NativeLibrary;
import com.sun.jna.Pointer;

/**
 * A Shimmer3 or Shimmer3R's Lab Streaming Layer stream (C ABI 51): the description a connected
 * device becomes. The clock that stamps its samples and the outlet are
 * {@link com.shimmerresearch.hostcore.StreamClock} and {@link com.shimmerresearch.hostcore.LslOutlet}.
 */
public final class LslStream {

	private LslStream() {
	}

	/**
	 * The stream of a device whose handshake has finished. {@code name} and {@code streamType} replace
	 * the {@code Shimmer_XXXX} name and {@code Sensor_Data} type where not null. The description holds
	 * the channels and the rate as they are now: after a configuration write that changes them, describe
	 * again and open a new outlet.
	 *
	 * @throws IllegalStateException until the handshake has read the channel list, and where the device's
	 *         MAC is unknown and no name is given: such streams could not be told apart, so give it a name
	 * @throws IllegalArgumentException for a name or type with a NUL character: a C string would end at it,
	 *         and two names that differ only after it would become one; or with an apostrophe or a line break, which liblsl
	 *         puts in quotes unescaped, so no inlet could look the stream up by it
	 */
	public static StreamDescription describe(LogAndStreamProtocol protocol, String name, String streamType) {
		if (name != null && name.indexOf('\0') >= 0) {
			throw new IllegalArgumentException("the stream's name has a NUL character");
		}
		if (streamType != null && streamType.indexOf('\0') >= 0) {
			throw new IllegalArgumentException("the stream's type has a NUL character");
		}
		if (name != null && (name.indexOf('\'') >= 0 || name.indexOf('\n') >= 0 || name.indexOf('\r') >= 0)) {
			throw new IllegalArgumentException("the stream's name has an apostrophe or a line break, which liblsl cannot look up");
		}
		if (streamType != null
				&& (streamType.indexOf('\'') >= 0 || streamType.indexOf('\n') >= 0 || streamType.indexOf('\r') >= 0)) {
			throw new IllegalArgumentException("the stream's type has an apostrophe or a line break, which liblsl cannot look up");
		}
		Pointer handle = NativeLibrary.Holder.LIB.shimmer_host_core_logandstream_stream_describe(protocol.handle(), name,
				streamType);
		if (handle == null) {
			throw new IllegalStateException("no stream for this device: it has no channels (its handshake has not finished), or its MAC address is unknown and no name was given, or its handle failed");
		}
		return StreamDescription.adopt(handle);
	}

	/** {@link #describe(LogAndStreamProtocol, String, String)} with the usual name and type. */
	public static StreamDescription describe(LogAndStreamProtocol protocol) {
		return describe(protocol, null, null);
	}
}
