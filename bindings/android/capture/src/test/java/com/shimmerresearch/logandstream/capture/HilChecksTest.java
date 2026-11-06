package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.util.Arrays;
import java.util.List;

import org.junit.Test;

/** The HIL's checks, on streams made up here: the same cases as hil/test_checks.py. */
public class HilChecksTest {

	/** n samples at the rate, from the tick given, every period; one arriving every period too. */
	private static HilChecks.Stream stream(double rateHz, int n, long firstTick, long periodTicks, Double accel) {
		HilChecks.Stream s = new HilChecks.Stream(rateHz);
		for (int i = 0; i < n; i++) {
			s.add((firstTick + i * periodTicks) % (1L << 24), i * periodTicks / 32768.0, accel);
		}
		return s;
	}

	@Test
	public void aCleanStreamPasses() {
		HilChecks.Figures f = HilChecks.figures(stream(51.2, 1024, 0, 640, 9.81), "shimmer3");
		assertEquals(1024, f.samples);
		assertEquals(0, f.missing);
		assertEquals(0, f.repeated);
		assertEquals(51.2, f.expectedHz, 1e-9);
		assertEquals(51.2, f.measuredHz, 1e-9);
		assertEquals(640 / 32768.0, f.longestSilenceS, 1e-9);
		assertEquals(9.81, f.accelMs2, 1e-9);
		assertTrue(HilChecks.failures(f, 1.0).isEmpty());
	}

	@Test
	public void lossIsCountedByTheUnitsOwnTimestamps() {
		HilChecks.Stream s = new HilChecks.Stream(51.2);
		long[] ticks = { 0, 640, 1280, 3200, 3840 }; // 1920 to 3200 skips two samples
		for (int i = 0; i < ticks.length; i++) {
			s.add(ticks[i], i * 0.02, null);
		}
		HilChecks.Figures f = HilChecks.figures(s, "shimmer3");
		assertEquals(2, f.missing);
		assertEquals(100.0 * 2 / 7, f.lossPercent(), 1e-9);
		assertNull(f.accelMs2);
		List<String> problems = HilChecks.failures(f, 1.0);
		assertEquals("2 samples missing (28.57 %, over 1 %)", problems.get(0));
	}

	@Test
	public void theCounterWrapsWithoutAGap() {
		HilChecks.Figures f = HilChecks.figures(stream(51.2, 100, (1L << 24) - 640 * 50, 640, null), "shimmer3");
		assertEquals(0, f.missing);
		assertEquals(51.2, f.measuredHz, 1e-9);
	}

	@Test
	public void aRepeatedTimestampFails() {
		HilChecks.Stream s = new HilChecks.Stream(51.2);
		long[] ticks = { 0, 640, 640, 1280 };
		for (int i = 0; i < ticks.length; i++) {
			s.add(ticks[i], i * 0.02, null);
		}
		HilChecks.Figures f = HilChecks.figures(s, "shimmer3");
		assertEquals(1, f.repeated);
		assertTrue(HilChecks.failures(f, 1.0).contains("a timestamp repeated 1 time(s)"));
	}

	@Test
	public void aShimmer3rWithAnOddDividerSamplesATickEarly() {
		// 32768 / 51.2 = 640, even; 32768 / 100 rounds to 328, even; 32768 / 300 rounds to 109, odd.
		assertEquals(51.2, HilChecks.effectiveRateHz("shimmer3r", 51.2), 1e-9);
		assertEquals(32768.0 / 109, HilChecks.effectiveRateHz("shimmer3", 300), 1e-9);
		assertEquals(32768.0 / 108, HilChecks.effectiveRateHz("shimmer3r", 300), 1e-9);
	}

	@Test
	public void theRateSilenceAndAccelHaveTheirLimits() {
		HilChecks.Figures f = new HilChecks.Figures(1000, 0, 0, 51.2, 50.0, 1.5, 8.5);
		List<String> problems = HilChecks.failures(f, 1.0);
		assertEquals(Arrays.asList("the rate is 50.000 Hz, not 51.200", "the stream went silent for 1.5 s",
				"accel at rest is 8.50 m/s^2, more than 1 from 9.81"), problems);
		// smoke.quick's: 20 % loss, 2 s silence, no accel.
		assertEquals(Arrays.asList("the rate is 50.000 Hz, not 51.200"), HilChecks.failures(f, 20, 0.01, 2, null));
	}

	@Test
	public void fewerThanTwoSamplesIsAFailureOfItsOwn() {
		HilChecks.Figures f = HilChecks.figures(stream(51.2, 1, 0, 640, null), "shimmer3");
		assertEquals(Arrays.asList("only 1 sample(s) arrived"), HilChecks.failures(f, 1.0));
	}

	@Test
	public void theMedianIsPythons() {
		assertEquals(2.0, HilChecks.median(new double[] { 3, 1, 2 }), 0);
		assertEquals(2.5, HilChecks.median(new double[] { 4, 1, 3, 2 }), 0);
	}

	@Test
	public void theSummaryReadsAsPythons() {
		HilChecks.Figures f = new HilChecks.Figures(1024, 0, 0, 51.2, 51.2, 0.0195, 9.8);
		assertEquals("1024 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 20 ms, "
				+ "accel 9.80 m/s^2", f.summary());
	}
}
