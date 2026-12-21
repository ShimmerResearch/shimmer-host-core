package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;

import org.junit.After;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import com.shimmerresearch.hostcore.Setting;
import com.shimmerresearch.hostcore.logandstream.Configuration;
import com.shimmerresearch.hostcore.logandstream.EventRecord;

/**
 * The event markers and audio view of bindings/CAPTURE.md: the records listed and those the link lost
 * counted; then, against the recorded sensor, what the two probes said, the three settings written
 * as the recorded view writes them, the markers on and listed, both statuses read and the markers
 * off; and the question Write asks before an Audio Recording that keeps raw audio. Then the records
 * on the plot, placed as "Checked with no hardware" has every app place them; the list saved as
 * CSV; and an event file, a WAV and a fingerprint file opened, each the bytes of the library's
 * conformance traces.
 */
public class MarkersTest {

	@Rule
	public TemporaryFolder folder = new TemporaryFolder();

	private final List<String> log = Collections.synchronizedList(new ArrayList<String>());
	private RecordedSensor sensor;
	private Device device;

	private void connect() throws Exception {
		sensor = RecordedSensor.forCapture(RecordingTest.TRACES);
		device = new Device(RecordedSensor.NAME, sensor, false, log::add);
		assertTrue("connected: " + log, device.connect());
	}

	@After
	public void disconnect() {
		if (device != null) {
			device.disconnect();
		}
	}

	private static List<String> listed(Markers markers) {
		List<String> rows = new ArrayList<String>();
		for (Markers.Row row : markers.rows()) {
			rows.add(row.toString());
		}
		return rows;
	}

	@Test
	public void theRecordsAreListedNewestFirstWithTheirTimeInSeconds() {
		Markers markers = new Markers();
		markers.optedIn();
		markers.add(0, 32768, "Initial state");
		markers.add(1, 3 * 32768 / 2, "Button pressed");
		assertEquals(Arrays.asList("1 Button pressed", "0 Initial state"), listed(markers));
		assertEquals(1.5, markers.rows().get(0).seconds, 0);
		assertEquals(1.0, markers.rows().get(1).seconds, 0);
		assertEquals(0, markers.lost());
		assertEquals(2, markers.size());
	}

	@Test
	public void aGapInTheSequenceNumbersIsRecordsTheLinkLost() {
		Markers markers = new Markers();
		markers.optedIn();
		markers.add(0, 0, "Initial state");
		markers.add(1, 1, "Button pressed");
		assertEquals(0, markers.lost());
		markers.add(4, 2, "Button released");
		assertEquals("2 and 3 never came", 2, markers.lost());
		markers.add(5, 3, "Button pressed");
		assertEquals(2, markers.lost());

		// The link numbers its records from 0 at the opt-in: a first record that is not 0 has lost those before it.
		Markers late = new Markers();
		late.optedIn();
		late.add(1, 0, "Button pressed");
		assertEquals(1, late.lost());

		// A sequence number is 16 bits: 65535 is followed by 0.
		Markers wrapping = new Markers();
		wrapping.add(65534, 0, "TTL high");
		wrapping.add(65535, 1, "TTL low");
		wrapping.add(0, 2, "TTL high");
		assertEquals(0, wrapping.lost());
		wrapping.add(2, 3, "TTL high");
		assertEquals(1, wrapping.lost());

		// A gap across the wrap: after 65534, 65535 and 0 never came, and 1 did.
		Markers across = new Markers();
		across.add(65533, 0, "TTL high");
		across.add(65534, 1, "TTL low");
		across.add(1, 2, "TTL high");
		assertEquals(2, across.lost());
		across.add(2, 3, "TTL low");
		assertEquals(2, across.lost());
	}

	@Test
	public void theLast200AreKeptAndClearEmptiesTheListAndTheCount() {
		Markers markers = new Markers();
		for (int seq = 0; seq <= 250; seq++) {
			if (seq != 100) {
				markers.add(seq, seq, "TTL high");
			}
		}
		assertEquals(Markers.KEEP, markers.size());
		assertEquals("250 TTL high", markers.rows().get(0).toString());
		assertEquals("50 TTL high", markers.rows().get(Markers.KEEP - 1).toString());
		assertEquals("100 never came", 1, markers.lost());
		long changes = markers.changes();
		markers.clear();
		assertEquals(0, markers.size());
		assertEquals(0, markers.lost());
		assertTrue(markers.changes() > changes);
		// The sequence goes on from where it was.
		markers.add(251, 251, "TTL low");
		assertEquals(0, markers.lost());
	}

