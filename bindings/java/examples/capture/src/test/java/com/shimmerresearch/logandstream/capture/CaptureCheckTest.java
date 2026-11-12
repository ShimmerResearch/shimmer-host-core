package com.shimmerresearch.logandstream.capture;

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
		assertEquals(String.join("\n", said), 37, steps());
	}

	@Test
	public void everyCommandOverUsbPassesAgainstTheRecordedSensorOnUsb() throws Exception {
		Device device = new Device(RecordedSensor.USB_NAME, RecordedSensor.forUsb(RecordingTest.TRACES), true, said::add);
		List<String> problems = CaptureCheck.usb(device, folder.getRoot(), true, said::add);
		assertEquals(String.join("\n", said), Collections.emptyList(), problems);
		assertEquals(String.join("\n", said), 19, steps());
		assertTrue(String.join("\n", said), said.contains("ok   connect over USB: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.016, MAC E747AA7D2F31"));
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
