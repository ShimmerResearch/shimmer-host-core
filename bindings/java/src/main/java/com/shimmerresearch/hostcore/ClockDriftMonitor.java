package com.shimmerresearch.hostcore;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * The clock drift (C ABI 50): how fast a device's clock runs against this host's, measured over a
 * live link, as the shimmer-host-core library fits it. The readings of one measurement, and what
 * they show: the drift is the least-squares slope of (device less host) against the host's time, in
 * ppm.
 * <p>
 * A host reads the device's clock every so often and gives each reading to {@link #add}, with its
 * own wall clock at the middle of the read's round trip and its monotonic clock. Two things would
 * spoil the fit, and {@link #add} says which a reading showed. This host's wall clock was set (NTP),
 * seen as the wall clock and the monotonic one disagreeing about the time since the last reading:
 * the series starts again from that reading. Or the device's clock stepped: it is counted, and the
 * reading stays in the series. A host that writes the device's clock calls {@link #rebaseline}.
 * <p>
 * No I/O and no timers of its own. Not thread-safe: one thread at a time; {@link #close()} it when
 * done.
 */
public final class ClockDriftMonitor implements AutoCloseable {

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mMonitor;

	/**
	 * A monitor with the library's thresholds: an offset that jumps by more than 1 s is the device's
	 * clock stepping, and this host's wall and monotonic clocks disagreeing by more than 0.5 s is its
	 * clock being set.
	 */
	public ClockDriftMonitor() {
		mMonitor = created(mLib.shimmer_host_core_clock_drift_new());
	}

	/**
	 * A monitor with the host's own thresholds, both in seconds.
	 *
	 * @param deviceStepS the offset jumping by more than this between readings is the device's clock stepping
	 * @param hostStepS this host's wall and monotonic clocks disagreeing by more than this is its clock being set
	 */
	public ClockDriftMonitor(double deviceStepS, double hostStepS) {
		mMonitor = created(mLib.shimmer_host_core_clock_drift_new_with_thresholds(deviceStepS, hostStepS));
	}

	/**
	 * Adds a reading of the device's clock, and returns what it showed.
	 *
	 * @param hostS this host's wall clock at the middle of the read's round trip, in seconds since the Unix epoch
	 * @param deviceS the device's clock as read, in seconds since the Unix epoch
	 * @param roundTripMs the read's round trip, in milliseconds
	 * @param monotonicMs this host's monotonic clock at the read, in milliseconds
	 */
	public ClockDriftEvent add(double hostS, double deviceS, double roundTripMs, double monotonicMs) {
		Pointer m = monitor();
		int kind = check(mLib.shimmer_host_core_clock_drift_add(m, hostS, deviceS, roundTripMs, monotonicMs));
		return new ClockDriftEvent(ClockDriftEventKind.of(kind), mLib.shimmer_host_core_clock_drift_last_step_s(m));
	}

	/**
	 * Drops the readings and keeps the step counts. For when the device's clock is written: the write
	 * moves the offset, so the fit must not run across it.
	 */
	public void rebaseline() {
		check(mLib.shimmer_host_core_clock_drift_rebaseline(monitor()));
	}

	/** Drops the readings and both step counts: a new measurement. */
	public void reset() {
		check(mLib.shimmer_host_core_clock_drift_reset(monitor()));
	}

	/**
	 * The drift in ppm, positive for a device that runs fast; null until the series has two readings
	 * at different times.
	 */
	public Double getPpm() {
		double ppm = mLib.shimmer_host_core_clock_drift_ppm(monitor());
		return Double.isNaN(ppm) ? null : Double.valueOf(ppm);
	}

	/** How long the series under way spans, in minutes; 0 with fewer than two readings. */
	public double getElapsedMinutes() {
		return mLib.shimmer_host_core_clock_drift_elapsed_minutes(monitor());
	}

	/** How many times the device's clock stepped, over the whole measurement. */
	public int getDeviceSteps() {
		return mLib.shimmer_host_core_clock_drift_device_steps(monitor());
	}

	/** How many times this host's clock was set, over the whole measurement. */
	public int getHostSteps() {
		return mLib.shimmer_host_core_clock_drift_host_steps(monitor());
	}

	/** The readings of the series under way, oldest first. */
	public List<ClockDriftReading> getReadings() {
		Pointer m = monitor();
		IntByReference n = new IntByReference();
		List<ClockDriftReading> readings = new ArrayList<ClockDriftReading>();
		int count = mLib.shimmer_host_core_clock_drift_reading_count(m);
		for (int i = 0; i < count; i++) {
			Pointer values = mLib.shimmer_host_core_clock_drift_reading(m, i, n);
			if (values == null || n.getValue() < 5) {
				throw new IllegalStateException("a clock-drift reading without its five values from the shimmer-host-core library");
			}
			double[] v = values.getDoubleArray(0, 5);
			readings.add(new ClockDriftReading(v[0], v[1], v[2], v[3], v[4]));
		}
		return readings;
	}

	/** As {@link #csvRows(Map)}, with no metadata. */
	public List<String> csvRows() {
		return csvRows(null);
	}

	/**
	 * The series under way as the rows of a CSV file, without line endings. The metadata comes first,
	 * a {@code # name: value} row each in the map's order, so that a saved file says what it came
	 * from. Then the names
	 * ({@code host_iso,host_unix_s,device_unix_s,offset_s,rtt_ms,perf_monotonic_s}), then a row per
	 * reading.
	 *
	 * @param metadata names and their values, or null for none. A value is turned to text with
	 *                 {@link String#valueOf(Object)}, a null one to none; its line breaks become one
	 *                 space. A {@link java.util.LinkedHashMap} keeps the order its entries were put in
	 */
	public List<String> csvRows(Map<String, ?> metadata) {
		Pointer m = monitor();
		List<String> rows = new ArrayList<String>();
		if (metadata != null) {
			for (Map.Entry<String, ?> entry : metadata.entrySet()) {
				if (entry.getKey() == null) {
					throw new IllegalArgumentException("a metadata name is null");
				}
				Pointer row = mLib.shimmer_host_core_clock_drift_csv_metadata_row(m, text(entry.getKey()),
						text(entry.getValue()));
				if (row == null) {
					throw new IllegalStateException("the shimmer-host-core library gave no row for a clock-drift CSV's metadata");
				}
				rows.add(row.getString(0, "UTF-8"));
			}
		}
		for (int index = 0;; index++) {
			Pointer row = mLib.shimmer_host_core_clock_drift_csv_row(m, index);
			if (row == null) {
				return rows;
			}
			rows.add(row.getString(0, "UTF-8"));
		}
	}

	@Override
	public void close() {
		if (mMonitor != null) {
			mLib.shimmer_host_core_clock_drift_free(mMonitor);
			mMonitor = null;
		}
	}

	private static Pointer created(Pointer p) {
		if (p == null) {
			throw new IllegalStateException("the shimmer-host-core library made no clock-drift monitor");
		}
		return p;
	}

	private Pointer monitor() {
		if (mMonitor == null) {
			throw new IllegalStateException("this ClockDriftMonitor is closed");
		}
		return mMonitor;
	}

	private static int check(int code) {
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException(
					"the shimmer-host-core library failed internally; this ClockDriftMonitor can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-host-core library refused the call (" + code + ")");
		}
		return code;
	}

	/** A name or a value as the library takes it: no NUL, which would end it early. */
	private static String text(Object value) {
		return value == null ? "" : String.valueOf(value).replace('\0', ' ');
	}
}
