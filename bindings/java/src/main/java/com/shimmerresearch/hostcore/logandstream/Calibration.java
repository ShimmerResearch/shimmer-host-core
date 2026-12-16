package com.shimmerresearch.hostcore.logandstream;

/**
 * One of a device's inertial calibrations, at one range, as the handshake read it over the
 * sensor's defaults (C ABI 13). See {@link LogAndStreamProtocol#getCalibrations}.
 */
public final class Calibration {

	/** Where a calibration was read. */
	public static final int FROM_NONE = 0;
	/** An SD data file's header. */
	public static final int FROM_SD_HEADER = 1;
	/** The configuration's calibration blocks. */
	public static final int FROM_CONFIGURATION = 3;
	/** The calibration dump. */
	public static final int FROM_DUMP = 4;

	/** The calibration dump's sensor ID, and the range, as {@link LogAndStreamProtocol#writeCalibration} takes them. */
	public final int sensorId;
	public final int range;
	/** The sensor, as {@link Configuration#getSensors} names it: "accel_ln", "gyro", ... */
	public final String sensor;
	/** The range, as the configuration's range setting labels it: "+/- 250dps". */
	public final String rangeLabel;
	/**
	 * The calibration in force (the device's own, each part where it gave it, else the default),
	 * as writeCalibration takes it: the offset (3), the sensitivity (3) and the alignment (9, row by
	 * row).
	 */
	public final double[] inForce;
	/** The defaults, the same way. */
	public final double[] defaults;
	/** All of the device's own is in force. */
	public final boolean own;
	/** Where it was read: {@link #FROM_NONE} and the others. */
	public final int source;
	/** When it was calibrated, in milliseconds since the Unix epoch; 0 if undated. */
	public final double calibratedAtMs;

	/** From the C ABI's 33 values. */
	Calibration(int sensorId, int range, String sensor, String rangeLabel, double[] values) {
		this.sensorId = sensorId;
		this.range = range;
		this.sensor = sensor;
		this.rangeLabel = rangeLabel;
		double[] v = values.length >= 33 ? values : java.util.Arrays.copyOf(values, 33);
		inForce = java.util.Arrays.copyOfRange(v, 0, 15);
		defaults = java.util.Arrays.copyOfRange(v, 15, 30);
		own = v[30] == 1;
		source = (int) v[31];
		calibratedAtMs = v[32];
	}

	@Override
	public String toString() {
		return sensor + ", " + rangeLabel + (own ? "" : " (defaults)");
	}
}
