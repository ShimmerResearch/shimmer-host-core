package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assume.assumeTrue;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;

import org.junit.After;
import org.junit.Before;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import com.shimmerresearch.hostcore.Setting;
import com.shimmerresearch.hostcore.logandstream.Calibration;
import com.shimmerresearch.hostcore.logandstream.Configuration;
import com.shimmerresearch.hostcore.logandstream.Names;
import com.shimmerresearch.hostcore.logandstream.SdEntry;

/**
 * The app's {@link Device} against the recorded sensor on the JVM, with a desktop build of the
 * library: what the configuration editor and the other views do, and an event file, a WAV and a
 * fingerprint file opened, each the bytes of the library's conformance traces. Runs only when given
 * one ({@code -PnativeDir}).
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
	public void theFirmwareIsAskedAtReadyWhetherItHasTheEventMarkersAndRecordsAudio() {
		DeviceFigures f = mDevice.figures();
		assertEquals("Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.026, 51.2 Hz, packet size 23", f.hardware);
		assertEquals(Boolean.TRUE, f.eventChannel);
		assertEquals(Boolean.TRUE, f.audio);
		assertEquals(1, f.probes);
		assertEquals(0, f.errors);
		// The markers are off after connecting: asking is itself a turning off.
		assertEquals(false, f.eventMarkersOn);
		// The audio probe sends nothing on this version; the event markers' is one SET_FEATURE, the stream off.
		List<String> sent = new ArrayList<String>();
		for (byte[] w : mSensor.writes()) {
			sent.add(RecordedSensor.hex(w));
		}
		assertEquals(1, Collections.frequency(sent, "b70300"));
		assertEquals(0, Collections.frequency(sent, "bc"));
		// The configuration taken after the two has both bytes' settings, listed like every other.
		List<String> keys = new ArrayList<String>();
		String held;
		try (Configuration c = mDevice.editConfiguration()) {
			for (Setting s : c.getSettings()) {
				keys.add(s.key);
			}
			held = c.settingGate("log_triggers");
		}
		assertTrue(keys.toString(),
				keys.containsAll(java.util.Arrays.asList("button_mode", "ttl_input", "audio_mode", "sound_level")));
		// Its button mode is "As before": the log triggers are held, not offered.
		assertTrue(keys.toString(), !keys.contains("log_triggers"));
		assertTrue(held, held != null && held.contains("As before"));
		String chosen = FiguresText.chosen(f);
		assertTrue(chosen, chosen.contains("Event markers       yes"));
		assertTrue(chosen, chosen.contains("Audio recording     yes"));
	}

	@Test
	public void theEventMarkersAndAudioViewRunsAsTheRecordedSensorHoldsIt() throws Exception {
		// The three settings, checked as the firmware will and written: one configuration write, the trace's own.
		int before = mSensor.writes().size();
		boolean[] asked = { false };
		boolean written;
		try (Configuration c = mDevice.editConfiguration()) {
			c.set("button_mode", 5);
			c.set("ttl_input", 1);
			c.set("audio_mode", 1);
			written = mDevice.writeEdit(c, question -> {
				asked[0] = true;
				return false;
			});
		}
		assertTrue(String.join("\n", mLog), written);
		assertEquals(false, asked[0]);
		assertEquals(0, mDevice.figures().firmwareCorrected);
		assertEquals(Boolean.TRUE, mDevice.figures().configurationComplete);
		List<String> configurationWrites = new ArrayList<String>();
		List<byte[]> writes = mSensor.writes();
		for (byte[] w : writes.subList(before, writes.size())) {
			if ((w[0] & 0xFF) == 0x8C) { // SET_INFOMEM
				configurationWrites.add(RecordedSensor.hex(w));
			}
		}
		assertEquals(Collections.singletonList(recordedConfigurationWrite()), configurationWrites);

		// The markers on: the inputs' state, then a press and its release, at the pace recorded.
		EventMarkers markers = mDevice.markers();
		assertTrue(String.join("\n", mLog), mDevice.setEventStream(true));
		String on = mDevice.figures().eventStream;
		assertTrue(on, on.startsWith("event stream on: acknowledged"));
		assertEquals(true, mDevice.figures().eventMarkersOn);
		long until = System.currentTimeMillis() + 5000;
		while (markers.listed().size() < 3 && System.currentTimeMillis() < until) {
			Thread.sleep(20);
		}
		List<EventMarkers.Marker> listed = markers.listed();
		assertEquals(3, listed.size());
		assertEquals("Button released", listed.get(0).text);
		assertEquals("Button pressed", listed.get(1).text);
		assertEquals("Initial state", listed.get(2).text);
		assertEquals(2, listed.get(0).seq);
		assertEquals(1, listed.get(1).seq);
		assertEquals(0, listed.get(2).seq);
		assertEquals(0, markers.lost());
		// The press about 1.5 s after the inputs' state, the release 250 ms after it, on the device's clock.
		assertEquals(1.48, listed.get(1).seconds() - listed.get(2).seconds(), 0.01);
		assertEquals(0.25, listed.get(0).seconds() - listed.get(1).seconds(), 0.0001);
		assertTrue(markers.describe(), markers.describe().startsWith("3 records, 0 lost by the link\n#2  "));

		// Both statuses, in the library's words; then the markers off.
		assertTrue(String.join("\n", mLog), mDevice.readEventChannelStatus());
		assertTrue(String.join("\n", mLog), mDevice.readAudioStatus());
		DeviceFigures f = mDevice.figures();
		assertNotNull(f.eventChannelStatus);
		assertTrue(f.eventChannelStatus, f.eventChannelStatus.length() > 0);
		assertNotNull(f.audioStatus);
		assertTrue(f.audioStatus, f.audioStatus.length() > 0);
		assertTrue(String.join("\n", mLog), mDevice.setEventStream(false));
		f = mDevice.figures();
		assertTrue(f.eventStream, f.eventStream.startsWith("event stream off: acknowledged"));
		assertEquals(false, f.eventMarkersOn);
		assertEquals(0, f.errors);
		// Clear empties the list.
		markers.clear();
		assertEquals(0, markers.listed().size());
	}

	@Test
	public void rawAudioIsAskedAboutFirstAndANoWritesNothing() {
		int before = mSensor.writes().size();
		int writes = mDevice.figures().configurationWrites;
		List<String> questions = new ArrayList<String>();
		try (Configuration c = mDevice.editConfiguration()) {
			c.set("audio_mode", 3);
			assertEquals(false, mDevice.writeEdit(c, question -> {
				questions.add(question);
				return false;
			}));
		}
		assertEquals(Collections.singletonList(Text.SPEECH_QUESTION), questions);
		assertEquals("nothing was sent", before, mSensor.writes().size());
		DeviceFigures f = mDevice.figures();
		assertEquals(writes, f.configurationWrites);
		assertTrue(f.configurationResult, f.configurationResult.startsWith("not written: raw audio records speech"));
		assertEquals(0, f.errors);
		// The fingerprint with raw audio records speech too, and a yes writes it.
		try (Configuration c = mDevice.editConfiguration()) {
			c.set("audio_mode", 2);
			assertTrue(String.join("\n", mLog), mDevice.writeEdit(c, question -> {
				questions.add(question);
				return true;
			}));
		}
		assertEquals(2, questions.size());
		assertEquals(writes + 1, mDevice.figures().configurationWrites);
		assertTrue("the configuration was sent", mSensor.writes().size() > before);
	}

	@Test
	public void anAudioModeThatKeepsNoRawAudioIsNotAskedAbout() {
		int writes = mDevice.figures().configurationWrites;
		for (int mode : new int[] { 1, 0 }) {
			try (Configuration c = mDevice.editConfiguration()) {
				c.set("audio_mode", mode);
				assertTrue(String.join("\n", mLog), mDevice.writeEdit(c, question -> {
					throw new AssertionError("asked about audio mode " + mode + ": " + question);
				}));
			}
		}
		assertEquals(writes + 2, mDevice.figures().configurationWrites);
	}

	/** The configuration write the event markers and audio view's trace recorded, as hex. */
	private static String recordedConfigurationWrite() throws Exception {
		File trace = new File(System.getProperty("shimmer.traces"), "events_and_audio_view.trace");
		for (String line : new String(CsvFiles.readAll(trace), StandardCharsets.UTF_8).split("\n")) {
			if (line.startsWith("write\t8c")) {
				return line.substring("write\t".length()).trim();
			}
		}
		throw new AssertionError("the trace has no configuration write");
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
		assertNull("before a record is read", names.writtenBy());
		assertEquals(null, names.read());
		assertEquals("the stock names", names.describe());
		assertEquals("Written by: Shimmer3R", names.writtenBy());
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
		consensysLayout(new SdCard(mDevice));
	}

	/**
	 * The first part of the recorded card: down to its session, both files downloaded in Consensys'
	 * layout, the session's two event files left on the card (its audio folder not found: none), the
	 * two deleted and their folders.
	 */
	private void consensysLayout(SdCard card) {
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
		assertEquals(2, card.run.files.size());
		assertEquals("the session's two event files, which Consensys does not read", 2, card.run.companionsLeft);
		assertEquals(null, card.deleteVerified());
		assertEquals("data", card.at);
		assertEquals(18, card.entries().size());
	}

	/**
	 * Then, with Consensys' layout off, another session's files with those written beside them: each
	 * data file followed by its event file, its WAV and its fingerprint file, at its path on the card,
	 * each verified by the library's reader for its kind; the eight deleted in that order, then the
	 * session's folders under data/, events/ and audio/, and the trial's under data/.
	 */
	@Test
	public void withTheLayoutOffTheFilesWrittenBesideEachDataFileAreDownloadedVerifiedAndDeletedWithIt() throws Exception {
		SdCard card = new SdCard(mDevice);
		consensysLayout(card);
		card.consensys = false;
		assertNull(card.openFolder("data/Trial_00"));
		assertNull(card.openFolder(CaptureCheck.COMPANIONS_SESSION));
		for (SdEntry e : card.entries()) {
			card.selected.add(SdCard.child(CaptureCheck.COMPANIONS_SESSION, e.name));
		}
		assertEquals(2, card.selected.size());
		File into = mFolder.newFolder("SD card");
		assertNull(card.download(into));
		List<String> taken = new ArrayList<String>();
		for (SdCard.SdFile f : card.run.files) {
			taken.add(f.path);
		}
		assertEquals(CaptureCheck.COMPANIONS_DOWNLOADED, taken);
		assertEquals("all eight verified", CaptureCheck.COMPANIONS_DOWNLOADED, card.run.verified);
		assertEquals(0, card.run.companionsLeft);

		// Each at its path on the card, and each what its kind's reader says it is.
		for (String n : Arrays.asList("000", "001")) {
			File data = new File(into, "data/Trial_00/Shimmer_2F31-000/" + n);
			assertNull(SdCard.unverified(data, data.length()));
			File events = new File(into, "events/Trial_00/Shimmer_2F31-000/" + n);
			assertEquals(336, events.length());
			OpenedFile read = OpenedFile.read(n, CsvFiles.readAll(events));
			assertNull(read.refusal);
			assertEquals("the header and 17 records", 17, read.records.size());
			File afp = new File(into, "audio/Trial_00/Shimmer_2F31-000/" + n + ".AFP");
			assertEquals(556, afp.length());
			read = OpenedFile.read(afp.getName(), CsvFiles.readAll(afp));
			assertEquals(2, read.chunks);
			assertEquals(3, read.landmarks);
		}
		File wav = new File(into, "audio/Trial_00/Shimmer_2F31-000/000.WAV");
		assertEquals(712, wav.length());
		assertTrue(OpenedFile.read(wav.getName(), CsvFiles.readAll(wav)).summary.contains("samples: 100"));
		wav = new File(into, "audio/Trial_00/Shimmer_2F31-000/001.WAV");
		assertEquals(812, wav.length());
		assertTrue(OpenedFile.read(wav.getName(), CsvFiles.readAll(wav)).summary.contains("samples: 150"));

		int writes = mSensor.writes().size();
		assertNull(card.deleteVerified());
		List<String> deleted = new ArrayList<String>();
		for (byte[] write : mSensor.writes().subList(writes, mSensor.writes().size())) {
			if ((write[0] & 0xFF) == 0xCA) {
				deleted.add(new String(write, 2, write[1] & 0xFF, StandardCharsets.US_ASCII));
			}
		}
		List<String> expected = new ArrayList<String>(CaptureCheck.COMPANIONS_DOWNLOADED);
		expected.addAll(Arrays.asList("data/Trial_00/Shimmer_2F31-000", "events/Trial_00/Shimmer_2F31-000",
				"audio/Trial_00/Shimmer_2F31-000", "data/Trial_00"));
		assertEquals("the eight in the order downloaded, then the folders, data/'s before its companions'", expected, deleted);
		assertEquals("data", card.at);
		List<String> left = new ArrayList<String>();
		for (SdEntry e : card.entries()) {
			left.add(e.name);
		}
		assertEquals(17, left.size());
		assertFalse(left.contains("Trial_00"));
	}

	// --- Open a file --------------------------------------------------------------------------------

	/** The bytes of each call of one of the library's file-records traces, in order. */
	private static List<byte[]> traceFiles(String trace) throws Exception {
		List<byte[]> files = new ArrayList<byte[]>();
		File traces = new File(System.getProperty("shimmer.traces"));
		String text = new String(CsvFiles.readAll(new File(traces, trace + ".trace")), StandardCharsets.UTF_8);
		for (String line : text.split("\n")) {
			String[] call = line.split("\t", -1);
			if (call[0].equals("call")) {
				// A WAV's call gives the file's length first.
				files.add(RecordedSensor.unhex(call[call.length - 1].trim()));
			}
		}
		return files;
	}

	@Test
	public void aFileIsReadByItsExtensionInAnyCase() {
		assertEquals(OpenedFile.Kind.WAV, OpenedFile.kindOf("000.WAV"));
		assertEquals(OpenedFile.Kind.WAV, OpenedFile.kindOf("000.wav"));
		assertEquals(OpenedFile.Kind.FINGERPRINT, OpenedFile.kindOf("001.Afp"));
		assertEquals(OpenedFile.Kind.EVENT_FILE, OpenedFile.kindOf("000"));
		assertEquals(OpenedFile.Kind.EVENT_FILE, OpenedFile.kindOf("events.csv"));
	}

	@Test
	public void anEventFilesHeaderIsShownAndItsRecordsReplaceTheListUntilALiveRecordClearsIt() throws Exception {
		byte[] bytes = traceFiles("file_records_event_files").get(0);
		assertEquals(336, bytes.length);
		OpenedFile read = OpenedFile.read("000", bytes);
		assertNull(read.refusal);
		assertEquals(OpenedFile.Kind.EVENT_FILE, read.kind);
		assertEquals("000", read.summary.get(0));
		assertEquals("version: 1", read.summary.get(1));
		assertTrue(read.summary.toString(), read.summary.contains("hardware_version: 10"));
		assertTrue(read.summary.toString(), read.summary.contains("rtc_offset_ticks: 0"));
		assertEquals("the header's 16 fields", 17, read.summary.size());
		assertEquals(17, read.records.size());
		assertEquals("Button pressed", read.records.get(0).text);
		assertEquals(com.shimmerresearch.hostcore.logandstream.EventRecord.EDGE, read.records.get(0).kind);

		EventMarkers markers = new EventMarkers();
		markers.turnedOn();
		markers.add(0, 0, "Initial state");
		assertTrue(read.showIn(markers));
		assertEquals("000", markers.file());
		assertEquals(17, markers.count());
		assertEquals("the newest first", read.records.get(16).seq, markers.listed().get(0).seq);
		File saved = markers.saveCsv(mFolder.getRoot(), 1794821400125L);
		assertTrue(saved.getName(), saved.getName().startsWith("events_file_"));
		assertEquals(1 + 17, new String(CsvFiles.readAll(saved), StandardCharsets.UTF_8).split("\r\n").length);

		// A live record clears the file's and starts the list afresh.
		markers.add(1, 32768, "Button released");
		assertNull(markers.file());
		assertEquals(1, markers.count());
	}

	@Test
	public void aWavAndAFingerprintFileAreSummarisedAndLeaveTheListAsItWas() throws Exception {
		EventMarkers markers = new EventMarkers();
		markers.add(0, 0, "Initial state");
		int changes = markers.changes();
		OpenedFile read = OpenedFile.read("000.WAV", traceFiles("file_records_audio_wav_headers").get(0));
		assertNull(read.refusal);
		assertEquals("000.WAV", read.summary.get(0));
		assertEquals("format_version: 1", read.summary.get(1));
		assertTrue(read.summary.toString(), read.summary.contains("hardware_version: 10"));
		assertTrue(read.showIn(markers));

		read = OpenedFile.read("000.afp", traceFiles("file_records_audio_fingerprint_files").get(0));
		assertNull(read.refusal);
		assertEquals(OpenedFile.Kind.FINGERPRINT, read.kind);
		assertEquals(2, read.chunks);
		assertEquals(3, read.landmarks);
		assertEquals("CHUNK records: 2", read.summary.get(read.summary.size() - 2));
		assertEquals("LANDMARK records: 3", read.summary.get(read.summary.size() - 1));
		assertTrue(read.showIn(markers));
		assertEquals(changes, markers.changes());
		assertNull(markers.file());
	}

	@Test
	public void aFileTheLibraryRefusesShowsItsRefusalAndTheListIsUnchanged() throws Exception {
		EventMarkers markers = new EventMarkers();
		markers.add(0, 0, "Initial state");
		int changes = markers.changes();
		// A WAV opened as a fingerprint file; and an empty event file.
		byte[] wav = traceFiles("file_records_audio_wav_headers").get(0);
		for (OpenedFile read : Arrays.asList(OpenedFile.read("000.AFP", wav), OpenedFile.read("000", new byte[0]))) {
			assertTrue(read.summary.toString(), read.refusal != null && !read.refusal.isEmpty());
			assertEquals(Arrays.asList(read.name, read.refusal), read.summary);
			assertFalse(read.showIn(markers));
			assertEquals(changes, markers.changes());
			assertEquals(1, markers.count());
			assertNull(markers.file());
		}
		assertEquals("not a fingerprint file: it starts \"RIFF\", not \"SAFP\"", OpenedFile.read("000.AFP", wav).refusal);
		assertEquals("too short to be an event file", OpenedFile.read("000", new byte[0]).refusal);
	}

	@Test
	public void theBluetoothModuleIsShownByTheLibrarysLabelAndLoggedWithItsOwnTextAfterIt() {
		assertTrue(FiguresText.chosen(mDevice.figures()), FiguresText.chosen(mDevice.figures()).contains("Bluetooth module    not read"));
		assertTrue(String.join("\n", mLog), mDevice.readBluetoothModule());
		DeviceFigures f = mDevice.figures();
		assertEquals("IF820 v1.4.16.16", f.bluetoothModuleLabel);
		assertEquals("CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1", f.bluetoothModule);
		assertTrue(FiguresText.chosen(f), FiguresText.chosen(f).contains("Bluetooth module    IF820 v1.4.16.16" + System.lineSeparator()));
		String line = "Bluetooth module: IF820 v1.4.16.16 (CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1)";
		boolean logged = false;
		for (String entry : mLog) {
			logged |= entry.endsWith(line);
		}
		assertTrue(String.join("\n", mLog), logged);
	}

	/** A Shimmer3R on LogAndStream before v1.01.022: the library's refusal, and that a firmware update would mend it. */
	@Test
	public void aModuleThatAFirmwareUpdateWouldAllowIsRefusedSayingSo() throws Exception {
		File traces = new File(System.getProperty("shimmer.traces"));
		String trace = new String(CsvFiles.readAll(new File(traces, "shimmer3r_session.trace")), StandardCharsets.UTF_8);
		Device old = new Device(RecordedSensor.NAME, new RecordedSensor(Collections.singletonList(trace)), new Device.Listener() {
			@Override
			public void onLog(LogEntry entry) {
				mLog.add(entry.line());
			}

			@Override
			public void onSample(double[] values) {
			}
		});
		try {
			assertTrue(String.join("\n", mLog), old.connect());
			assertEquals("the module update needs LogAndStream v1.01.022 or later on the sensor: update the firmware first",
					old.moduleUpdateBlocked());
			assertNull(old.updateModule(new byte[16]));
		} finally {
			old.disconnect();
		}
		// The app's own reasons stand as they are.
		assertEquals("not connected and READY", old.moduleUpdateBlocked());
	}

	@Test
	public void theBluetoothModuleTakesAnImageInWritesOf512BytesAndRestarts() {
		assertEquals(null, mDevice.moduleUpdateBlocked());
		byte[] image = new byte[1300];
		for (int i = 0; i < image.length; i++) {
			image[i] = (byte) (i * 7 + 3);
		}
		assertEquals("if820.bin, 1.3 KB, CRC-32 5d8caf24", ModuleUpdate.imageLine("if820.bin", image));
		assertEquals("empty.bin, 0 B, CRC-32 00000000", ModuleUpdate.imageLine("empty.bin", new byte[0]));
		ModuleUpdate.Result r = mDevice.updateModule(image);
		assertNotNull(r);
		assertTrue(r.describe(), r.complete);
		assertEquals(512, r.chunk);
		assertEquals(1300, r.bytes);
		assertEquals(1300, mDevice.figures().moduleSent);
		assertTrue("the session ended as the module restarted", mDevice.waitFor(5, f -> f.ended));
	}

	/** A companion ticked with its data file is taken once, as a companion; ticked itself, by its kind; in Consensys' layout it stays. */
	@Test
	public void aCompanionTickedItselfIsTakenOnceAndStaysInConsensysLayout() {
		SdCard.SdFile data = new SdCard.SdFile("data/T/S-000/000", 10);
		SdCard.SdFile event = new SdCard.SdFile("events/T/S-000/000", 4);
		SdCard.SdFile wav = new SdCard.SdFile("audio/T/S-000/000.WAV", 6);
		java.util.function.Predicate<String> companion = path -> !path.startsWith("data/");
		java.util.function.Function<String, List<SdCard.SdFile>> of = path -> path.equals(data.path)
				? Arrays.asList(new SdCard.SdFile(event.path, 4, OpenedFile.Kind.EVENT_FILE), new SdCard.SdFile(wav.path, 6, OpenedFile.Kind.WAV))
				: Collections.<SdCard.SdFile>emptyList();

		SdCard.Plan off = SdCard.plan(Arrays.asList(event, data, wav), false, companion, of);
		List<String> taken = new ArrayList<String>();
		for (SdCard.SdFile f : off.files) {
			taken.add(f.path + " " + f.companion);
		}
		assertEquals(Arrays.asList("events/T/S-000/000 EVENT_FILE", "data/T/S-000/000 null", "audio/T/S-000/000.WAV WAV"), taken);
		assertEquals(0, off.left);

		SdCard.Plan on = SdCard.plan(Arrays.asList(event, data, wav), true, companion, of);
		assertEquals(1, on.files.size());
		assertEquals(data.path, on.files.get(0).path);
		assertEquals(2, on.left);
		assertTrue(SdCard.plan(Arrays.asList(event), true, companion, of).files.isEmpty());
	}

	/**
	 * bindings/CAPTURE.md: a file is made only inside the folder chosen. A path from a device that
	 * is not what it says, which would leave it, is refused and nothing is made: by the library's
	 * word on the path, and by the app's own check of where the file would lie.
	 */
	@Test
	public void aCardPathThatWouldLeaveTheChosenFolderMakesNothing() throws Exception {
		File root = mFolder.newFolder("root");
		File chosen = new File(root, "chosen");
		assertTrue(chosen.mkdir());
		for (boolean consensys : new boolean[] { false, true }) {
			for (String hostile : Arrays.asList("../escaped", "data/../../escaped", "data//000")) {
				SdCard card = new SdCard(mDevice);
				card.run = new SdCard.Run(null, chosen, "stamp", consensys,
						Collections.singletonList(new SdCard.SdFile(hostile, 4)));
				String problem = card.resume();
				assertNotNull(hostile, problem);
				assertTrue(problem, problem.contains("outside"));
			}
		}
		assertEquals(Collections.singletonList("chosen"), Arrays.asList(root.list()));
		assertEquals(0, chosen.list().length);

		// The app's own check, whatever the library says.
		for (String hostile : Arrays.asList("../escaped", "a/../../escaped", "", "..")) {
			assertNull(hostile, SdCard.inside(chosen, hostile));
		}
		assertEquals(new File(chosen, "data" + File.separator + "000").getCanonicalFile(), SdCard.inside(chosen, "data/000"));
		assertEquals(new File(chosen, "000").getCanonicalFile(), SdCard.inside(chosen, "data/../000"));
	}
}
