package com.shimmerresearch.logandstream.capture;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Locale;

/**
 * The checks on a stream, ported from the Python HIL's hil/checks.py with its limits and its words:
 * loss and rate by the unit's own timestamps, so that a loss is a gap in its sequence rather than
 * the phone's scheduling; silence on the link; and the accel of a unit lying still. Plain Java, so
 * the JVM unit tests check the arithmetic without a phone.
 */
final class HilChecks {

	static final double TICKS_HZ = 32768;
	static final int TIMESTAMP_BITS = 24;
	static final double GRAVITY_MS2 = 9.81;

	private HilChecks() {
	}

	/**
	 * What a stream delivered: every sample's device timestamp (raw ticks), when each arrived
	 * (monotonic seconds), and the magnitude of its calibrated accel, where the configuration has one.
	 */
	static final class Stream {
		final double rateHz;
		final List<Double> ticks = new ArrayList<Double>();
		final List<Double> arrived = new ArrayList<Double>();
		final List<Double> accel = new ArrayList<Double>();

		Stream(double rateHz) {
			this.rateHz = rateHz;
		}

		synchronized void add(double tick, double arrivedS, Double accelMs2) {
			ticks.add(tick);
			arrived.add(arrivedS);
			if (accelMs2 != null) {
				accel.add(accelMs2);
			}
		}
	}

	/**
	 * The rate a unit samples at: on a Shimmer3R an odd divider samples one tick early, every
	 * 2 x floor(divider / 2) ticks (DEV-1238).
	 */
	static double effectiveRateHz(String platform, double rateHz) {
		long divider = Math.round(TICKS_HZ / rateHz);
		if ("shimmer3r".equals(platform) && divider % 2 == 1) {
			return TICKS_HZ / (2 * (divider / 2));
		}
		return TICKS_HZ / divider;
	}

	static final class Figures {
		final int samples;
		final long missing;
		final int repeated;
		final double expectedHz;
		final double measuredHz;
		final double longestSilenceS;
		/** Null where the configuration has no accel. */
		final Double accelMs2;

		Figures(int samples, long missing, int repeated, double expectedHz, double measuredHz, double longestSilenceS,
				Double accelMs2) {
			this.samples = samples;
			this.missing = missing;
			this.repeated = repeated;
			this.expectedHz = expectedHz;
			this.measuredHz = measuredHz;
			this.longestSilenceS = longestSilenceS;
			this.accelMs2 = accelMs2;
		}

		double lossPercent() {
			long total = samples + missing;
			return total == 0 ? 0 : 100.0 * missing / total;
		}

		String summary() {
			String accel = accelMs2 != null ? String.format(Locale.ROOT, ", accel %.2f m/s^2", accelMs2) : "";
			return String.format(Locale.ROOT,
					"%d samples, %d missing (%.2f %%), %.3f Hz measured against %.3f, longest silence %.0f ms%s", samples,
					missing, lossPercent(), measuredHz, expectedHz, longestSilenceS * 1000, accel);
		}
	}

	static Figures figures(Stream stream, String platform) {
		synchronized (stream) {
			double expected = effectiveRateHz(platform, stream.rateHz);
			double period = TICKS_HZ / expected;
			long wrap = 1L << TIMESTAMP_BITS;
			int n = stream.ticks.size();
			double[] steps = new double[Math.max(0, n - 1)];
			long missing = 0;
			int repeated = 0;
			for (int i = 1; i < n; i++) {
				double d = Math.floorMod((long) (double) stream.ticks.get(i) - (long) (double) stream.ticks.get(i - 1), wrap);
				steps[i - 1] = d;
				if (d > 1.5 * period) {
					// Python's round(): half to even.
					missing += (long) Math.rint(d / period) - 1;
				}
				if (d == 0) {
					repeated++;
				}
			}
			double measured = steps.length > 0 ? TICKS_HZ / median(steps) : 0;
			double silence = 0;
			for (int i = 1; i < stream.arrived.size(); i++) {
				silence = Math.max(silence, stream.arrived.get(i) - stream.arrived.get(i - 1));
			}
			Double accel = null;
			if (!stream.accel.isEmpty()) {
				double sum = 0;
				for (double a : stream.accel) {
					sum += a;
				}
				accel = sum / stream.accel.size();
			}
			return new Figures(n, missing, repeated, expected, measured, silence, accel);
		}
	}

	/** As Python's statistics.median: the middle value, or the mean of the middle two. */
	static double median(double[] values) {
		double[] sorted = values.clone();
		Arrays.sort(sorted);
		int m = sorted.length / 2;
		return sorted.length % 2 == 1 ? sorted[m] : (sorted[m - 1] + sorted[m]) / 2;
	}

	/** stream.rest's limits: 1 % loss, 1 % rate, 1 s silence, and the accel tolerance given. */
	static List<String> failures(Figures f, Double accelToleranceMs2) {
		return failures(f, 1.0, 0.01, 1.0, accelToleranceMs2);
	}

	/** What the figures fail, in words; empty if nothing. A null accel tolerance skips the accel. */
	static List<String> failures(Figures f, double maxLossPercent, double rateTolerance, double maxSilenceS,
			Double accelToleranceMs2) {
		List<String> out = new ArrayList<String>();
		if (f.samples < 2) {
			out.add("only " + f.samples + " sample(s) arrived");
			return out;
		}
		if (f.lossPercent() > maxLossPercent) {
			out.add(String.format(Locale.ROOT, "%d samples missing (%.2f %%, over %s %%)", f.missing, f.lossPercent(),
					g(maxLossPercent)));
		}
		if (f.repeated > 0) {
			out.add("a timestamp repeated " + f.repeated + " time(s)");
		}
		if (Math.abs(f.measuredHz - f.expectedHz) > rateTolerance * f.expectedHz) {
			out.add(String.format(Locale.ROOT, "the rate is %.3f Hz, not %.3f", f.measuredHz, f.expectedHz));
		}
		if (f.longestSilenceS > maxSilenceS) {
			out.add(String.format(Locale.ROOT, "the stream went silent for %.1f s", f.longestSilenceS));
		}
		if (accelToleranceMs2 != null && f.accelMs2 != null && Math.abs(f.accelMs2 - GRAVITY_MS2) > accelToleranceMs2) {
			out.add(String.format(Locale.ROOT, "accel at rest is %.2f m/s^2, more than %s from 9.81", f.accelMs2,
					g(accelToleranceMs2)));
		}
		return out;
	}

	/** A number as Python's {:g} writes the limits here: 1, 20, 0.5. */
	static String g(double v) {
		return v == Math.rint(v) ? String.valueOf((long) v) : String.valueOf(v);
	}
}