	/** The one configuration write of the recorded view, as its trace holds it. */
	private static String recordedWrite() throws Exception {
		for (String line : Files.readAllLines(new File(RecordingTest.TRACES, "logandstream/events_and_audio_view.trace").toPath(),
				StandardCharsets.UTF_8)) {
			if (line.startsWith("write\t8c")) {
				return line.substring("write\t".length());
			}
		}
		throw new AssertionError("the trace writes no configuration");
	}

	@Test
	public void theViewAsTheRecordedSensorHoldsIt() throws Exception {
		connect();
		// Both probes were asked when it connected, and both said yes.
		Figures f = device.figures();
		assertTrue(f.ready());
		assertEquals(Boolean.TRUE, f.eventMarkers);
		assertEquals(Boolean.TRUE, f.audio);
		assertTrue(f.details().toString(),
				f.details().contains("The firmware has the event markers: yes; audio recording: yes"));
		// Off after connecting: the probe is itself a turning off.
		assertEquals(Boolean.FALSE, f.eventStream);
		assertTrue(f.details().toString(), f.details().contains("Event markers: off"));
		// The status's two audio flags, where the firmware records audio.
		assertTrue(f.details().get(1), f.details().get(1).endsWith(", recording audio no, audio fault no"));

		// The configuration taken after the probes has their settings; the three edits, checked and written.
		int before = sensor.writes().size();
		try (Configuration c = device.editConfiguration()) {
			List<String> keys = new ArrayList<String>();
			for (Setting s : c.getSettings()) {
				keys.add(s.key);
			}
			assertTrue(keys.toString(), keys.containsAll(Arrays.asList("button_mode", "ttl_input", "audio_mode", "sound_level")));
			// Its button mode is "As before": the log triggers are held, with why, until the mode leaves it.
			assertFalse(keys.toString(), keys.contains("log_triggers"));
			boolean held = false;
			for (FormRows.Held h : FormRows.heldSettings(c)) {
				held |= h.key.equals("log_triggers") && h.why.contains("As before");
			}
			assertTrue(held);
			c.set("button_mode", 5);
			c.set("ttl_input", 1);
			c.set("audio_mode", 1);
			assertEquals(2, Configure.changedBytes(c.getBytes(), device.deviceConfiguration()));
			// The fingerprint keeps no raw audio: Write does not ask.
			assertTrue(device.writeEdit(c, question -> {
				throw new AssertionError("asked: " + question);
			}));
		}
		f = device.figures();
		assertEquals("the firmware's checks changed nothing", Integer.valueOf(0), f.firmwareChecks);
		assertEquals(Boolean.TRUE, f.configurationComplete);
		List<String> configurationWrites = new ArrayList<String>();
		for (byte[] write : sensor.writes().subList(before, sensor.writes().size())) {
			if ((write[0] & 0xFF) == 0x8C) {
				configurationWrites.add(RecordedSensor.hex(write));
			}
		}
		assertEquals("one configuration write, the trace's byte for byte", Collections.singletonList(recordedWrite()),
				configurationWrites);
		byte[] back = device.deviceConfiguration();
		assertEquals(0x25, back[232] & 0xFF);
		assertEquals(0x01, back[233] & 0xFF);

		// The markers on: the inputs' state, then a press about 1.5 s later and its release 250 ms after.
		assertTrue(device.setEventMarkers(true));
		assertTrue("three records: " + listed(device.markers), Device.await(() -> device.markers.size() >= 3, 5000));
		assertTrue("listed and not drawn: the device is not streaming", device.plot.markers().isEmpty());
		assertEquals(Arrays.asList("2 Button released", "1 Button pressed", "0 Initial state"), listed(device.markers));
		assertEquals(0, device.markers.lost());
		List<Markers.Row> rows = device.markers.rows();
		assertEquals(1.5, rows.get(1).seconds - rows.get(2).seconds, 0.05);
		assertEquals(0.25, rows.get(0).seconds - rows.get(1).seconds, 0.001);
		f = device.figures();
		assertEquals(Boolean.TRUE, f.eventStream);
		assertTrue(f.eventStreamResult, f.eventStreamResult.startsWith("event stream on: acknowledged"));

		assertTrue(device.readEventStatus());
		assertTrue(device.readAudioStatus());
		f = device.figures();
		assertTrue(f.eventStatus, f.eventStatus.startsWith("inputs 0x03, streaming, TTL armed"));
		assertTrue(f.audioStatus, f.audioStatus.startsWith("mode 1, Off, fault: None"));
		assertTrue(f.details().toString(), f.details().contains("Event status: " + f.eventStatus));
		assertTrue(f.details().toString(), f.details().contains("Audio status: " + f.audioStatus));

		assertTrue(device.setEventMarkers(false));
		f = device.figures();
		assertEquals(Boolean.FALSE, f.eventStream);
		assertEquals("event stream off: acknowledged; the firmware has the event channel", f.eventStreamResult);
		assertTrue(f.details().toString(), f.details().contains("Event markers: off; " + f.eventStreamResult));
		assertEquals(log.toString(), 0, f.errors);
	}

