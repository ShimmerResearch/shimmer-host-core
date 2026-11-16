package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

import com.shimmerresearch.logandstream.Event;

/** Words and numbers as every Capture app shows them. */
public class TextTest {

	@Test
	public void aClockDifferenceIsInSecondsUnderAMinuteThenInDaysAndHours() {
		assertEquals("+1.234 s", Text.difference(1234));
		assertEquals("-0.500 s", Text.difference(-500));
		assertEquals("-31 d 14:16:14.931", Text.difference(-((31L * 86400 + 14 * 3600 + 16 * 60 + 14) * 1000 + 931)));
		assertEquals("+0:01:05.000", Text.difference(65000));
	}

	@Test
	public void aFactoryTestIsSummedUpBySuiteAndOutcome() {
		assertEquals("Chips only: PASS", Text.factoryTestSummary(new double[] { 1, Event.FACTORY_TEST_COMPLETE, 2, 1, 0 }));
		assertEquals("Everything: FAIL (0x3F)", Text.factoryTestSummary(new double[] { 1, Event.FACTORY_TEST_COMPLETE, 0, 2, 63 }));
		assertEquals("LEDs only: done, no verdict: the LEDs are checked by eye",
				Text.factoryTestSummary(new double[] { 1, Event.FACTORY_TEST_COMPLETE, 1, 0, 0 }));
		assertEquals("Chips only: refused, the sensor is streaming or logging",
				Text.factoryTestSummary(new double[] { 0, Event.FACTORY_TEST_REFUSED, 2, 0, 0 }));
		assertEquals("Everything: the link was lost", Text.factoryTestSummary(new double[] { 0, Event.FACTORY_TEST_LINK_LOST, 0, 0, 0 }));
	}

	@Test
	public void sizesPercentagesAndNumbersAreShownAsTheOtherAppsShowThem() {
		assertEquals("512 B", Text.bytes(512));
		assertEquals("2.9 KB", Text.bytes(3000));
		assertEquals("14.84 GB", Text.bytes(15934423040L));
		assertEquals(50.0, Text.percent(1, 1), 0);
		assertTrue(Double.isNaN(Text.percent(0, 0)));
		assertEquals("-", Text.number(Double.NaN, 2));
	}

	@Test
	public void theJavaDriversHtmlLabelsAreMadePlainAndSensorsNamed() {
		assertEquals("SD Log Recording Only", Text.plainLabel("<html>SD Log Recording<br>Only</html>"));
		assertEquals("Gyroscope", Text.sensorName("gyro"));
		assertEquals("new_sensor", Text.sensorName("new_sensor"));
		assertEquals(26, Text.SENSOR_NAMES.size());
	}

	@Test
	public void theBytesAnEditChangesAreCounted() {
		assertEquals(0, Text.changedBytes(new byte[] { 1, 2 }, new byte[] { 1, 2 }));
		assertEquals(2, Text.changedBytes(new byte[] { 1, 3, 4 }, new byte[] { 1, 2 }));
	}

	@Test
	public void aReportsFailWarningAndPassLinesArePickedOutFailFirst() {
		assertEquals(0xFFC62828, Text.reportMark("Overall Result = FAIL"));
		assertEquals(0xFFC62828, Text.reportMark("PASS then FAIL"));
		assertEquals(0xFFEF6C00, Text.reportMark("WARNING: no SD card"));
		assertEquals(0xFF2E7D32, Text.reportMark("Overall Result = PASS"));
		assertEquals(0, Text.reportMark("Firmware version: v1.01.016"));
	}
}
