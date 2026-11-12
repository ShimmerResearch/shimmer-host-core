package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

/** The figures' arithmetic, as bindings/CAPTURE.md defines Missing, Reception, Delay, Rx /s and Last sample. */
public class ReceptionStatsTest {

	/** 51.2 Hz: a period of 19.53125 ms. */
	private static final double RATE_HZ = 51.2;
	private static final double PERIOD_MS = 1000 / RATE_HZ;

	@Test
	public void aGapInTheDeviceTimestampsCountsTheSamplesThatShouldHaveFilledIt() {
		ReceptionStats stats = new ReceptionStats(0);
		stats.reset(RATE_HZ, 0);
		// Periods 0, 1, 2, then 5 (two missing), then 6.
		double[] periods = { 0, 1, 2, 5, 6 };
		for (int i = 0; i < periods.length; i++) {
			stats.onSample(periods[i] * PERIOD_MS, 1000 + periods[i] * PERIOD_MS, 100 * (i + 1));
		}
		ReceptionStats.Snapshot s = stats.snapshot(1000, false);
		assertEquals(5, s.samples);
		assertEquals(2, s.missing);
		assertEquals(100.0 * 5 / 7, s.reception, 1e-9);
	}

	@Test
	public void aStepIsRoundedToWholePeriodsSoJitterIsNotLoss() {
		ReceptionStats stats = new ReceptionStats(0);
		stats.reset(RATE_HZ, 0);
		stats.onSample(0, 0, 0);
		stats.onSample(1.4 * PERIOD_MS, 0, 0); // round(1.4) - 1 = 0
		assertEquals(0, stats.snapshot(0, false).missing);
		stats.onSample(3.0 * PERIOD_MS, 0, 0); // a step of 1.6 periods: round(1.6) - 1 = 1
		assertEquals(1, stats.snapshot(0, false).missing);
	}

	@Test
	public void receptionIsReceivedOverReceivedAndMissingInPercentAndUnknownBeforeAnySample() {
		assertEquals(75.0, ReceptionStats.percent(3, 1), 1e-12);
		assertEquals(100.0, ReceptionStats.percent(10, 0), 1e-12);
		assertTrue(Double.isNaN(new ReceptionStats(0).snapshot(0, false).reception));
	}

	@Test
	public void theDelayIsEachArrivalLessItsDeviceTimeLessTheLeastSoFar() {
		ReceptionStats stats = new ReceptionStats(0);
		stats.reset(RATE_HZ, 0);
		double[] offsets = { 1000, 1005, 1002, 1030, 1010 };
		for (int i = 0; i < offsets.length; i++) {
			stats.onSample(i * PERIOD_MS, i * PERIOD_MS + offsets[i], 0);
		}
		ReceptionStats.Snapshot s = stats.snapshot(0, false);
		assertEquals(10, s.delayMs, 1e-9);
		assertEquals(30, s.maxDelayMs, 1e-9);
	}

	@Test
	public void rxPerSecondCountsTheSamplesSinceTheWindowBefore() {
		ReceptionStats stats = new ReceptionStats(0);
		stats.reset(RATE_HZ, 0);
		for (int i = 0; i < 51; i++) {
			stats.onSample(i * PERIOD_MS, i * PERIOD_MS, 10 * i);
		}
		assertEquals(51.0, stats.snapshot(1000, true).rxPerSecond(), 1e-9);
		// A new window: nothing since.
		assertEquals(0.0, stats.snapshot(2000, true).rxPerSecond(), 1e-9);
		// Samples counts the whole stream.
		assertEquals(51, stats.snapshot(2000, true).samples);
	}

	@Test
	public void theLastSampleIsHowLongAgoItArrivedAndStalledAfterASecondWhileStreaming() {
		ReceptionStats stats = new ReceptionStats(0);
		stats.reset(RATE_HZ, 0);
		assertEquals(-1, stats.snapshot(500, false).sinceLastMs);
		assertEquals("-", Figures.lastSample(-1, true));
		stats.onSample(0, 0, 1000);
		assertEquals(1500, stats.snapshot(2500, false).sinceLastMs);
		assertEquals("1.5 s ago, stalled", Figures.lastSample(1500, true));
		assertEquals("1.5 s ago", Figures.lastSample(1500, false));
		assertEquals("0.2 s ago", Figures.lastSample(200, true));
	}

	@Test
	public void aResetStartsTheCountsAfresh() {
		ReceptionStats stats = new ReceptionStats(0);
		stats.reset(RATE_HZ, 0);
		stats.onSample(0, 0, 0);
		stats.onSample(4 * PERIOD_MS, 0, 0);
		stats.reset(RATE_HZ, 0);
		ReceptionStats.Snapshot s = stats.snapshot(0, false);
		assertEquals(0, s.samples);
		assertEquals(0, s.missing);
	}
}