	@Test
	public void writeAsksBeforeRawAudioAndWritesNothingIfTheAnswerIsNo() throws Exception {
		connect();
		try (Configuration c = device.editConfiguration()) {
			// The fingerprint and raw audio: asked, and the answer is no.
			c.set("audio_mode", 2);
			int writes = sensor.writes().size();
			int configurationWrites = device.figures().configurationWrites;
			List<String> asked = new ArrayList<String>();
			assertFalse(device.writeEdit(c, question -> {
				asked.add(question);
				return false;
			}));
			assertEquals(Collections.singletonList(Device.RAW_AUDIO_QUESTION), asked);
			assertTrue(Device.RAW_AUDIO_QUESTION.startsWith("Raw audio records speech."));
			assertEquals("nothing reached the device", writes, sensor.writes().size());
			Figures f = device.figures();
			assertEquals(configurationWrites, f.configurationWrites);
			assertEquals(Boolean.FALSE, f.configurationComplete);
			assertTrue(f.configurationResult, f.configurationResult.startsWith("not written: "));
			assertEquals(0, f.errors);

			// A mode that keeps no raw audio is not asked about: the fingerprint, and off.
			c.set("audio_mode", 1);
			assertNull(device.checkEdit(c).question);
			c.set("audio_mode", 0);
			assertNull(device.checkEdit(c).question);
			assertEquals(0, device.checkEdit(c).corrected);

			// Raw audio only: asked, and written once the answer is yes.
			c.set("audio_mode", 3);
			asked.clear();
			assertTrue(device.writeEdit(c, question -> {
				asked.add(question);
				return true;
			}));
			assertEquals(1, asked.size());
			assertEquals(configurationWrites + 1, device.figures().configurationWrites);
			assertTrue(sensor.writes().size() > writes);
		}
	}

	/**
	 * A firmware with neither (the trace whose probe is refused, on the one release whose audio probe
	 * is sent, and goes unanswered): the markers are not turned on, and each status read is the
	 * library's refusal, saying why.
	 */
	@Test
	public void whereTheFirmwareHasNeitherTheMarkersAreNotTurnedOnAndTheLibraryRefusesTheStatuses() throws Exception {
		sensor = new RecordedSensor(
				RecordedSensor.read(RecordingTest.TRACES, Collections.singletonList("event_channel_probe_refused")), "Recorded");
		device = new Device(RecordedSensor.NAME, sensor, false, log::add);
		assertTrue("connected: " + log, device.connect());
		Figures f = device.figures();
		assertTrue(log.toString(), f.ready());
		assertEquals(Boolean.FALSE, f.eventMarkers);
		assertEquals(Boolean.FALSE, f.audio);
		assertNull("never on or off: the firmware has none", f.eventStream);
		assertTrue(f.details().toString(),
				f.details().contains("The firmware has the event markers: no; audio recording: no"));
		try (Configuration c = device.editConfiguration()) {
			for (Setting s : c.getSettings()) {
				assertFalse(s.key, Arrays.asList("button_mode", "ttl_input", "audio_mode", "sound_level").contains(s.key));
			}
		}

		int writes = sensor.writes().size();
		assertFalse(device.setEventMarkers(true));
		assertTrue(log.toString(), log.contains("WARN event markers on: " + Device.NO_EVENT_MARKERS));
		assertTrue(device.readEventStatus());
		assertTrue(device.readAudioStatus());
		assertEquals("nothing was sent", writes, sensor.writes().size());
		f = device.figures();
		assertEquals("read_event_channel_status() not sent; the firmware has no event channel", f.eventStatus);
		assertTrue(f.audioStatus, f.audioStatus.startsWith("read_audio_status() not sent; "));
		assertEquals(log.toString(), 0, f.errors);
		assertTrue(f.ready());
	}

