package com.shimmerresearch.hostcore.verisense;

import com.sun.jna.Pointer;

import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * A Verisense's stream of data, decoded by the shimmer-host-core library: the same implementation
 * every platform uses, here through its C ABI. Made from the device's operational configuration (a
 * copy, with its board and firmware: an edit afterwards does not reach it), it decodes the payload
 * of each STREAMING message in turn ({@link #decode}) into a {@link VerisenseDataBlock}, carrying
 * what one block passes to the next: the minutes the ticks have wrapped, counted from the stream's
 * first block, so that its times are on the microcontroller's clock from then; the battery's charge;
 * and each sensor's last block, which says whether the next follows on. A new stream starts afresh.
 * <p>
 * Not thread-safe: one thread at a time. {@link #close()} it when done.
 */
public final class VerisenseDataStream implements AutoCloseable {

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mStream;

	/** A stream decoded with this operational configuration's sensors. */
	public VerisenseDataStream(VerisenseOperationalConfig config) {
		mStream = mLib.shimmer_host_core_verisense_stream_new(config.config());
		if (mStream == null) {
			throw new IllegalStateException("the shimmer-host-core library could not make a stream");
		}
	}

	/**
	 * Decodes a STREAMING message's payload ({@link VerisenseMessages.Received#payload}, its CRC
	 * passed) into the stream's next block.
	 *
	 * @throws IllegalArgumentException with why, for a payload the core cannot decode: too short for
	 *                                  a block, a sensor ID with no decoder, a sensor the
	 *                                  configuration has off, a rate that is off, samples that are
	 *                                  not whole
	 */
	public VerisenseDataBlock decode(byte[] payload) {
		Pointer s = stream();
		int code = mLib.shimmer_host_core_verisense_stream_decode(s, payload, payload.length);
		if (code == NativeLibrary.ERROR_REFUSED) {
			throw new IllegalArgumentException(
					mLib.shimmer_host_core_verisense_stream_refusal(s).getString(0, "UTF-8"));
		}
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException(
					"the shimmer-host-core library failed internally; this VerisenseDataStream can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-host-core library refused the call (" + code + ")");
		}
		return VerisenseDataBlock.read(mLib, mLib.shimmer_host_core_verisense_stream_block(s));
	}

	/**
	 * Calibrates the inertial sensors' samples from the next block on with the device's blob (a copy):
	 * each sensor with the blob's block at the range it is at, and with its default where the blob has
	 * none. Null goes back to the defaults.
	 */
	public void setCalibration(VerisenseCalibration calibration) {
		int code = mLib.shimmer_host_core_verisense_stream_set_calibration(stream(),
				calibration == null ? null : calibration.calibration());
		if (code < 0) {
			throw new IllegalStateException("the shimmer-host-core library failed internally (" + code + ")");
		}
	}

	/** Frees the core's stream. Further calls throw IllegalStateException; closing again does nothing. */
	@Override
	public void close() {
		if (mStream != null) {
			mLib.shimmer_host_core_verisense_stream_free(mStream);
			mStream = null;
		}
	}

	private Pointer stream() {
		if (mStream == null) {
			throw new IllegalStateException("this VerisenseDataStream is closed");
		}
		return mStream;
	}
}
