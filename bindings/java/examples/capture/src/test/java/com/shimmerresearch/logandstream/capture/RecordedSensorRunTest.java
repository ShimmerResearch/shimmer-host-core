package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import java.awt.GraphicsEnvironment;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.function.BooleanSupplier;

import org.junit.After;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import com.shimmerresearch.logandstream.Channel;
import com.shimmerresearch.logandstream.LogAndStreamProtocol.State;

/**
 * The app's device against the recorded sensor, with no window: connect, stream a few hundred ms of
 * the replayed trace while recording it, stop and disconnect, as a person would in the window.
 */
public class RecordedSensorRunTest {

	private static final long WAIT_MS = 10_000;

	@Rule
	public TemporaryFolder folder = new TemporaryFolder();

	private final List<String> log = Collections.synchronizedList(new ArrayList<String>());
	private Device device;

	@After
	public void disconnect() {
		if (device != null) {
			device.disconnect();
		}
	}

	@Test
	public void itConnectsStreamsRecordsAndStopsWithoutAWindow() throws Exception {
		assertTrue("runs headless", GraphicsEnvironment.isHeadless());
		device = new Device(RecordedSensor.NAME, RecordedSensor.forCapture(RecordingTest.TRACES), log::add);
		device.connect();
		await("READY", () -> device.is(State.READY));
		Map<String, String> figures = figures(device);
		assertEquals("Recorded", figures.get("Link"));
		assertEquals("51.2", figures.get("Rate Hz"));
		assertEquals("Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.022, 51.2 Hz, packet size 23",
				figures.get("Hardware / firmware"));

		device.start();
		await("STREAMING", () -> device.is(State.STREAMING));
		File recording = device.startRecording(folder.getRoot());
		Thread.sleep(600);
		device.stop();
		await("READY after the stop", () -> device.is(State.READY));
		await("the recording closed", () -> !device.isRecording());

		figures = figures(device);
		long samples = Long.parseLong(figures.get("Samples"));
		assertTrue("samples streamed: " + samples, samples >= 10);
		assertEquals("0", figures.get("Missing"));
		assertEquals("100.0 %", figures.get("Reception"));
		assertEquals("0", figures.get("Errors"));
		assertFalse("-".equals(figures.get("Battery")));

		// Two header rows, then a row per sample recorded, every row as long as the names.
		List<String> rows = Files.readAllLines(recording.toPath(), StandardCharsets.UTF_8);
		assertTrue(recording.getName().startsWith("Shimmer3R_2F31_"));
		assertTrue("rows recorded: " + rows.size(), rows.size() > 2 && rows.size() - 2 <= samples);
		int columns = rows.get(0).split(",").length;
		for (String row : rows) {
			assertEquals(columns, row.split(",", -1).length);
		}

		// The panels its channels are plotted in, in the spec's order, each with its channels in one format.
		List<Channel> channels = device.channels();
		Map<String, List<Integer>> calibrated = Panels.group(channels, Channel.Format.CALIBRATED);
		assertEquals(Arrays.asList("Low-noise accel", "Gyro", "Mag", "Battery", "Other"),
				new ArrayList<String>(calibrated.keySet()));
		assertEquals(Arrays.asList("Gyro_X", "Gyro_Y", "Gyro_Z"), names(channels, calibrated.get("Gyro")));
		assertEquals(Arrays.asList("Clock 3_LSB", "Batt_Percentage", "Event_Marker"),
				names(channels, calibrated.get("Other")));
		Map<String, List<Integer>> raw = Panels.group(channels, Channel.Format.RAW);
		assertEquals(Arrays.asList("Battery"), names(channels, raw.get("Battery")));
		for (List<Integer> panel : raw.values()) {
			for (int i : panel) {
				assertEquals(Channel.Format.RAW, channels.get(i).format);
			}
		}
		assertTrue(device.plot.window(30_000).size() > 0);

		device.disconnect();
		assertEquals("DISCONNECTED", device.state());
		assertEquals("0", figures(device).get("Link lost"));
	}

	private static List<String> names(List<Channel> channels, List<Integer> indexes) {
		List<String> names = new ArrayList<String>();
		for (int i : indexes) {
			names.add(channels.get(i).name);
		}
		return names;
	}

	private static Map<String, String> figures(Device d) {
		Map<String, String> byName = new HashMap<String, String>();
		for (String[] row : d.figures()) {
			byName.put(row[0], row[1]);
		}
		return byName;
	}

	private void await(String what, BooleanSupplier done) throws InterruptedException {
		long until = System.currentTimeMillis() + WAIT_MS;
		while (!done.getAsBoolean()) {
			if (System.currentTimeMillis() > until) {
				throw new AssertionError("not " + what + " (" + device.state() + "); log: " + log);
			}
			Thread.sleep(10);
		}
	}
}
