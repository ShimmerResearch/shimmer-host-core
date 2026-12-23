package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import java.io.File;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

/**
 * The check of bindings/CAPTURE.md ("Checked with no hardware"), as {@code --check} runs it, against
 * the recorded sensor over Bluetooth and on USB: it fails on any error.
 */
public class CaptureCheckTest {

	@Rule
	public TemporaryFolder folder = new TemporaryFolder();

	private final List<String> said = Collections.synchronizedList(new ArrayList<String>());

	@Test
	public void everyCommandPassesAgainstTheRecordedSensor() throws Exception {
		List<String> problems = CaptureCheck.bluetooth(() -> {
			try {
				return new Device(RecordedSensor.NAME, RecordedSensor.forCapture(RecordingTest.TRACES), false, said::add);
			} catch (java.io.IOException e) {
				throw new IllegalStateException(e);
			}
		}, folder.getRoot(), 1, true, true, said::add);
		assertEquals(String.join("\n", said), Collections.emptyList(), problems);
		// Every step CAPTURE.md lists over Bluetooth, the module's update aside (BLE only).
		assertEquals(String.join("\n", said), 46, steps());
		// The SD card's two downloads: the files written beside the first session's left and counted,
		// then, the layout off, the second's taken with them.
		assertEquals(String.join("\n", said), 1,
				saidStarting("ok   SD card: downloaded under <stamp>/<MAC>/, 2 verified, 2 file(s) written beside them left on the card"));
		assertEquals(String.join("\n", said), 1,
				saidStarting("ok   SD card: downloaded with the files written beside them, 8 at their paths on the card, 8 verified"));
		assertEquals(String.join("\n", said), 1,
				saidStarting("ok   SD card: the eight deleted, and their folders under data/, events/ and audio/"));
		// The event markers and audio view's six, as the recorded sensor holds it.
		assertTrue(String.join("\n", said),
				said.contains("ok   event markers and audio: the firmware has the event markers yes, audio recording yes"));
		assertEquals(String.join("\n", said), 1, saidStarting("ok   event markers and audio: presses recorded, the TTL input "
				+ "recorded and the audio fingerprint written and read back ("));
		String on = null;
		synchronized (said) {
			for (String line : said) {
				if (line.startsWith("ok   event markers on: ")) {
					on = line;
				}
			}
		}
		assertTrue(String.join("\n", said), on != null
				&& on.endsWith("; [0 Initial state, 1 Button pressed, 2 Button released], 0 lost on the link"));
		assertEquals(String.join("\n", said), 1, saidStarting("ok   event status: inputs 0x03"));
		assertEquals(String.join("\n", said), 1, saidStarting("ok   audio status: mode 1"));
		assertEquals(String.join("\n", said), 1, saidStarting("ok   event markers off: event stream off: acknowledged"));
		// The module by the library's label, and the platform that wrote the name record read.
		assertTrue(String.join("\n", said), said.contains("ok   Bluetooth module: IF820 v1.4.16.16"));
		assertEquals(String.join("\n", said), 1, saidEnding("; Written by: Shimmer3R"));
	}

	/** The check's own lines that passed and end so. */
	private int saidEnding(String end) {
		int n = 0;
		synchronized (said) {
			for (String line : said) {
				if (line.startsWith("ok   ") && line.endsWith(end)) {
					n++;
				}
			}
		}
		return n;
	}

	private int saidStarting(String start) {
		int n = 0;
		synchronized (said) {
			for (String line : said) {
				if (line.startsWith(start)) {
					n++;
				}
			}
		}
		return n;
	}

	@Test
	public void everyCommandOverUsbPassesAgainstTheRecordedSensorOnUsb() throws Exception {
		Device device = new Device(RecordedSensor.USB_NAME, RecordedSensor.forUsb(RecordingTest.TRACES), true, said::add);
		List<String> problems = CaptureCheck.usb(device, folder.getRoot(), true, said::add);
		assertEquals(String.join("\n", said), Collections.emptyList(), problems);
		assertEquals(String.join("\n", said), 19, steps());
		assertTrue(String.join("\n", said), said.contains("ok   connect over USB: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.016, MAC E747AA7D2F31"));
		// The module by the library's label, its own text after it in the event log, and the platform
		// that wrote the name record read.
		assertTrue(String.join("\n", said), said.contains("ok   Bluetooth module: IF820 v1.4.18.18"));
		assertTrue(String.join("\n", said), said.contains(
				"Bluetooth module: IF820 v1.4.18.18 (CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50)"));
		assertEquals(String.join("\n", said), 1, saidEnding("; Written by: Shimmer3R"));
	}

	@Test
	public void theCheckCommandRunsBothRecordedSensorsAndCountsWhatFailed() throws Exception {
		File traces = RecordingTest.TRACES;
		assertEquals(0, ShimmerCapture.check(new String[] { "recorded-usb" }, traces, folder.getRoot()));
		assertEquals(1, ShimmerCapture.check(new String[] { "recorded-usb" }, new File(folder.getRoot(), "no traces"),
				folder.getRoot()));
	}

	private int steps() {
		int n = 0;
		synchronized (said) {
			for (String line : said) {
				if (line.startsWith("ok   ") || line.startsWith("FAIL ")) {
					n++;
				}
			}
		}
		return n;
	}
}
