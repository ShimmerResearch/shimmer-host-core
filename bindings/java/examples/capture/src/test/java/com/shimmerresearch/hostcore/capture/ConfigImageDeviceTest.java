package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import org.junit.After;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

/**
 * The configuration read again from the device, and its image saved, loaded and read back
 * (bindings/CAPTURE.md, "The configuration"), on the app's device against the recorded sensor.
 */
public class ConfigImageDeviceTest {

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

	private Device bluetooth() throws Exception {
		device = new Device(RecordedSensor.NAME, RecordedSensor.forCapture(RecordingTest.TRACES), false, log::add);
		assertTrue("connected: " + log, device.connect());
		return device;
	}

	private Device usb() throws Exception {
		device = new Device(RecordedSensor.USB_NAME, RecordedSensor.forUsb(RecordingTest.TRACES), true, log::add);
		assertTrue("connected: " + log, device.connect());
		return device;
	}

	@Test
	public void readFromDeviceReadsTheConfigurationAgainAndSaysWhichBytesDifferFromTheAppsCopy() throws Exception {
		Device d = bluetooth();
		byte[] held = d.deviceConfiguration();
		int taken = d.figures().configurationWrites;
		// The recorded sensor's memory, read whole, differs in two bytes from what the handshake took.
		ConfigImage.Verdict v = d.readConfiguration();
		assertNotNull(log.toString(), v);
		assertEquals(v.text + log, ConfigImage.Tone.WARN, v.tone);
		assertEquals("Read from the device: 2 bytes differ from what the app held (at 232, 233); the app now holds the device's.", v.text);
		byte[] now = d.deviceConfiguration();
		assertEquals(held.length, now.length);
		assertEquals(2, Configure.changedBytes(now, held));
		// The library counts the same.
		assertTrue(log.toString(), log.contains("configuration read: 384 byte(s) read; 2 differ from what was held"));
		Figures f = d.figures();
		// A view that holds an edit takes it afresh, and the device's details say what the read found.
		assertEquals(taken + 1, f.configurationWrites);
		assertEquals(v.text, f.configurationImage);
		assertTrue(f.details().toString(), f.details().contains("Configuration image: " + v.text));
		assertTrue(f.ready());
		assertEquals(log.toString(), 0, f.errors);
		assertTrue(log.toString(), Device.await(() -> log.contains("WARN " + v.text), 2000));

		// Read again, it is what the app now holds.
		ConfigImage.Verdict again = d.readConfiguration();
		assertEquals(again.text, ConfigImage.Tone.OK, again.tone);
		assertEquals("Read from the device: all 384 bytes are what the app held.", again.text);
		assertArrayEquals(now, d.deviceConfiguration());
		assertEquals(taken + 2, d.figures().configurationWrites);
	}

	@Test
	public void readFromDeviceOverUsbIsTheDocksOwnRead() throws Exception {
		Device d = usb();
		byte[] held = d.deviceConfiguration();
		ConfigImage.Verdict v = d.readConfiguration();
		assertNotNull(log.toString(), v);
		byte[] now = d.deviceConfiguration();
		assertEquals(Configure.changedBytes(now, held), v.differ.size());
		assertEquals(v.text, v.differ.isEmpty() ? ConfigImage.Tone.OK : ConfigImage.Tone.WARN, v.tone);
		assertEquals(v.text, d.figures().configurationImage);
		assertEquals(log.toString(), 0, d.figures().errors);
	}
}
