package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import org.junit.Test;

/** A calibration as the view edits it, and the SD card view's paths and stamps. */
public class CalibrationEditTest {

	private static double[] values() {
		double[] v = new double[15];
		for (int i = 0; i < 15; i++) {
			v[i] = i + 1;
		}
		return v;
	}

	@Test
	public void theFifteenValuesSplitIntoOffsetSensitivityAndAlignmentByRows() {
		CalibrationEdit e = new CalibrationEdit(values());
		assertArrayEquals(new double[] { 1, 2, 3 }, e.offset, 0);
		assertArrayEquals(new double[] { 4, 5, 6 }, e.sensitivity, 0);
		assertArrayEquals(new double[] { 7, 8, 9, 10, 11, 12, 13, 14, 15 }, e.alignment, 0);
		assertArrayEquals(values(), e.values(), 0);
	}

	@Test
	public void aValueTypedIsSetInItsPlaceOrRefusedIfNotANumber() {
		CalibrationEdit e = new CalibrationEdit(values());
		assertNull(e.set(0, " -2.5 "));
		assertNull(e.set(4, "66"));
		assertNull(e.set(14, "0.5"));
		assertEquals(-2.5, e.offset[0], 0);
		assertEquals(66, e.sensitivity[1], 0);
		assertEquals(0.5, e.alignment[8], 0);
		assertEquals("\"abc\" is not a number", e.set(1, "abc"));
		assertEquals("\"NaN\" is not a number", e.set(1, "NaN"));
		assertEquals(2, e.offset[1], 0);
	}

	@Test
	public void theCardsPathsAreJoinedAndSplitAsTheFirmwareNamesThem() {
		assertEquals("data", SdCard.child("/", "data"));
		assertEquals("data/DefaultTrial_1790927000", SdCard.child("data", "DefaultTrial_1790927000"));
		assertEquals("data", SdCard.parent("data/DefaultTrial_1790927000"));
		assertEquals("/", SdCard.parent("data"));
		assertEquals(19, SdCard.importStamp(System.currentTimeMillis()).length());
	}
}
