package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.io.File;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Map;

import org.junit.After;
import org.junit.Before;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import com.shimmerresearch.logandstream.Calibration;
import com.shimmerresearch.logandstream.Names;
import com.shimmerresearch.logandstream.SdEntry;

/**
 * The calibration view, the names view and the SD card view of bindings/CAPTURE.md, against the
 * recorded sensor, in the order the spec has every app use them.
 */
public class CardsTest {

	@Rule
	public TemporaryFolder folder = new TemporaryFolder();

	private final List<String> log = Collections.synchronizedList(new ArrayList<String>());
	private Device device;

	@Before
	public void connect() throws Exception {
		device = new Device(RecordedSensor.NAME, RecordedSensor.forCapture(RecordingTest.TRACES), false, log::add);
		assertTrue("connected: " + log, device.connect());
	}

	@After
	public void disconnect() {
		device.disconnect();
	}

	@Test
	public void theCalibrationsAreListedWithTheRangeInUseAndTheGyrosIsWrittenAndReadBack() {
		List<Calibration> calibrations = device.calibrations();
		assertFalse(calibrations.isEmpty());
		Map<String, Long> inUse = device.rangesInUse();
		assertTrue(inUse.toString(), inUse.containsKey("gyro"));
		Calibration gyro = null;
		for (Calibration c : calibrations) {
			if (c.sensor.equals("gyro") && c.range == inUse.get("gyro")) {
				gyro = c;
			}
		}
		assertNotNull(gyro);
		double[] values = gyro.inForce.clone();
		values[0] += 1;
		int writes = device.figures().configurationWrites;
		assertTrue(device.writeCalibration(gyro, values));
		Figures f = device.figures();
		assertEquals(Boolean.TRUE, f.configurationComplete);
		assertEquals(writes + 1, f.configurationWrites);
		assertEquals("the calibration dump", Configure.sourceText(Calibration.FROM_DUMP));
	}

	@Test
	public void theNamesAreReadPreviewedWrittenTheRebootArmedAndTheStockNamesRestored() {
		NamesCard names = new NamesCard(device);
		assertFalse(names.writable());
		assertNull(names.read());
		assertEquals("the stock names", names.kind());
		names.typed = new Names("Acme", "AcmeBLE", "Acme", "Acme Health Ltd.");
		List<String> previews = new ArrayList<String>();
		for (int field : NamesCard.FIELDS) {
			previews.add(names.check(field).preview);
		}
		assertEquals(Arrays.asList("Acme-2F31-BT", "AcmeBLE-2F31-BLE", "Acme 2F31", "Acme Health Ltd."), previews);
		assertEquals(16, names.check(Names.BT_CLASSIC).limit);
		assertEquals(10, names.check(Names.BLE).limit);
		assertTrue(names.writable());
		assertNull(names.write());
		assertEquals("Acme", names.record().btClassic);
		assertEquals("the device's own", names.kind());
		assertNull(names.armReboot());
		assertNull(names.restoreStock());
		assertTrue(names.stock());
		names.typed = new Names("A,B", "AcmeBLE", "Acme", "Acme");
		assertNotNull(names.check(Names.BT_CLASSIC).problem);
		assertFalse(names.writable());
	}

	@Test
	public void theCardIsBrowsedItsSessionDownloadedInConsensysLayoutVerifiedAndDeleted() throws Exception {
		SdCard card = new SdCard(device);
		assertNull(card.open());
		assertNotNull(card.free());
		String trial = "data/DefaultTrial_1790927000";
		String session = trial + "/Shimmer_2F31-000";
		assertNull(card.openFolder("data"));
		assertEquals(19, card.entries().size());
		assertNull(card.openFolder(trial));
		assertNull(card.openFolder(session));
		List<String> names = new ArrayList<String>();
		for (SdEntry e : card.entries()) {
			names.add(e.name);
			card.selected.add(SdCard.child(session, e.name));
		}
		assertEquals(Arrays.asList("000", "001"), names);

		File into = new File(folder.getRoot(), "SD card");
		assertNull(card.download(into));
		SdCard.Run run = card.run();
		assertEquals(2, run.verified.size());
		File sessionFolder = new File(new File(new File(into, run.stamp), "e747aa7d2f31"), session.replace('/', File.separatorChar));
		assertEquals(3000, new File(sessionFolder, "000").length());
		assertEquals(2500, new File(sessionFolder, "001").length());
		assertTrue(run.stamp, run.stamp.matches("\\d{4}-\\d\\d-\\d\\d_\\d\\d\\.\\d\\d\\.\\d\\d"));

		assertNull(card.deleteVerified());
		assertEquals("data", card.at());
		List<String> left = new ArrayList<String>();
		for (SdEntry e : card.entries()) {
			left.add(e.name);
		}
		assertEquals(18, left.size());
		assertFalse(left.contains("DefaultTrial_1790927000"));
		assertEquals(log.toString(), 0, device.figures().errors);
	}

	@Test
	public void aFileIsVerifiedOnlyWholeAndReadAsALoggedFile() throws Exception {
		File empty = folder.newFile();
		assertEquals("0 bytes where the card has 10", SdCard.unverified(empty, 10));
		assertNotNull(SdCard.unverified(empty, 0));
		assertEquals("it cannot be read back", SdCard.unverified(new File(folder.getRoot(), "missing"), 0));
	}
}
