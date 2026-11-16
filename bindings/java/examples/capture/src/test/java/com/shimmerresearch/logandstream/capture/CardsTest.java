package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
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
	private RecordedSensor sensor;
	private Device device;

	@Before
	public void connect() throws Exception {
		sensor = RecordedSensor.forCapture(RecordingTest.TRACES);
		device = new Device(RecordedSensor.NAME, sensor, false, log::add);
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
		consensysLayout(new SdCard(device));
	}

	/**
	 * The first part of the recorded card: down to its session, both files downloaded in Consensys'
	 * layout, the session's two event files left on the card (its audio folder not found: none), the
	 * two deleted and their folders.
	 */
	private void consensysLayout(SdCard card) throws Exception {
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
		assertEquals("the session's two event files, which Consensys does not read", 2, run.companionsLeft);
		assertEquals(2, run.files.size());
		assertTrue(log.toString(), log.toString().contains("; 2 file(s) written beside them left on the card"));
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

	/**
	 * Then, with Consensys' layout off, another session's files with those written beside them: the
	 * session's folders under events/ and audio/ listed first, then each data file followed by its
	 * event file, its WAV and its fingerprint file, at its path on the card, each verified by the
	 * library's reader for its kind; the eight deleted in that order, then the session's folders
	 * under data/, events/ and audio/, and the trial's under data/.
	 */
	@Test
	public void withTheLayoutOffTheFilesWrittenBesideEachDataFileAreDownloadedVerifiedAndDeletedWithIt() throws Exception {
		SdCard card = new SdCard(device);
		consensysLayout(card);
		card.consensys = false;
		assertNull(card.openFolder("data/Trial_00"));
		assertNull(card.openFolder(CaptureCheck.COMPANIONS_SESSION));
		for (SdEntry e : card.entries()) {
			card.selected.add(SdCard.child(CaptureCheck.COMPANIONS_SESSION, e.name));
		}
		assertEquals(2, card.selected.size());
		File into = new File(folder.getRoot(), "SD card");
		assertNull(card.download(into));
		SdCard.Run run = card.run();
		List<String> taken = new ArrayList<String>();
		for (SdCard.SdFile f : run.files) {
			taken.add(f.path);
		}
		assertEquals(CaptureCheck.COMPANIONS_DOWNLOADED, taken);
		assertEquals("all eight verified", CaptureCheck.COMPANIONS_DOWNLOADED, run.verified);
		assertEquals(0, run.companionsLeft);

		// Each at its path on the card, and each what its kind's reader says it is.
		for (String path : Arrays.asList("data/Trial_00/Shimmer_2F31-000/000", "data/Trial_00/Shimmer_2F31-000/001")) {
			assertNull(SdCard.unverified(at(into, path), at(into, path).length()));
		}
		for (String n : Arrays.asList("000", "001")) {
			File events = at(into, "events/Trial_00/Shimmer_2F31-000/" + n);
			assertEquals(336, events.length());
			OpenedFile read = OpenedFile.read(n, Files.readAllBytes(events.toPath()));
			assertNull(read.refusal);
			assertEquals("the header and 17 records", 17, read.records.size());
			File afp = at(into, "audio/Trial_00/Shimmer_2F31-000/" + n + ".AFP");
			assertEquals(556, afp.length());
			read = OpenedFile.read(afp.getName(), Files.readAllBytes(afp.toPath()));
			assertEquals(2, read.chunks);
			assertEquals(3, read.landmarks);
		}
		File wav = at(into, "audio/Trial_00/Shimmer_2F31-000/000.WAV");
		assertEquals(712, wav.length());
		assertTrue(OpenedFile.read(wav.getName(), Files.readAllBytes(wav.toPath())).summary.contains("samples: 100"));
		wav = at(into, "audio/Trial_00/Shimmer_2F31-000/001.WAV");
		assertEquals(812, wav.length());
		assertTrue(OpenedFile.read(wav.getName(), Files.readAllBytes(wav.toPath())).summary.contains("samples: 150"));

		int writes = sensor.writes().size();
		assertNull(card.deleteVerified());
		List<String> deleted = new ArrayList<String>();
		for (byte[] write : sensor.writes().subList(writes, sensor.writes().size())) {
			if ((write[0] & 0xFF) == 0xCA) {
				deleted.add(new String(write, 2, write[1] & 0xFF, StandardCharsets.US_ASCII));
			}
		}
		List<String> expected = new ArrayList<String>(CaptureCheck.COMPANIONS_DOWNLOADED);
		expected.addAll(Arrays.asList("data/Trial_00/Shimmer_2F31-000", "events/Trial_00/Shimmer_2F31-000",
				"audio/Trial_00/Shimmer_2F31-000", "data/Trial_00"));
		assertEquals("the eight in the order downloaded, then the folders, data/'s before its companions'", expected, deleted);
		assertEquals("data", card.at());
		List<String> left = new ArrayList<String>();
		for (SdEntry e : card.entries()) {
			left.add(e.name);
		}
		assertEquals(17, left.size());
		assertFalse(left.contains("Trial_00"));
		assertEquals(log.toString(), 0, device.figures().errors);
	}

	private static File at(File into, String cardPath) {
		return new File(into, cardPath.replace('/', File.separatorChar));
	}

	@Test
	public void aFileIsVerifiedOnlyWholeAndReadAsALoggedFile() throws Exception {
		File empty = folder.newFile();
		assertEquals("0 bytes where the card has 10", SdCard.unverified(empty, 10));
		assertNotNull(SdCard.unverified(empty, 0));
		assertEquals("it cannot be read back", SdCard.unverified(new File(folder.getRoot(), "missing"), 0));
	}
}
