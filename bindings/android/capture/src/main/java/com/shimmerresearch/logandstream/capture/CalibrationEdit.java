package com.shimmerresearch.logandstream.capture;

import java.util.Arrays;

/**
 * One calibration as the calibration view edits it: the 15 values {@code Calibration.inForce} and
 * {@code defaults} hold, split as {@code write_calibration} takes them: the offset per axis (raw
 * counts), the sensitivity per axis (counts per unit) and the alignment, row by row.
 */
final class CalibrationEdit {

	final double[] offset;
	final double[] sensitivity;
	final double[] alignment;

	CalibrationEdit(double[] values) {
		if (values.length < 15) {
			throw new IllegalArgumentException("a calibration is 15 values, not " + values.length);
		}
		offset = Arrays.copyOfRange(values, 0, 3);
		sensitivity = Arrays.copyOfRange(values, 3, 6);
		alignment = Arrays.copyOfRange(values, 6, 15);
	}

	/** The 15 values again, in their order. */
	double[] values() {
		double[] v = new double[15];
		System.arraycopy(offset, 0, v, 0, 3);
		System.arraycopy(sensitivity, 0, v, 3, 3);
		System.arraycopy(alignment, 0, v, 6, 9);
		return v;
	}

	/**
	 * One value as typed into the view, by its place among the 15: why it cannot be one (not a
	 * number), or null once it is set.
	 */
	String set(int index, String typed) {
		double value;
		try {
			value = Double.parseDouble(typed.trim());
		} catch (NumberFormatException e) {
			return "\"" + typed + "\" is not a number";
		}
		if (Double.isNaN(value) || Double.isInfinite(value)) {
			return "\"" + typed + "\" is not a number";
		}
		if (index < 3) {
			offset[index] = value;
		} else if (index < 6) {
			sensitivity[index - 3] = value;
		} else {
			alignment[index - 6] = value;
		}
		return null;
	}
}