	@Test
	public void overUsbTheViewIsRefusedSayingWhyAndWriteMakesNoChecks() throws Exception {
		device = new Device(RecordedSensor.USB_NAME, RecordedSensor.forUsb(RecordingTest.TRACES), true, log::add);
		assertTrue("connected: " + log, device.connect());
		assertFalse(device.setEventMarkers(true));
		assertFalse(device.readEventStatus());
		assertFalse(device.readAudioStatus());
		assertTrue(log.toString(), log.contains("WARN " + Device.NOT_OVER_USB.get("event markers and audio")));
		Figures f = device.figures();
		assertNull(f.eventMarkers);
		assertNull(f.audio);
		assertEquals(0, f.errors);
		for (String line : f.details()) {
			assertFalse(line, line.contains("vent markers"));
		}
		try (Configuration c = device.editConfiguration()) {
			Device.Checked checked = device.checkEdit(c);
			assertEquals("the dock protocol has no such checks", -1, checked.corrected);
			assertNull(checked.question);
		}
	}

	// --- On the plot ---------------------------------------------------------------------------------

	/** The placement table of "Checked with no hardware": a record's ticks, the latest sample's raw Timestamp, where it is drawn. */
	@Test
	public void eachRecordIsPlacedByItsSigned24BitDistanceFromTheLatestSample() {
		double[][] cases = { { 1000000L, 967232L, 13.5 }, { 83616L, 100000L, 12.0 },
				// The timestamp wrapped since; and before the wrap.
				{ 16777472L, 16776960L, 12.515625 }, { 16776960L, 256L, 12.484375 },
				// 0x0123456789AB: only its low 24 bits count.
				{ 1250999896491L, 6782174L, 12.600006103515625 },
				// Half the 24 bits away is the most it can be behind.
				{ 8388608L, 0L, -243.5 } };
		for (double[] c : cases) {
			assertEquals((long) c[0] + " from " + (long) c[1], c[2], Markers.placed((long) c[0], (long) c[1], 12.5), 0);
		}
		assertEquals(-8388608, Markers.ticksFrom(0, 8388608));
		assertEquals(8388607, Markers.ticksFrom(0, 8388607));
	}

	@Test
	public void theEdgesAndLossesAreDrawnFromTheFirstSampleTheLast500KeptAndClearEmptiesThem() {
		PlotBuffer plot = new PlotBuffer();
		assertFalse("before the stream's first sample", plot.mark(1000000, "Button pressed", EventRecord.CHANNEL_BUTTON));
		plot.add(12_500, new double[0], 967232);
		assertTrue(plot.mark(1000000, "Button pressed", EventRecord.CHANNEL_BUTTON));
		// A record that arrives after packets sampled later than its edge is kept in time order.
		assertTrue(plot.mark(83616 + 967232 - 100000, "TTL high", EventRecord.CHANNEL_TTL));
		List<PlotBuffer.Marker> markers = plot.markers();
		assertEquals(2, markers.size());
		assertEquals(12_000, markers.get(0).timeMs, 1e-9);
		assertEquals("TTL high", markers.get(0).label);
		assertEquals(EventRecord.CHANNEL_TTL, markers.get(0).channel);
		assertEquals(13_500, markers.get(1).timeMs, 1e-9);

		for (int i = 0; i < PlotBuffer.KEEP_MARKERS; i++) {
			plot.mark(967232 + 32768 + i, "TTL low", EventRecord.CHANNEL_TTL);
		}
		markers = plot.markers();
		assertEquals(PlotBuffer.KEEP_MARKERS, markers.size());
		assertEquals("the oldest went first", "TTL low", markers.get(0).label);
		plot.clear();
		assertTrue(plot.markers().isEmpty());
		assertFalse("cleared with the samples", plot.mark(1000000, "Button pressed", EventRecord.CHANNEL_BUTTON));

		// Only an edge (1) and a loss of edges (4) are drawn.
		int[] drawn = new int[5];
		for (int kind = 1; kind <= 4; kind++) {
			drawn[kind] = new Markers.Row(0, kind, 0, 0, 0, 0, 0, "").drawn() ? 1 : 0;
		}
		assertEquals("[0, 1, 0, 0, 1]", Arrays.toString(drawn));
	}

