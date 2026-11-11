package com.shimmerresearch.logandstream.capture;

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
import org.junit.Test;

import com.shimmerresearch.logandstream.Configuration;

/**
 * The app's {@link Device} against the recorded sensor on the JVM, with a desktop build of the
 * library: what the configuration editor does. Runs only when given one ({@code -PnativeDir}).
 */
public class DeviceJvmTest {

	private final List<String> mLog = Collections.synchronizedList(new ArrayList<String>());
	private RecordedSensor mSensor;
	private Device mDevice;

	@Before
	public void connect() throws Exception {
		assumeTrue("needs -PnativeDir", System.getProperty("shimmer.nativeDir") != null);
		File traces = new File(System.getProperty("shimmer.traces"));
		List<String> texts = new ArrayList<String>();
		for (String name : RecordedSensor.CAPTURE_TRACES) {
			texts.add(new String(CsvFiles.readAll(new File(traces, name + ".trace")), StandardCharsets.UTF_8));
		}
		mSensor = new RecordedSensor(texts);
		mDevice = new Device(RecordedSensor.NAME, mSensor, new Device.Listener() {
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

	@Test
	public void anEditedConfigurationIsWrittenAndTheEditorsCountMoves() {
		int writes = mDevice.figures().configurationWrites;
		byte[] bytes;
		List<String> notes;
		try (Configuration c = mDevice.editConfiguration()) {
			assertNotNull(c);
			notes = c.setSensorEnabled("accel_wr", true);
			bytes = c.getBytes();
		}
		assertTrue(Text.changedBytes(bytes, mDevice.deviceConfiguration()) > 0);
		assertTrue(String.join("\n", mLog), mDevice.writeConfiguration(bytes));
		assertEquals(Boolean.TRUE, mDevice.figures().configurationComplete);
		assertEquals(writes + 1, mDevice.figures().configurationWrites);
		assertTrue(notes.toString(), notes.size() > 0);
	}

	@Test
	public void aConfigurationWhoseExgRegistersChangedWritesThemFirst() {
		byte[] bytes = mDevice.deviceConfiguration();
		bytes[10] ^= 0x01;
		int before = mSensor.writes().size();
		// The recorded GSR+ never had its ExG registers written, so that write goes unanswered: the
		// configuration is not written after it.
		boolean written = mDevice.writeConfiguration(bytes);
		List<byte[]> writes = mSensor.writes();
		boolean exg = false;
		for (byte[] w : writes.subList(before, writes.size())) {
			exg |= (w[0] & 0xFF) == 0x61; // SET_EXG_REGS
		}
		assertTrue("the ExG registers were sent", exg);
		assertEquals(false, written);
	}
}
