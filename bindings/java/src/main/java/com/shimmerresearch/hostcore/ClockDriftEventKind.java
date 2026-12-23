package com.shimmerresearch.hostcore;

import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * What a reading showed when it was added to a {@link ClockDriftMonitor} (C ABI 50): the C ABI's
 * SHIMMER_CLOCK_DRIFT_* codes.
 */
public enum ClockDriftEventKind {
	/** One more reading in the series. */
	READING(NativeLibrary.CLOCK_DRIFT_READING),
	/** This host's wall clock was set: the series starts again from this reading. */
	HOST_STEP(NativeLibrary.CLOCK_DRIFT_HOST_STEP),
	/** The device's clock stepped. The reading is in the series. */
	DEVICE_STEP(NativeLibrary.CLOCK_DRIFT_DEVICE_STEP);

	/** The C ABI's code for it. */
	final int code;

	ClockDriftEventKind(int code) {
		this.code = code;
	}

	/** From clock_drift_add's code. */
	static ClockDriftEventKind of(int code) {
		for (ClockDriftEventKind kind : values()) {
			if (kind.code == code) {
				return kind;
			}
		}
		throw new IllegalStateException("unknown clock-drift event " + code + " from the shimmer-host-core library");
	}
}
