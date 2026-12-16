package com.shimmerresearch.hostcore;

import com.shimmerresearch.hostcore.internal.NativeLibrary;
import com.sun.jna.Pointer;

/**
 * An open LSL outlet for a {@link StreamDescription} (C ABI 45): float32 channels, each
 * with its label, unit (left out for "no_units") and type, and {@code desc/acquisition}. The stream is
 * announced on the network from construction.
 * <p>
 * The outlet is liblsl's, in the shimmer-host-core library, and exists only in a library built with
 * its {@code lsl-outlet} feature ({@link #isAvailable()}). Close it when done.
 */
public final class LslOutlet implements AutoCloseable {

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mOutlet;
	private final int mChannels;

	/**
	 * @throws UnsupportedOperationException where the library was built without liblsl
	 * @throws IllegalStateException if liblsl refuses the stream
	 */
	public LslOutlet(StreamDescription description) {
		if (!isAvailable()) {
			throw new UnsupportedOperationException(
					"this shimmer-host-core library was built without LSL (the lsl-outlet feature)");
		}
		mChannels = description.getChannels().size();
		mOutlet = mLib.shimmer_host_core_lsl_outlet_open(description.handle());
		if (mOutlet == null) {
			throw new IllegalStateException("liblsl refused the stream");
		}
	}

	/** Whether the library can open an outlet. */
	public static boolean isAvailable() {
		return NativeLibrary.Holder.LIB.shimmer_host_core_lsl_outlet_available() == 1;
	}

	/**
	 * liblsl's clock in seconds, the one an outlet's timestamps are on. NaN in a library built without
	 * the {@code lsl-outlet} feature.
	 */
	public static double localClock() {
		return NativeLibrary.Holder.LIB.shimmer_host_core_lsl_local_clock();
	}

	/**
	 * One sample: a value for each channel of the stream, in its order, stamped {@code timestamp} on
	 * liblsl's clock ({@link #localClock()}), or 0 for "now".
	 *
	 * @throws IllegalArgumentException for the wrong number of values, or a timestamp that is not a
	 *     finite number
	 */
	public void push(double[] values, double timestamp) {
		int code = mLib.shimmer_host_core_lsl_outlet_push(outlet(), values, values.length, timestamp);
		if (code == -2) {
			throw new IllegalArgumentException(
					"the stream has " + mChannels + " channels, not " + values.length);
		}
		if (code == -1) {
			throw new IllegalArgumentException("the timestamp is not a finite number");
		}
		if (code != 0) {
			throw new IllegalStateException("liblsl refused the sample (" + code + ")");
		}
	}

	/** Whether an inlet is connected to the stream. */
	public boolean hasConsumers() {
		return mOutlet != null && mLib.shimmer_host_core_lsl_outlet_has_consumers(mOutlet) == 1;
	}

	/** Closes the stream. */
	@Override
	public void close() {
		if (mOutlet != null) {
			mLib.shimmer_host_core_lsl_outlet_free(mOutlet);
			mOutlet = null;
		}
	}

	private Pointer outlet() {
		if (mOutlet == null) {
			throw new IllegalStateException("this LslOutlet is closed");
		}
		return mOutlet;
	}
}
