package com.shimmerresearch.logandstream.capture;

/**
 * How well one device's samples are arriving, counted as bindings/CAPTURE.md defines its figures,
 * so that every Capture app's compare:
 * <ul>
 * <li>missing: a step of more than one sampling period between consecutive device timestamps
 * counts the samples that should have filled it, {@code round(step / period) - 1} (it cannot see
 * samples lost after the last);</li>
 * <li>reception: {@code received / (received + missing)}, in percent;</li>
 * <li>delay: each sample's arrival minus its device time, less the least such difference so far.
 * It grows when the link falls behind and data queues up.</li>
 * </ul>
 * The times are passed in, so that the arithmetic is tested without a clock. Thread-safe: samples
 * come on the session's event thread, snapshots are taken on the window's.
 */
final class ReceptionStats {

	/** The figures at one moment, and over the window since the snapshot before. */
	static final class Snapshot {
		final long samples;
		final long missing;
		/** In percent; NaN before any sample. */
		final double reception;
		/** The latest sample's delay, and the worst so far, in ms; NaN before any sample with a device time. */
		final double delayMs;
		final double maxDelayMs;
		/** Since the last sample arrived, in ms; -1 before any. */
		final long sinceLastMs;
		final long windowSamples;
		final double windowSeconds;

		Snapshot(long samples, long missing, double delayMs, double maxDelayMs, long sinceLastMs, long windowSamples,
				double windowSeconds) {
			this.samples = samples;
			this.missing = missing;
			this.reception = percent(samples, missing);
			this.delayMs = delayMs;
			this.maxDelayMs = maxDelayMs;
			this.sinceLastMs = sinceLastMs;
			this.windowSamples = windowSamples;
			this.windowSeconds = windowSeconds;
		}

		/** Samples received per second over the window: the Rx /s figure. */
		double rxPerSecond() {
			return windowSeconds > 0 ? windowSamples / windowSeconds : 0;
		}
	}

	private double periodMs = Double.NaN;
	private long samples;
	private long missing;
	private double lastDeviceMs = Double.NaN;
	private double minOffsetMs = Double.NaN;
	private double lastOffsetMs = Double.NaN;
	private double maxDelayMs = Double.NaN;
	private long lastArrivedAt = -1;
	private long windowSamples;
	private long windowStart;

	ReceptionStats(long nowMs) {
		reset(Double.NaN, nowMs);
	}

	/** Starts counting afresh, for a stream at {@code samplingRateHz}. */
	synchronized void reset(double samplingRateHz, long nowMs) {
		periodMs = samplingRateHz > 0 ? 1000.0 / samplingRateHz : Double.NaN;
		samples = 0;
		missing = 0;
		lastDeviceMs = Double.NaN;
		minOffsetMs = Double.NaN;
		lastOffsetMs = Double.NaN;
		maxDelayMs = Double.NaN;
		lastArrivedAt = -1;
		windowSamples = 0;
		windowStart = nowMs;
	}

	/**
	 * One sample: its device time ({@code Timestamp}, calibrated, ms; NaN if it has none), when it
	 * arrived on the wall clock ({@code System_Timestamp}, ms), and now on the monotonic clock.
	 */
	synchronized void onSample(double deviceMs, double arrivalMs, long nowMs) {
		samples++;
		windowSamples++;
		lastArrivedAt = nowMs;
		if (Double.isNaN(deviceMs)) {
			return;
		}
		if (!Double.isNaN(lastDeviceMs) && !Double.isNaN(periodMs)) {
			long gap = Math.round((deviceMs - lastDeviceMs) / periodMs) - 1;
			if (gap > 0) {
				missing += gap;
			}
		}
		lastDeviceMs = deviceMs;
		double offset = arrivalMs - deviceMs;
		if (Double.isNaN(minOffsetMs) || offset < minOffsetMs) {
			minOffsetMs = offset;
		}
		lastOffsetMs = offset;
		double delay = offset - minOffsetMs;
		maxDelayMs = Double.isNaN(maxDelayMs) ? delay : Math.max(maxDelayMs, delay);
	}

	/** The figures now; with {@code endWindow}, the window starts again (once a second, for Rx /s). */
	synchronized Snapshot snapshot(long nowMs, boolean endWindow) {
		Snapshot s = new Snapshot(samples, missing, lastOffsetMs - minOffsetMs, maxDelayMs,
				lastArrivedAt < 0 ? -1 : nowMs - lastArrivedAt, windowSamples, (nowMs - windowStart) / 1000.0);
		if (endWindow) {
			windowSamples = 0;
			windowStart = nowMs;
		}
		return s;
	}

	static double percent(long received, long missing) {
		return received + missing > 0 ? 100.0 * received / (received + missing) : Double.NaN;
	}
}
