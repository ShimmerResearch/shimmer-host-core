package com.shimmerresearch.hostcore.logandstream;

/**
 * Why a device's Bluetooth module may not be updated, as
 * {@link LogAndStreamProtocol#getIf820UnsupportedReason()} gives it (C ABI 47): the C ABI's
 * SHIMMER_IF820_REASON_* codes, in their order. A firmware update mends {@link #NOT_LOGANDSTREAM},
 * {@link #FIRMWARE_TOO_OLD} and {@link #BUILD_NOT_REPORTED}; the update was never for a device that is {@link #NOT_SHIMMER3R}.
 */
public enum If820Unsupported {
	/** The module may be updated. */
	NONE,
	/** The device's hardware and firmware versions are not known (before the handshake). */
	UNKNOWN,
	/** Not a Shimmer3R. */
	NOT_SHIMMER3R,
	/** A Shimmer3R on firmware other than LogAndStream. */
	NOT_LOGANDSTREAM,
	/** A Shimmer3R on LogAndStream before v1.01.022. */
	FIRMWARE_TOO_OLD,
	/**
	 * An image that is a test build, and a Shimmer3R on LogAndStream before v1.01.027, which does not
	 * name the build its module runs (C ABI 48).
	 */
	BUILD_NOT_REPORTED;

	static If820Unsupported of(int code) {
		if (code < 0 || code >= values().length) {
			throw new IllegalStateException("unknown reason " + code + " from the shimmer-host-core library");
		}
		return values()[code];
	}
}
