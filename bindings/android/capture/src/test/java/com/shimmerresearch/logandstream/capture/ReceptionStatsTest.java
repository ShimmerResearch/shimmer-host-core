package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

/** Missing, reception and delay, counted as bindings/CAPTURE.md says and the other apps count them. */
public class ReceptionStatsTest {

	@Test
	public void aGapInTheDeviceTimestampsCountsTheSamplesThatShouldHaveFilledIt() {
		ReceptionStats s = new ReceptionStats(100, 0); // a 10 ms period
		s.sample(0, Double.NaN, 0);
		s.sample(10, Double.NaN, 0);
		s.sample(40, Double.NaN, 0); // 20 and 30 missing
		s.sample(54, Double.NaN, 0); // round(1.4) - 1: none
		s.sample(70, Double.NaN, 0); // round(1.6) - 1: one
		assertEquals(5, s.samples());
		assertEquals(3, s.missing());
		assertEquals(62.5, s.reception(), 1e-9);
	}

	@Test
	public void theDelayIsEachArrivalLessItsDeviceTimeLessTheLeastSoFar() {
		ReceptionStats s = new ReceptionStats(100, 0);
		s.sample(0, 1000, 0);
		s.sample(10, 1015, 0);
		s.sample(20, 1012, 0);
		// Offsets 1000, 1005, 992: the last is the least so far, so the delay now is 0; the worst was 5.
		assertEquals(0, s.delayMs(), 1e-9);
		assertEquals(5, s.worstDelayMs(), 1e-9);
	}

	@Test
	public void aWindowGivesItsSamplesRateAndWorstDelayThenStartsAgain() {
		ReceptionStats s = new ReceptionStats(100, 10);
		s.sample(0, 1000, 10.2);
		s.sample(10, 1030, 10.5);
		ReceptionStats.Window w = s.endWindow(11);
		assertEquals(2, w.samples);
		assertEquals(2.0, w.rate(), 1e-9);
		assertEquals(20, w.worstDelayMs, 1e-9);
		ReceptionStats.Window next = s.endWindow(12);
		assertEquals(0, next.samples);
		assertTrue(Double.isNaN(next.worstDelayMs));
	}

	@Test
	public void withoutASamplingRateNothingIsCountedMissing() {
		ReceptionStats s = new ReceptionStats(Double.NaN, 0);
		s.sample(0, Double.NaN, 0);
		s.sample(1000, Double.NaN, 0);
		assertEquals(0, s.missing());
	}
}
