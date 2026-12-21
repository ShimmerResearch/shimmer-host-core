package com.shimmerresearch.hostcore.logandstream;

/**
 * The platform that wrote a name record, as its flags give it (C ABI 47): recorded by the firmware
 * that wrote the names, never enforced. The C ABI's SHIMMER_LOGANDSTREAM_NAME_PLATFORM_* codes, in
 * their order.
 */
public enum NamePlatform {
	/** Not recorded. */
	UNKNOWN,
	/** A Shimmer3. */
	SHIMMER3,
	/** A Shimmer3R. */
	SHIMMER3R,
	/** A Shimmer4 SDK board. */
	SHIMMER4_SDK;

	/** The platform of a C ABI code; null for a negative one (no record read). */
	static NamePlatform of(int code) {
		if (code < 0) {
			return null;
		}
		if (code >= values().length) {
			throw new IllegalStateException("unknown name platform " + code + " from the shimmer-host-core library");
		}
		return values()[code];
	}
}
