package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;

import java.io.File;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import org.junit.After;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import com.shimmerresearch.hostcore.Setting;
import com.shimmerresearch.hostcore.SettingOption;
import com.shimmerresearch.hostcore.logandstream.Configuration;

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

	/** The device's configuration with the gyroscope's range changed, the firmware's checks made on it as Write makes them: an edit's bytes. */
	private static byte[] edited(Device d) {
		try (Configuration c = d.editConfiguration()) {
			long range = c.get("gyro_range");
			for (Setting s : c.getSettings()) {
				if (s.key.equals("gyro_range")) {
					for (SettingOption o : s.options) {
						if (o.value != range) {
							c.set("gyro_range", o.value);
							return d.checkEdit(c).bytes;
						}
					}
				}
			}
			throw new AssertionError("no other gyroscope range");
		}
	}

	@Test
	public void aWritesReadBackIsVerifiedAgainstWhatWasWritten() throws Exception {
		Device d = bluetooth();
		byte[] bytes = edited(d);
		assertTrue(d.writeConfiguration(bytes));
		Figures f = d.figures();
		assertEquals(Boolean.TRUE, f.configurationComplete);
		assertNotNull(log.toString(), f.configurationImage);
		assertTrue(f.configurationImage, f.configurationImage.startsWith("Verified: the configuration read back matches what was written"));
		assertTrue(log.toString(), Device.await(() -> log.contains(d.figures().configurationImage), 2000));
		assertEquals(log.toString(), 0, f.errors);
	}

	@Test
	public void aReadBackThatDiffersIsSaidWithItsFirstOffset() throws Exception {
		// The recorded sensor on USB keeps no write: it answers, then reads back what was recorded.
		Device d = usb();
		byte[] bytes = edited(d);
		assertTrue(log.toString(), d.writeConfiguration(bytes));
		String said = d.figures().configurationImage;
		assertNotNull(log.toString(), said);
		assertTrue(said, said.contains("read back differently from what was written (first at offset "));
		assertTrue(log.toString(), Device.await(() -> log.contains("ERROR " + said), 2000));
	}

	@Test
	public void theImageIsSavedAsEditedUnderARecordingsNameAndLoadedInPlaceOfTheEdit() throws Exception {
		Device d = bluetooth();
		byte[] held = d.deviceConfiguration();
		byte[] bytes = edited(d);
		File saved = d.saveConfigurationImage(folder.getRoot(), bytes);
		assertTrue(saved.getName(), saved.getName().matches("Shimmer3R_2F31_config_\\d{8}_\\d{6}\\.bin"));
		assertArrayEquals(bytes, Files.readAllBytes(saved.toPath()));
		assertTrue(log.toString(),
				log.contains("the working configuration image saved as " + saved.getName() + " (384 bytes, as edited, not as the sensor holds it)"));

		int writes = d.figures().configurationWrites;
		try (Configuration loaded = d.loadConfigurationImage(saved.getName(), Files.readAllBytes(saved.toPath()))) {
			assertArrayEquals(bytes, loaded.getBytes());
			int differ = Configure.changedBytes(bytes, held);
			assertTrue(differ > 0);
			assertTrue(log.toString(), log.contains(saved.getName() + ": 384 bytes loaded as the working image; " + differ
					+ " differ from the sensor's. Nothing is written until Write"));
			// Loaded, it has reached nothing: the device holds what it held.
			assertArrayEquals(held, d.deviceConfiguration());
			assertEquals(writes, d.figures().configurationWrites);
			// Written by Write alone.
			assertTrue(d.writeConfiguration(loaded.getBytes()));
			assertEquals(writes + 1, d.figures().configurationWrites);
			assertTrue(d.figures().configurationImage, d.figures().configurationImage.startsWith("Verified: "));
		}
	}

	@Test
	public void aFileOfAnotherLengthIsRefusedAndChangesNothing() throws Exception {
		Device d = bluetooth();
		byte[] held = d.deviceConfiguration();
		try {
			d.loadConfigurationImage("short.bin", new byte[128]);
			throw new AssertionError("loaded");
		} catch (IllegalArgumentException refused) {
			assertEquals("short.bin: this file holds 128 byte(s), and this sensor's configuration is 384: "
					+ "it is not a configuration image for this sensor", refused.getMessage());
		}
		assertTrue(log.toString(), log.contains("ERROR short.bin: this file holds 128 byte(s), and this sensor's configuration is 384: "
				+ "it is not a configuration image for this sensor"));
		assertArrayEquals(held, d.deviceConfiguration());
	}
}
