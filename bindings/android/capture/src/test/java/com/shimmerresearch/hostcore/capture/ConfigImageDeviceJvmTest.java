package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assume.assumeTrue;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import org.junit.After;
import org.junit.Before;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import com.shimmerresearch.hostcore.Setting;
import com.shimmerresearch.hostcore.SettingOption;
import com.shimmerresearch.hostcore.logandstream.Configuration;

/**
 * The configuration read again from the device, and its image saved, loaded and read back
 * (bindings/CAPTURE.md, "The configuration"), on the app's {@link Device} against the recorded sensor
 * on the JVM. Runs only when given a desktop build of the library ({@code -PnativeDir}).
 */
public class ConfigImageDeviceJvmTest {

	@Rule
	public TemporaryFolder mFolder = new TemporaryFolder();

	private final List<String> mLog = Collections.synchronizedList(new ArrayList<String>());
	private Device mDevice;

	@Before
	public void connect() throws Exception {
		assumeTrue("needs -PnativeDir", System.getProperty("shimmer.nativeDir") != null);
		File traces = new File(System.getProperty("shimmer.traces"));
		List<String> texts = new ArrayList<String>();
		for (String name : RecordedSensor.CAPTURE_TRACES) {
			texts.add(new String(CsvFiles.readAll(new File(traces, name + ".trace")), StandardCharsets.UTF_8));
		}
		mDevice = new Device(RecordedSensor.NAME, new RecordedSensor(texts), new Device.Listener() {
			@Override
			public void onLog(LogEntry entry) {
				mLog.add(entry.line());
			}

			@Override
			public void onSample(double[] values) {
			}
		});
		assertTrue(String.join("\n", mLog), mDevice.connect());
	}

	@After
	public void disconnect() {
		if (mDevice != null) {
			mDevice.disconnect();
		}
	}

	private boolean logged(String text) {
		synchronized (mLog) {
			for (String line : mLog) {
				if (line.contains(text)) {
					return true;
				}
			}
		}
		return false;
	}

	@Test
	public void readFromDeviceReadsTheConfigurationAgainAndSaysWhichBytesDifferFromTheAppsCopy() {
		byte[] held = mDevice.deviceConfiguration();
		int taken = mDevice.figures().configurationWrites;
		// The recorded sensor's memory, read whole, differs in two bytes from what the handshake took.
		ConfigImage.Verdict v = mDevice.readConfiguration();
		assertNotNull(mLog.toString(), v);
		assertEquals(v.text, ConfigImage.Tone.WARN, v.tone);
		assertEquals("Read from the device: 2 bytes differ from what the app held (at 232, 233); the app now holds the device's.", v.text);
		byte[] now = mDevice.deviceConfiguration();
		assertEquals(2, Text.changedBytes(now, held));
		DeviceFigures f = mDevice.figures();
		// A view that holds an edit takes it afresh.
		assertEquals(taken + 1, f.configurationWrites);
		assertEquals(v.text, f.configurationImage);
		assertTrue(f.ready());
		assertEquals(mLog.toString(), 0, f.errors);
		assertTrue(mLog.toString(), logged("WARN  " + v.text));

		// Read again, it is what the app now holds.
		ConfigImage.Verdict again = mDevice.readConfiguration();
		assertEquals(again.text, ConfigImage.Tone.OK, again.tone);
		assertEquals("Read from the device: all 384 bytes are what the app held.", again.text);
		assertArrayEquals(now, mDevice.deviceConfiguration());
		assertEquals(taken + 2, mDevice.figures().configurationWrites);
	}

	/** The device's configuration with the gyroscope's range changed, the firmware's checks made on it as Write makes them: an edit's bytes. */
	private byte[] edited() {
		return edited(true);
	}

