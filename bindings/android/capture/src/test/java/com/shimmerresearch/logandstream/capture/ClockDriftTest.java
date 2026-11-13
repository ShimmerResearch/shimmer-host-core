package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

/** The clock drift: the least-squares slope of the offsets, a new fit when this host's clock steps, and its file. */
public class ClockDriftTest {

	@Test
	public void theSlopeOfTheOffsetsIsTheDrift() {
		ClockDrift d = new ClockDrift(0);
		// The device gains 1 ms every 10 s: 100 ppm.
		for (int i = 0; i < 5; i++) {
			double host = 1_000_000 + i * 10_000;
			d.add(new ClockDrift.Reading(host + 500 + i, host - 10, host + 10), 0);
		}
		assertEquals(100e-6, d.slope(), 1e-12);
		assertEquals(40, d.seconds(), 1e-9);
		assertTrue(d.describe(), d.describe().startsWith("100.00 ppm, 8.640 s a day (5 samples over 40 s)"));
	}

	@Test
	public void underThreeReadingsThereIsNoSlope() {
		ClockDrift d = new ClockDrift(0);
		d.add(new ClockDrift.Reading(1, 0, 0), 0);
		d.add(new ClockDrift.Reading(2, 1000, 1000), 0);
		assertTrue(Double.isNaN(d.slope()));
		assertEquals("- (2 samples)", d.describe());
	}

	@Test
	public void aStepInThisHostsClockStartsANewFit() {
		ClockDrift d = new ClockDrift(0);
		assertTrue(Double.isNaN(d.add(new ClockDrift.Reading(0, 0, 0), 5000)));
		assertTrue(Double.isNaN(d.add(new ClockDrift.Reading(0, 1000, 1000), 5400)));
		assertEquals(2000, d.add(new ClockDrift.Reading(0, 2000, 2000), 7400), 0);
		assertEquals(1, d.current().size());
		assertEquals(3, d.count());
	}

	@Test
	public void itsFileHasARowOfNamesThenARowPerReadingWithItsFit() {
		ClockDrift d = new ClockDrift(0);
		d.add(new ClockDrift.Reading(1500, 1000, 1010), 0);
		d.add(new ClockDrift.Reading(2500.5, 2000, 2020), 5000);
		assertEquals("host_ms,device_ms,round_trip_ms,offset_ms,fit\n1005,1500,10,495,1\n2010,2500.5,20,490.5,2\n", d.csv());
	}
}
