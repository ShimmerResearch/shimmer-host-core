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
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import com.shimmerresearch.logandstream.Calibration;
import com.shimmerresearch.logandstream.Configuration;
import com.shimmerresearch.logandstream.Names;
import com.shimmerresearch.logandstream.SdEntry;

/**
 * The app's {@link Device} against the recorded sensor on the JVM, with a desktop build of the
 * library: what the configuration editor does. Runs only when given one ({@code -PnativeDir}).
 */
public class DeviceJvmTest {

	@Rule
	public TemporaryFolder mFolder = new TemporaryFolder();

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

	@Test
	public void aCalibrationIsWrittenWithItsOffsetChanged() {
		Calibration gyro = null;
		for (Calibration c : mDevice.calibrations()) {
			if (gyro == null && c.sensor.equals("gyro")) {
				gyro = c;
			}
		}
		assertNotNull(gyro);
		CalibrationEdit edit = new CalibrationEdit(gyro.inForce);
		edit.offset[0] += 1;
		assertTrue(String.join("\n", mLog), mDevice.writeCalibration(gyro, edit.offset, edit.sensitivity, edit.alignment));
	}

	@Test
	public void theNamesAreReadPreviewedWrittenAndTheStockOnesRestored() {
		NamesCard names = new NamesCard(mDevice);
		assertEquals(null, names.read());
		assertEquals("the stock names", names.describe());
		names.typed = new Names("Acme", "AcmeBLE", "Acme", "Acme Health Ltd.");
		assertEquals("Acme-2F31-BT", names.check(Names.BT_CLASSIC).preview);
		assertEquals("Acme 2F31", names.check(Names.USB_PRODUCT).preview);
		assertEquals(16, names.check(Names.BT_CLASSIC).limit);
		names.typed = new Names("Acme, Inc", "AcmeBLE", "Acme", "Acme Health Ltd.");
		assertTrue(names.check(Names.BT_CLASSIC).problem != null);
		assertEquals(false, names.writable());
		names.typed = new Names("Acme", "AcmeBLE", "Acme", "Acme Health Ltd.");
		assertEquals(null, names.write());
		assertEquals("Acme", names.record.btClassic);
		assertEquals("the device's own names", names.describe());
		assertEquals(null, names.armReboot());
		assertEquals(null, names.restoreStock());
		assertTrue(names.stock());
	}

	@Test
	public void theSdCardsSessionIsDownloadedVerifiedAndDeletedWithItsFolders() {
		SdCard card = new SdCard(mDevice);
		assertEquals(null, card.open());
		String session = "data/DefaultTrial_1790927000/Shimmer_2F31-000";
		for (String path : new String[] { "data", "data/DefaultTrial_1790927000", session }) {
			assertEquals(null, card.openFolder(path));
		}
		List<String> names = new ArrayList<String>();
		for (SdEntry e : card.entries()) {
			names.add(e.name);
			card.selected.add(SdCard.child(session, e.name));
		}
		assertEquals(java.util.Arrays.asList("000", "001"), names);
		assertEquals(null, card.download(mFolder.getRoot()));
		File first = new File(mFolder.getRoot(), card.run.stamp + "/e747aa7d2f31/" + session + "/000");
		assertEquals(3000, first.length());
		assertEquals(2, card.run.verified.size());
		assertEquals(null, card.deleteVerified());
		assertEquals("data", card.at);
		assertEquals(18, card.entries().size());
	}

	@Test
	public void theBluetoothModuleTakesAnImageInWritesOf512BytesAndRestarts() {
		assertEquals(null, mDevice.moduleUpdateBlocked());
		byte[] image = new byte[1300];
		for (int i = 0; i < image.length; i++) {
			image[i] = (byte) (i * 7 + 3);
		}
		ModuleUpdate.Result r = mDevice.updateModule(image);
		assertNotNull(r);
		assertTrue(r.describe(), r.complete);
		assertEquals(512, r.chunk);
		assertEquals(1300, r.bytes);
		assertEquals(1300, mDevice.figures().moduleSent);
		assertTrue("the session ended as the module restarted", mDevice.waitFor(5, f -> f.ended));
	}
}
