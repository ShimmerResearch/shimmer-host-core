package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

import com.shimmerresearch.logandstream.LogAndStreamProtocol.State;

/** A device's figures, under bindings/CAPTURE.md's names, as the screen shows them. */
public class FiguresTextTest {

	@Test
	public void eachFigureIsShownUnderItsNameInTheSpecsOrder() {
		DeviceFigures f = new DeviceFigures();
		f.name = "Shimmer3R-2F31 (recorded)";
		f.link = "Recorded";
		f.state = State.STREAMING;
		f.rateHz = 51.2;
		f.rxPerSecond = 51;
		f.samples = 140;
		f.missing = 2;
		f.reception = Text.percent(140, 2);
		f.delayMs = 3;
		f.worstDelayMs = 40;
		f.sinceLastMs = 1500;
		f.stalled = true;
		f.errors = 1;
		f.lastError = "read status: no answer within 10 s";
		f.hardware = "Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.026, 51.2 Hz, packet size 23";
		String[] lines = FiguresText.figures(f).split("\\R");
		String[] names = { "Device", "Link", "State", "Rate Hz", "Rx /s", "Samples", "Missing", "Reception", "PRR", "Delay ms",
				"Last sample", "Battery", "Link lost", "Errors", "Data rate", "Hardware / firmware" };
		assertEquals(names.length, lines.length);
		for (int i = 0; i < names.length; i++) {
			assertTrue(lines[i], lines[i].startsWith(names[i] + " "));
		}
		assertTrue(lines[2], lines[2].endsWith("STREAMING"));
		assertTrue(lines[7], lines[7].endsWith("98.59 %"));
		assertTrue(lines[8], lines[8].endsWith("-"));
		assertTrue(lines[9], lines[9].endsWith("3 now, 40 worst"));
		assertTrue(lines[10], lines[10].endsWith("1.5 s ago, stalled"));
		assertTrue(lines[11], lines[11].endsWith("-"));
		assertTrue(lines[13], lines[13].endsWith("1, the last: read status: no answer within 10 s"));
	}

	@Test
	public void theChosenDeviceShowsWhatIsNotReadYetAsSuch() {
		String chosen = FiguresText.chosen(new DeviceFigures());
		assertTrue(chosen, chosen.contains("Bluetooth module    not read"));
		assertTrue(chosen, chosen.contains("Clock               not read"));
	}

	@Test
	public void whetherTheFirmwareHasTheEventMarkersAndAudioRecordingIsYesNoOrNotAskedYet() {
		DeviceFigures f = new DeviceFigures();
		String chosen = FiguresText.chosen(f);
		assertTrue(chosen, chosen.contains("Event markers       not asked yet"));
		assertTrue(chosen, chosen.contains("Audio recording     not asked yet"));
		f.eventChannel = Boolean.TRUE;
		f.audio = Boolean.FALSE;
		chosen = FiguresText.chosen(f);
		assertTrue(chosen, chosen.contains("Event markers       yes"));
		assertTrue(chosen, chosen.contains("Audio recording     no"));
		// The status's two audio flags are shown only where the firmware records audio.
		assertTrue(chosen, !chosen.contains("Recording audio") && !chosen.contains("Audio fault"));
		f.audio = Boolean.TRUE;
		chosen = FiguresText.chosen(f);
		assertTrue(chosen, chosen.contains("Recording audio     -"));
		assertTrue(chosen, chosen.contains("Audio fault         -"));
	}

	@Test
	public void theChargersStatusIsNamedAsTheJavaDriverNamesIt() {
		assertEquals("charging", FiguresText.charger(0x80));
		assertEquals("fully charged", FiguresText.charger(0x40));
		assertEquals("suspended", FiguresText.charger(0xC0));
		assertEquals("bad battery", FiguresText.charger(0));
		assertEquals("0x11", FiguresText.charger(0x11));
	}

	@Test
	public void theClockIsShownWithItsDifferenceAndRoundTrip() {
		ClockDrift.Reading r = new ClockDrift.Reading(1_000_000, 1_000_990, 1_001_010);
		assertTrue(FiguresText.clock(r), FiguresText.clock(r).endsWith(", -1.000 s from this phone's (round trip 20 ms)"));
	}
}
