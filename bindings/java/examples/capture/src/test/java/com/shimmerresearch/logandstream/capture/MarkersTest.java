package com.shimmerresearch.logandstream.capture;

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
import org.junit.Test;

import com.shimmerresearch.logandstream.Configuration;

/**
 * The event markers and audio view of bindings/CAPTURE.md: the records listed and those the link lost
 * counted; then, against the recorded sensor, what the two probes said, the three settings written
 * as the recorded view writes them, the markers on and listed, both statuses read and the markers
 * off; and the question Write asks before an Audio Recording that keeps raw audio.
 */
public class MarkersTest {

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
		for (String line : Files.readAllLines(new File(RecordingTest.TRACES, "events_and_audio_view.trace").toPath(),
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
			for (Configuration.Setting s : c.getSettings()) {
				keys.add(s.key);
			}
			assertTrue(keys.toString(),
					keys.containsAll(Arrays.asList("button_mode", "log_triggers", "ttl_input", "audio_mode", "sound_level")));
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
			for (Configuration.Setting s : c.getSettings()) {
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
}
