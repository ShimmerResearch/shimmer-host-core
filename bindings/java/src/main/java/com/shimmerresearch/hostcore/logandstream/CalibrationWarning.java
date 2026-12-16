package com.shimmerresearch.hostcore.logandstream;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.function.IntFunction;

import com.sun.jna.Pointer;

/**
 * Something about a calibration the device holds that a host should tell a person about (C ABI 30):
 * a stable key, to tell warnings apart without reading their text, and the message to show. The
 * calibration stays in force, so decoded values are unchanged: show the warning, once a connection
 * or a file, and let the user recalibrate. See {@link LogAndStreamProtocol#getCalibrationWarnings}
 * and {@link SdDataFile#getCalibrationWarnings}.
 */
public final class CalibrationWarning {

	/**
	 * A Shimmer3 whose own low-noise accel calibration is the pre-2025 default record (offset 2253 and
	 * sensitivity 92 on every axis, with the Kionix alignment), which LogAndStream wrote before
	 * February 2025 (ShimCalib_setDefaultKionixCalib) and which reads about 17 % high, as the Java
	 * driver warns of it (SensorKionixAccel).
	 */
	public static final String STALE_LN_ACCEL_DEFAULT = "stale_ln_accel_default";

	/** Stable, for a host to tell warnings apart: {@link #STALE_LN_ACCEL_DEFAULT}. */
	public final String key;
	/** What to tell a person. */
	public final String message;

	CalibrationWarning(String key, String message) {
		this.key = key;
		this.message = message;
	}

	@Override
	public String toString() {
		return message;
	}

	/** The {@code count} warnings the C ABI's key and message calls give, in their order. */
	static List<CalibrationWarning> list(int count, IntFunction<Pointer> key, IntFunction<Pointer> message) {
		List<CalibrationWarning> warnings = new ArrayList<CalibrationWarning>(count);
		for (int i = 0; i < count; i++) {
			warnings.add(new CalibrationWarning(text(key.apply(i)), text(message.apply(i))));
		}
		return Collections.unmodifiableList(warnings);
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