	@Test
	public void aLabelCloserThan40PixelsToTheOneBeforeIsLeftOut() {
		assertEquals("[true, false, true, false, true, true]",
				Arrays.toString(PlotView.labelled(new double[] { 0, 39, 40, 79.5, 80, 200 })));
		assertEquals(0, PlotView.labelled(new double[0]).length);
	}

	// --- Save as CSV ---------------------------------------------------------------------------------

	/** The time table of "Checked with no hardware": a record's unix_ms and time_utc. */
	@Test
	public void eachRecordsTimeIsItsTicksPlusTheFilesOffsetOver32768() {
		assertEquals("1794821400125.000", Markers.unixMsText(Markers.unixMs(58812707639296L, 0)));
		assertEquals("2026-11-16T09:30:00.125Z", Markers.timeUtc(Markers.unixMs(58812707639296L, 0)));
		assertEquals("1794821400125.031", Markers.unixMsText(Markers.unixMs(58812707639297L, 0)));
		assertEquals("2026-11-16T09:30:00.125Z", Markers.timeUtc(Markers.unixMs(58812707639297L, 0)));
		assertEquals("1794817800125.000", Markers.unixMsText(Markers.unixMs(58812707639296L, -117964800L)));
		assertEquals("2026-11-16T08:30:00.125Z", Markers.timeUtc(Markers.unixMs(58812707639296L, -117964800L)));
	}

	@Test
	public void theCsvIsNamedForItsSourceAndTimeWithARowARecordAndCrlfLineEnds() throws Exception {
		assertEquals("events_live_2026-11-16T09-30-00-125Z.csv", Markers.csvName(Markers.LIVE, 1794821400125L));
		assertEquals("events_file_2026-11-16T09-30-00-125Z.csv", Markers.csvName(Markers.FILE, 1794821400125L));
		assertEquals("source,seq,type,event,channel,button,ttl,flags,ticks,unix_ms,time_utc,dropped",
				String.join(",", Markers.CSV_NAMES));

		Markers live = new Markers();
		live.optedIn();
		live.add(new Markers.Row(0, EventRecord.INITIAL_STATE, 0, 58812707639000L, EventRecord.CHANNEL_NONE,
				EventRecord.INPUT_TTL, 0, "Initial state"));
		live.add(new Markers.Row(1, EventRecord.EDGE, EventRecord.FLAG_SYNTHESIZED, 58812707639297L,
				EventRecord.CHANNEL_BUTTON, EventRecord.INPUT_BUTTON | EventRecord.INPUT_TTL, 3, "Button pressed"));
		assertEquals(
				Arrays.asList("live", "1", "1", "Button pressed", "0", "1", "1", "0x02", "58812707639297", "1794821400125.031",
						"2026-11-16T09:30:00.125Z", "3"),
				Markers.csvRow(Markers.LIVE, live.rows().get(0), 0));
		File saved = live.saveCsv(folder.getRoot(), 1794821400125L);
		assertEquals("events_live_2026-11-16T09-30-00-125Z.csv", saved.getName());
		String text = new String(Files.readAllBytes(saved.toPath()), StandardCharsets.UTF_8);
		assertEquals("source,seq,type,event,channel,button,ttl,flags,ticks,unix_ms,time_utc,dropped\r\n"
				+ "live,0,2,Initial state,,0,1,0x00,58812707639000,1794821400115.967,2026-11-16T09:30:00.115Z,0\r\n"
				+ "live,1,1,Button pressed,0,1,1,0x02,58812707639297,1794821400125.031,2026-11-16T09:30:00.125Z,3\r\n", text);

		// A file's record: its time from the file's offset, the TTL input's channel, a cell with a comma quoted.
		Markers.Row fromFile = new Markers.Row(7, EventRecord.EDGE, EventRecord.FLAG_HW_CAPTURE, 58812707639296L,
				EventRecord.CHANNEL_TTL, 0, 0, "TTL low, late");
		assertEquals(Arrays.asList("file", "7", "1", "\"TTL low, late\"", "1", "0", "0", "0x01", "58812707639296",
				"1794817800125.000", "2026-11-16T08:30:00.125Z", "0"), Markers.csvRow(Markers.FILE, fromFile, -117964800L));
	}

	// --- Open a file ---------------------------------------------------------------------------------

