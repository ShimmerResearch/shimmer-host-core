package com.shimmerresearch.logandstream.capture;

/**
 * How well one device's samples are arriving, counted as bindings/CAPTURE.md says (and as the other
 * Capture apps count them), so that the apps compare.
 * <p>
 * Missing: a step of more than one sampling period between consecutive device timestamps
 * ({@code Timestamp}, calibrated, ms) counts the samples that should have filled it,
 * {@code round(step / period) - 1}. Delay: each sample's arrival ({@code System_Timestamp}) minus its
 * device time, less the least such difference so far; it grows when the link falls behind and data
 * queues up. Not thread-safe: its device holds it under a lock.
 */
final class ReceptionStats {

	/** One window's figures: a point a second of the reception. */
	static final class Window {
		final int samples;
		final int missing;
		final double seconds;
		final double worstDelayMs;

		Window(int samples, int missing, double seconds, double worstDelayMs) {
			this.samples = samples;
			this.missing = missing;
			this.seconds = seconds;
			this.worstDelayMs = worstDelayMs;
		}

		/** Samples a second over the window. */
		double rate() {
			return seconds > 0 ? samples / seconds : 0;
		}
	}

	private final double mPeriodMs;
	private double mLastDeviceMs = Double.NaN;
	private double mMinOffset = Double.NaN;
	private double mLastOffset = Double.NaN;
	private long mSamples;
	private long mMissing;
	private double mWorstDelayMs = Double.NaN;
	private double mLastReceived = Double.NaN;
	private int mWindowSamples;
	private int mWindowMissing;
	private double mWindowWorst = Double.NaN;
	private double mWindowStart;

	/** @param samplingRateHz the device's; NaN counts nothing missing. {@code now}: the app's seconds. */
	ReceptionStats(double samplingRateHz, double now) {
		mPeriodMs = samplingRateHz > 0 ? 1000 / samplingRateHz : Double.NaN;
		mWindowStart = now;
	}

	/** One sample: its device time and arrival in ms (either NaN where the stream has none), and now in seconds. */
	void sample(double deviceMs, double arrivalMs, double now) {
		mSamples++;
		mWindowSamples++;
		mLastReceived = now;
		if (Double.isNaN(deviceMs)) {
			return;
		}
		if (!Double.isNaN(mLastDeviceMs) && !Double.isNaN(mPeriodMs)) {
			// Rounded half away from zero, as every app rounds it.
			double steps = (deviceMs - mLastDeviceMs) / mPeriodMs;
			long gap = (long) (Math.signum(steps) * Math.floor(Math.abs(steps) + 0.5)) - 1;
			if (gap > 0) {
				mMissing += gap;
				mWindowMissing += gap;
			}
		}
		mLastDeviceMs = deviceMs;
		if (Double.isNaN(arrivalMs)) {
			return;
		}
		double offset = arrivalMs - deviceMs;
		if (Double.isNaN(mMinOffset) || offset < mMinOffset) {
			mMinOffset = offset;
		}
		mLastOffset = offset;
		double delay = offset - mMinOffset;
		mWorstDelayMs = Double.isNaN(mWorstDelayMs) ? delay : Math.max(mWorstDelayMs, delay);
		mWindowWorst = Double.isNaN(mWindowWorst) ? delay : Math.max(mWindowWorst, delay);
	}

	/** Ends the window: its figures, and a new one from {@code now}. */
	Window endWindow(double now) {
		Window w = new Window(mWindowSamples, mWindowMissing, now - mWindowStart, mWindowWorst);
		mWindowSamples = 0;
		mWindowMissing = 0;
		mWindowWorst = Double.NaN;
		mWindowStart = now;
		return w;
	}

	long samples() {
		return mSamples;
	}

	long missing() {
		return mMissing;
	}

	/** Received over received and missing, in percent; NaN before any. */
	double reception() {
		return Text.percent(mSamples, mMissing);
	}

	double delayMs() {
		return mLastOffset - mMinOffset;
	}

	double worstDelayMs() {
		return mWorstDelayMs;
	}

	/** When the last sample arrived, in the app's seconds; NaN before any. */
	double lastReceived() {
		return mLastReceived;
	}
}
