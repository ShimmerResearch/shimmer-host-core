package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

import com.shimmerresearch.hostcore.logandstream.NamePlatform;

/** The words, numbers and file names every Capture app shows and writes, and the clock drift's fit. */
public class TextTest {

	@Test
	public void aClockDifferenceIsSecondsUnderAMinuteThenDaysHoursMinutesAndSeconds() {
		assertEquals("+1.234 s", Text.difference(1234));
		assertEquals("-0.500 s", Text.difference(-500));
		assertEquals("-31 d 14:16:14.931", Text.difference(-((31 * 86400 + 14 * 3600 + 16 * 60 + 14) * 1000.0 + 931)));
		assertEquals("+0:01:05.000", Text.difference(65_000));
	}

	@Test
	public void bytesAreShownInTheUnitThatFits() {
		assertEquals("512 B", Text.bytes(512));
		assertEquals("2.9 KB", Text.bytes(3000));
		assertEquals("1.4 MB", Text.bytes(1_500_000));
		assertEquals("14.84 GB", Text.bytes(15_934_000_000L));
	}

	@Test
	public void aModuleThatGaveNoTextIsNotReportedAndATextNoRuleKnowsIsLoggedOnce() {
		assertEquals("not reported", Text.bluetoothModuleShown(null));
		assertEquals("IF820 v1.4.18.18", Text.bluetoothModuleShown("IF820 v1.4.18.18"));
		assertEquals("Bluetooth module: not reported", Text.bluetoothModuleLogLine(null, ""));
		assertEquals("Bluetooth module: not reported", Text.bluetoothModuleLogLine(null, null));
		assertEquals("Bluetooth module: not reported", Text.bluetoothModuleLogLine(null, "\0\0"));
		assertEquals("Bluetooth module: Some module 2", Text.bluetoothModuleLogLine("Some module 2", " Some module 2 "));
		assertEquals("Bluetooth module: RN4678 v1.23 (RN4678 V1.23 12/01/2017)",
				Text.bluetoothModuleLogLine("RN4678 v1.23", "RN4678 V1.23 12/01/2017\r\n"));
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
	public void aReportOrDriftFileIsNamedForTheDeviceAndTheTimeInUtc() {
		// 2026-10-26 07:33:20 UTC
		assertEquals("shimmer-factory-test-Shimmer3R-2F31__recorded_-2026-10-26T07-33-20.txt",
				Text.deviceFileName("shimmer-factory-test", "Shimmer3R-2F31 (recorded)", 1793000000000L, "txt"));
	}

	@Test
	public void theDriftIsTheLeastSquaresSlopeOfTheOffsetsAndAStepInThisHostsClockStartsANewFit() {
		ClockDrift drift = new ClockDrift(0);
		// The device gains 1 ms every 10 s: 100 ppm.
		for (int i = 0; i < 5; i++) {
			assertEquals(null, drift.add(new ClockDrift.Reading(i * 10_000 + i, i * 10_000, i * 10_000), 0));
		}
		assertEquals(1e-4, drift.slope(), 1e-12);
		assertEquals(40, drift.seconds(), 1e-9);
		assertEquals(Double.valueOf(5000), drift.add(new ClockDrift.Reading(60_000, 60_000, 60_000), 5000));
		assertEquals(1, drift.fit());
		assertEquals(1, drift.current().size());
		assertTrue(Double.isNaN(drift.slope()));
		String[] lines = drift.csv().split("\n");
		assertEquals("host_ms,device_ms,round_trip_ms,offset_ms,fit", lines[0]);
		assertEquals("10000,10001,0,1,1", lines[2]);
		assertEquals("60000,60000,0,0,2", lines[6]);
	}

	@Test
	public void theReportPicksOutPassFailAndWarningAndKeepsTheRestAsPrinted() {
		String html = DeviceTab.reportHtml("a < b PASS\r\nFAIL, WARNING; PASSED");
		assertTrue(html, html.contains("a &lt; b <b><font color=\"#1a7f37\">PASS</font></b>\nFAIL".replace("\nFAIL",
				"\n<b><font color=\"#cf222e\">FAIL</font></b>")));
		assertTrue(html, html.contains("<b><font color=\"#bc4c00\">WARNING</font></b>; PASSED"));
	}
}
