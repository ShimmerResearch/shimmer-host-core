package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.logandstream.If820Unsupported;
import com.shimmerresearch.hostcore.logandstream.NamePlatform;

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
	public void theModuleIsShownByItsLabelAndLoggedWithItsOwnTextAfterIt() {
		String text = "CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50";
		assertEquals("IF820 v1.4.18.18", Text.bluetoothModuleShown("IF820 v1.4.18.18"));
		assertEquals("Bluetooth module: IF820 v1.4.18.18 (" + text + ")", Text.bluetoothModuleLogLine("IF820 v1.4.18.18", text));
	}

	@Test
	public void aModuleThatGaveNoTextIsNotReportedAndATextNoRuleKnowsIsLoggedOnce() {
		assertEquals("not reported", Text.bluetoothModuleShown(null));
		assertEquals("Bluetooth module: not reported", Text.bluetoothModuleLogLine(null, ""));
		assertEquals("Bluetooth module: not reported", Text.bluetoothModuleLogLine(null, "\0\0"));
		assertEquals("Bluetooth module: Some module 2", Text.bluetoothModuleLogLine("Some module 2", " Some module 2 "));
	}

	@Test
	public void thePlatformThatWroteANameRecordInTheViewsWords() {
		assertNull(Text.namePlatformName(null));
		assertEquals("unknown", Text.namePlatformName(NamePlatform.UNKNOWN));
		assertEquals("Shimmer3", Text.namePlatformName(NamePlatform.SHIMMER3));
		assertEquals("Shimmer3R", Text.namePlatformName(NamePlatform.SHIMMER3R));
		assertEquals("Shimmer4 SDK", Text.namePlatformName(NamePlatform.SHIMMER4_SDK));
	}

	@Test
	public void aModuleImageChosenIsNamedWithItsSizeAndItsCrc32InEightHexDigits() {
		assertEquals("if820.bin, 1.3 KB, CRC-32 5d8caf24", Text.moduleImageLine("if820.bin", 1300, 0x5d8caf24L));
		assertEquals("empty.bin, 0 B, CRC-32 00000000", Text.moduleImageLine("empty.bin", 0, 0));
		assertEquals("x, 9 B, CRC-32 cbf43926", Text.moduleImageLine("x", 9, 0xcbf43926L));
	}

	@Test
	public void aRefusalAFirmwareUpdateWouldMendSaysSoAndTheOthersStandAsTheLibraryGivesThem() {
		assertEquals("some firmware: update the firmware first", Text.moduleRefusalLine("some firmware", If820Unsupported.NOT_LOGANDSTREAM));
		assertEquals("the module update needs LogAndStream v1.01.022 or later on the sensor: update the firmware first", Text.moduleRefusalLine(
				"the module update needs LogAndStream v1.01.022 or later on the sensor", If820Unsupported.FIRMWARE_TOO_OLD));
		assertEquals("the module update is for a Shimmer3R only",
				Text.moduleRefusalLine("the module update is for a Shimmer3R only", If820Unsupported.NOT_SHIMMER3R));
		assertEquals("not known yet", Text.moduleRefusalLine("not known yet", If820Unsupported.UNKNOWN));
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