	/** The bytes of each call of one of the library's file-records traces, in order. */
	private static List<byte[]> traceFiles(String trace) throws Exception {
		List<byte[]> files = new ArrayList<byte[]>();
		for (String line : Files.readAllLines(RecordedSensor.find(RecordingTest.TRACES, trace).toPath(),
				StandardCharsets.UTF_8)) {
			String[] call = line.split("\t", -1);
			if (call[0].equals("call")) {
				// A WAV's call gives the file's length first.
				files.add(RecordedSensor.unhex(call[call.length - 1]));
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
		assertTrue(read.summary.toString(), read.summary.contains("complete: 1"));
		assertEquals("the header's 16 fields", 17, read.summary.size());
		assertEquals(17, read.records.size());
		assertEquals("Button pressed", read.records.get(0).text);
		assertEquals(EventRecord.EDGE, read.records.get(0).kind);

		Markers markers = new Markers();
		markers.optedIn();
		markers.add(0, 0, "Initial state");
		markers.showFile(read.name, read.rtcOffsetTicks, read.records);
		assertEquals("000", markers.file());
		assertEquals(17, markers.count());
		assertEquals("the newest first", read.records.get(16).toString(), markers.rows().get(0).toString());
		assertEquals(0, markers.lost());
		File saved = markers.saveCsv(folder.getRoot(), 1794821400125L);
		assertTrue(saved.getName(), saved.getName().startsWith("events_file_"));
		assertEquals(1 + 17, Files.readAllLines(saved.toPath(), StandardCharsets.UTF_8).size());

		// A live record clears the file's and starts the list afresh.
		markers.add(1, 32768, "Button released");
		assertNull(markers.file());
		assertEquals(Collections.singletonList("1 Button released"), listed(markers));
		assertEquals(0, markers.lost());
	}

	@Test
	public void aWavAndAFingerprintFileAreSummarisedAndLeaveTheListAsItWas() throws Exception {
		byte[] wav = traceFiles("file_records_audio_wav_headers").get(0);
		OpenedFile read = OpenedFile.read("000.WAV", wav);
		assertNull(read.refusal);
		assertEquals("000.WAV", read.summary.get(0));
		assertEquals("format_version: 1", read.summary.get(1));
		assertTrue(read.summary.toString(), read.summary.contains("hardware_version: 10"));
		assertTrue(read.records.isEmpty());

		byte[] afp = traceFiles("file_records_audio_fingerprint_files").get(0);
		read = OpenedFile.read("000.afp", afp);
		assertNull(read.refusal);
		assertEquals(OpenedFile.Kind.FINGERPRINT, read.kind);
		assertEquals(2, read.chunks);
		assertEquals(3, read.landmarks);
		assertEquals("CHUNK records: 2", read.summary.get(read.summary.size() - 2));
		assertEquals("LANDMARK records: 3", read.summary.get(read.summary.size() - 1));
		assertTrue(read.records.isEmpty());
	}

	@Test
	public void aFileTheLibraryRefusesShowsItsRefusalAndTheListIsUnchanged() throws Exception {
		Markers markers = new Markers();
		markers.optedIn();
		markers.add(0, 0, "Initial state");
		long changes = markers.changes();
		// A WAV opened as a fingerprint file; and an empty event file.
		byte[] wav = traceFiles("file_records_audio_wav_headers").get(0);
		for (OpenedFile read : Arrays.asList(OpenedFile.read("000.AFP", wav), OpenedFile.read("000", new byte[0]))) {
			assertTrue(read.summary.toString(), read.refusal != null && !read.refusal.isEmpty());
			assertEquals(Arrays.asList(read.name, read.refusal), read.summary);
			assertFalse(read.showIn(markers));
			assertEquals(changes, markers.changes());
			assertEquals(Collections.singletonList("0 Initial state"), listed(markers));
			assertNull(markers.file());
		}
		assertEquals("not a fingerprint file: it starts \"RIFF\", not \"SAFP\"", OpenedFile.read("000.AFP", wav).refusal);
		assertEquals("too short to be an event file", OpenedFile.read("000", new byte[0]).refusal);

		// A WAV read leaves it too; an event file read takes its place.
		assertTrue(OpenedFile.read("000.WAV", wav).showIn(markers));
		assertEquals(changes, markers.changes());
		assertTrue(OpenedFile.read("000", traceFiles("file_records_event_files").get(0)).showIn(markers));
		assertEquals("000", markers.file());
	}
}
