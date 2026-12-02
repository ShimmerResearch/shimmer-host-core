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

import com.shimmerresearch.hostcore.Configuration;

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
}
