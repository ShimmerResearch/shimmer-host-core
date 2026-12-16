package com.shimmerresearch.hostcore.logandstream;

import com.shimmerresearch.hostcore.StreamDescription;
import com.shimmerresearch.hostcore.internal.NativeLibrary;
import com.sun.jna.Pointer;

/**
 * A Shimmer3 or Shimmer3R's Lab Streaming Layer stream (C ABI 45): the description a connected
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
	 * @throws IllegalStateException until the handshake has read the channel list
	 */
	public static StreamDescription describe(LogAndStreamProtocol protocol, String name, String streamType) {
		Pointer handle = NativeLibrary.Holder.LIB.shimmer_host_core_logandstream_stream_describe(protocol.handle(), name,
				streamType);
		if (handle == null) {
			throw new IllegalStateException("no stream for this device: it has no channels (its handshake has not finished) or its handle failed");
		}
		return StreamDescription.adopt(handle);
	}

	/** {@link #describe(LogAndStreamProtocol, String, String)} with the usual name and type. */
	public static StreamDescription describe(LogAndStreamProtocol protocol) {
		return describe(protocol, null, null);
	}
}