	/** As {@link #edited()}; without the firmware's checks where {@code checked} is false. */
	private byte[] edited(boolean checked) {
		try (Configuration c = mDevice.editConfiguration()) {
			long range = c.get("gyro_range");
			for (Setting s : c.getSettings()) {
				if (s.key.equals("gyro_range")) {
					for (SettingOption o : s.options) {
						if (o.value != range) {
							c.set("gyro_range", o.value);
							return checked ? mDevice.checkEdit(c).bytes : c.getBytes();
						}
					}
				}
			}
			throw new AssertionError("no other gyroscope range");
		}
	}

	@Test
	public void aWritesReadBackIsVerifiedAgainstWhatWasWritten() {
		byte[] bytes = edited();
		assertTrue(mLog.toString(), mDevice.writeConfiguration(bytes));
		DeviceFigures f = mDevice.figures();
		assertNotNull(mLog.toString(), f.configurationImage);
		assertTrue(f.configurationImage, f.configurationImage.startsWith("Verified: the configuration read back matches what was written"));
		assertTrue(mLog.toString(), logged(f.configurationImage));
		assertEquals(mLog.toString(), 0, f.errors);
	}

	@Test
	public void aReadBackThatDiffersIsSaidWithItsFirstOffset() {
		// An edit written without the firmware's checks: two bytes the sensor corrects read back differently.
		byte[] bytes = edited(false);
		assertTrue(mLog.toString(), mDevice.writeConfiguration(bytes));
		String said = mDevice.figures().configurationImage;
		assertNotNull(mLog.toString(), said);
		assertTrue(said, said.contains("read back differently from what was written (first at offset 232, 0xE8)"));
		assertTrue(mLog.toString(), logged("ERROR " + said));
	}

	@Test
	public void theImageIsSavedAsEditedUnderARecordingsNameAndLoadedInPlaceOfTheEdit() throws Exception {
		byte[] held = mDevice.deviceConfiguration();
		byte[] bytes = edited();
		File saved = mDevice.saveConfigurationImage(mFolder.getRoot(), bytes);
		assertTrue(saved.getName(), saved.getName().matches("Shimmer3R_2F31_config_\\d{8}_\\d{6}\\.bin"));
		assertArrayEquals(bytes, CsvFiles.readAll(saved));
		assertTrue(mLog.toString(),
				logged("the working configuration image saved as " + saved.getName() + " (384 bytes, as edited, not as the sensor holds it)"));

		int writes = mDevice.figures().configurationWrites;
		try (Configuration loaded = mDevice.loadConfigurationImage(saved.getName(), CsvFiles.readAll(saved))) {
			assertArrayEquals(bytes, loaded.getBytes());
			int differ = Text.changedBytes(bytes, held);
			assertTrue(differ > 0);
			assertTrue(mLog.toString(), logged(saved.getName() + ": 384 bytes loaded as the working image; " + differ
					+ " differ from the sensor's. Nothing is written until Write"));
			// Loaded, it has reached nothing: the device holds what it held.
			assertArrayEquals(held, mDevice.deviceConfiguration());
			assertEquals(writes, mDevice.figures().configurationWrites);
			// Written by Write alone.
			assertTrue(mDevice.writeConfiguration(loaded.getBytes()));
			assertEquals(writes + 1, mDevice.figures().configurationWrites);
			assertTrue(mDevice.figures().configurationImage, mDevice.figures().configurationImage.startsWith("Verified: "));
		}
	}

	@Test
	public void aFileOfAnotherLengthIsRefusedAndChangesNothing() {
		byte[] held = mDevice.deviceConfiguration();
		try {
			mDevice.loadConfigurationImage("short.bin", new byte[128]);
			throw new AssertionError("loaded");
		} catch (IllegalArgumentException refused) {
			assertEquals("short.bin: this file holds 128 byte(s), and this sensor's configuration is 384: "
					+ "it is not a configuration image for this sensor", refused.getMessage());
		}
		assertTrue(mLog.toString(), logged("ERROR short.bin: this file holds 128 byte(s), and this sensor's configuration is 384: "
				+ "it is not a configuration image for this sensor"));
		assertArrayEquals(held, mDevice.deviceConfiguration());
	}
}
