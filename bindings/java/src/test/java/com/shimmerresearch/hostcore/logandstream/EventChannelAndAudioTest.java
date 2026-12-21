package com.shimmerresearch.hostcore.logandstream;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

import org.junit.Test;

import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.Output;
import com.shimmerresearch.hostcore.Setting;
import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.TraceReplayTest;

/**
 * The event channel and audio recording (C ABI 22) as a host reads them: each event's values by
 * name, the status's two audio flags, and configuration bytes 232 and 233 with the firmware's checks.
 * The devices are the conformance traces'; the values themselves are the core's, replayed by
 * {@link TraceReplayTest}.
 */
public class EventChannelAndAudioTest {

	/** Makes a trace's calls on {@code p}, the queries left out; every event they produced, in order. */
	static List<Event> replay(LogAndStreamProtocol p, String trace) throws IOException {
		List<Event> events = new ArrayList<Event>();
		for (String line : Files.readAllLines(TraceReplayTest.trace(trace).toPath(), StandardCharsets.UTF_8)) {
			String[] call = line.split("\t", -1);
			if (!call[0].equals("call")) {
				continue;
			}
			long mono = Long.parseLong(call[2]);
			long wall = Long.parseLong(call[3]);
			Output out;
			switch (call[1]) {
			case "connect":
				out = p.connect(mono, wall);
				break;
			case "receive":
				out = p.receive(TraceReplayTest.unhex(call[4]), mono, wall);
				break;
			case "tick":
				out = p.tick(mono, wall);
				break;
			case "probeevents":
				out = p.probeEventChannel(mono, wall);
				break;
			case "eventstream":
				out = p.setEventStream(call[4].equals("1"), mono, wall);
				break;
			case "readeventstatus":
				out = p.readEventChannelStatus(mono, wall);
				break;
			case "probeaudio":
				out = p.probeAudio(mono, wall);
				break;
			case "readaudiostatus":
				out = p.readAudioStatus(mono, wall);
				break;
			case "readstatus":
				out = p.readStatus(mono, wall);
				break;
			case "linklost":
				out = p.linkLost(call[4], mono, wall);
				break;
			case "eventchannel":
			case "audio":
			case "firmwarerules":
				continue;
			default:
				throw new AssertionError(trace + ": unknown call " + call[1]);
			}
			events.addAll(out.getEvents());
		}
		return events;
	}

	private static List<Event> ofType(List<Event> events, Event.Type type) {
		List<Event> found = new ArrayList<Event>();
		for (Event e : events) {
			if (e.type == type) {
				found.add(e);
			}
		}
		return found;
	}

	private static List<String> keys(Configuration c) {
		List<String> keys = new ArrayList<String>();
		for (Setting s : c.getSettings()) {
			keys.add(s.key);
		}
		return keys;
	}

	private static final List<String> BYTE_232 = Arrays.asList("button_mode", "log_triggers", "ttl_input");

	/** Byte 232's settings the configuration offers: all three, but the log triggers held while the button mode is "As before" (settingGate). */
	private static List<String> offered232(Configuration c) {
		String why = c.settingGate("log_triggers");
		List<String> offered = new ArrayList<String>(BYTE_232);
		if (why != null && why.contains("As before")) {
			offered.remove("log_triggers");
		}
		return offered;
	}
	private static final List<String> BYTE_233 = Arrays.asList("audio_mode", "sound_level");

	@Test
	public void anOptInsResultAndItsRecordsAreReadByName() throws IOException {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			assertNull("not known before the device is asked", p.getEventChannel());
			List<Event> events = replay(p, "event_channel_records_while_idle");
			assertEquals(Boolean.TRUE, p.getEventChannel());

			EventStreamResult in = EventStreamResult.of(ofType(events, Event.Type.EVENT_STREAM_RESULT).get(0));
			assertTrue(in.complete);
			assertTrue(in.enabled);
			assertTrue(in.message, in.message.startsWith("event stream on: acknowledged"));

			List<Event> records = ofType(events, Event.Type.EVENT_RECORD);
			EventRecord first = EventRecord.of(records.get(0));
			assertEquals(EventRecord.INITIAL_STATE, first.kind);
			assertEquals(0, first.flags);
			assertEquals(0, first.seq);
			assertEquals(1000, first.ticks);
			assertEquals(EventRecord.CHANNEL_NONE, first.channel);
			assertEquals(0, first.state);
			assertEquals(0, first.dropped);
			assertEquals("Initial state", first.message);
			assertEquals("Initial state", records.get(0).message);

			EventRecord pressed = EventRecord.of(records.get(1));
			assertEquals(EventRecord.EDGE, pressed.kind);
			assertEquals(1, pressed.seq);
			assertEquals(5000, pressed.ticks);
			assertEquals(EventRecord.CHANNEL_BUTTON, pressed.channel);
			assertEquals(EventRecord.INPUT_BUTTON, pressed.state);
			assertEquals("Button pressed", pressed.message);
			EventRecord released = EventRecord.of(records.get(2));
			assertEquals(2, released.seq);
			assertEquals(6000, released.ticks);
			assertEquals(0, released.state);
			assertEquals("Button released", released.message);
			assertArrayEquals(records.get(2).values, released.values(), 0);
		}
	}

	@Test
	public void anOptOutAndALinkLostFirstAreReadByName() throws IOException {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			List<Event> results = ofType(replay(p, "event_channel_opted_in_and_out"), Event.Type.EVENT_STREAM_RESULT);
			EventStreamResult out = EventStreamResult.of(results.get(results.size() - 1));
			assertTrue(out.complete);
			assertFalse(out.enabled);
			assertEquals("event stream off: acknowledged; the firmware has the event channel", out.message);
		}
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			List<Event> events = replay(p, "event_channel_link_lost");
			EventStreamResult lost = EventStreamResult.of(ofType(events, Event.Type.EVENT_STREAM_RESULT).get(0));
			assertFalse(lost.complete);
			assertTrue(lost.enabled);
			assertEquals("event stream on: not finished; the link was lost", lost.message);
			assertArrayEquals(new double[] { 0, 1 }, lost.values(), 0);
		}
	}

	@Test
	public void theEventChannelsStatusIsReadByName() throws IOException {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			List<Event> events = replay(p, "event_channel_status_read");
			// Asked for before the probe, it is not sent.
			List<Event> discarded = ofType(events, Event.Type.DISCARDED);
			assertEquals("read_event_channel_status() not sent; the device has not said whether it has the event channel"
					+ " (probe_event_channel)", discarded.get(discarded.size() - 1).message);

			Event event = ofType(events, Event.Type.EVENT_CHANNEL_STATUS).get(0);
			EventChannelStatus s = EventChannelStatus.of(event);
			assertEquals(EventRecord.INPUT_BUTTON | EventRecord.INPUT_TTL, s.inputsEnabled);
			assertTrue(s.streaming);
			assertFalse(s.fileOpen);
			assertFalse(s.fileError);
			assertTrue(s.ttlArmed);
			assertFalse(s.ttlThrottled);
			assertEquals(EventRecord.INPUT_BUTTON, s.state);
			assertEquals(4, s.nextSeq);
			assertEquals(0, s.sessionDropped);
			assertEquals(2, s.linkLost);
			assertEquals("inputs 0x03, streaming, TTL armed, state 0x01, next seq 4, 0 dropped this session, 2 lost on the link",
					s.message);
			assertArrayEquals(event.values, s.values(), 0);
		}
	}

	@Test
	public void theAudioProbeAndTheRecordersStatusAreReadByName() throws IOException {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			assertNull("not known before the device is asked", p.getAudio());
			List<Event> events = replay(p, "audio_status_read");
			assertEquals(Boolean.TRUE, p.getAudio());
			Event support = ofType(events, Event.Type.AUDIO_SUPPORT).get(0);
			assertEquals(Boolean.TRUE, support.audioSupport);
			assertEquals("audio recording: answered GET_AUDIO_STATUS; the firmware records audio", support.message);

			Event event = ofType(events, Event.Type.AUDIO_STATUS).get(0);
			AudioStatus s = AudioStatus.of(event);
			assertEquals(1, s.version);
			assertEquals(AudioStatus.MODE_FINGERPRINT_RAW, s.mode);
			assertEquals(AudioStatus.STATE_RECORDING, s.state);
			assertEquals(AudioStatus.FAULT_OVERRUN, s.fault);
			assertEquals(240, s.seconds);
			assertEquals(65536, s.silenceSamples);
			assertEquals(140, s.escapeDrains);
			assertEquals(0, s.writeErrors);
			assertEquals(270, s.adfErrors);
			assertEquals(266, s.adfSaturation);
			assertEquals(59, s.fingerprintChunks);
			assertEquals(3, s.fingerprintChunksSkipped);
			assertTrue(s.message, s.message.startsWith("mode 2, Recording, fault: "));
			assertArrayEquals(event.values, s.values(), 0);
		}
		// Silence for a second says no, and the link stays READY.
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			List<Event> events = replay(p, "audio_probe_unanswered");
			assertEquals(Boolean.FALSE, ofType(events, Event.Type.AUDIO_SUPPORT).get(0).audioSupport);
			assertEquals(Boolean.FALSE, p.getAudio());
			assertEquals(State.READY, p.getState());
		}
		// The link lost first: the probe did not finish, and nothing is known.
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			List<Event> events = replay(p, "audio_probe_link_lost");
			Event support = ofType(events, Event.Type.AUDIO_SUPPORT).get(0);
			assertNull(support.audioSupport);
			assertArrayEquals(new double[] { -1 }, support.values, 0);
			assertNull(p.getAudio());
		}
	}

	@Test
	public void aStatusCarriesTheRecordersTwoFlags() throws IOException {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			List<Event> status = ofType(replay(p, "audio_status_pushed_with_its_bits"), Event.Type.STATUS);
			List<Event> last = status.subList(status.size() - 3, status.size());
			assertEquals(11, last.get(0).values.length);
			DeviceStatus recording = DeviceStatus.of(last.get(0));
			assertEquals(Boolean.TRUE, recording.audioRecording);
			assertEquals(Boolean.FALSE, recording.audioFault);
			assertEquals(Boolean.FALSE, recording.usbPluggedIn);
			assertTrue(recording.sdLogging);
			DeviceStatus fault = DeviceStatus.of(last.get(1));
			assertEquals(Boolean.FALSE, fault.audioRecording);
			assertEquals(Boolean.TRUE, fault.audioFault);
			assertEquals(Boolean.TRUE, fault.usbPluggedIn);
			DeviceStatus neither = DeviceStatus.of(last.get(2));
			assertEquals(Boolean.FALSE, neither.audioRecording);
			assertEquals(Boolean.FALSE, neither.audioFault);
		}
		// A Shimmer3 sends one status byte: the firmware does not say.
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			DeviceStatus s = DeviceStatus.of(ofType(replay(p, "status_read_shimmer3"), Event.Type.STATUS).get(0));
			assertTrue(s.docked);
			assertNull(s.usbPluggedIn);
			assertNull(s.audioRecording);
			assertNull(s.audioFault);
		}
	}

	/**
	 * A connected device's configuration has byte 232's settings where the device had said it has the
	 * event channel when it was taken, and byte 233's where it had said it records audio: taken again
	 * after the probe, it has them.
	 */
	@Test
	public void aConnectedDevicesConfigurationHasABytesSettingsOnceTheDeviceHasSaidSo() throws IOException {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			replay(p, "event_channel_probe_answered");
			assertEquals(Boolean.TRUE, p.getEventChannel());
			assertNull(p.getAudio());
			try (Configuration c = p.editConfiguration()) {
				assertTrue(keys(c).containsAll(offered232(c)));
				assertFalse(keys(c).contains("audio_mode"));
				assertFalse(keys(c).contains("sound_level"));
			}
		}
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			replay(p, "event_channel_probe_refused");
			assertEquals(Boolean.FALSE, p.getEventChannel());
			try (Configuration c = p.editConfiguration()) {
				assertFalse(keys(c).contains("button_mode"));
			}
		}
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			replay(p, "audio_probe_answered");
			assertNull(p.getEventChannel());
			assertEquals(Boolean.TRUE, p.getAudio());
			try (Configuration c = p.editConfiguration()) {
				assertTrue(keys(c).containsAll(BYTE_233));
				assertFalse(keys(c).contains("button_mode"));
			}
		}
	}

	/** Bytes read some other way have neither byte's settings until the host says so. */
	@Test
	public void bytesReadSomeOtherWayHaveABytesSettingsOnceTheHostSaysSo() throws IOException {
		byte[] held;
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			held = ConfigurationTest.handshake(p);
		}
		try (Configuration c = new Configuration(held, 10, 1, 1, 16, 48, 8, 1)) {
			List<String> plain = keys(c);
			assertFalse(plain.contains("button_mode"));
			assertFalse(plain.contains("audio_mode"));
			c.setEventChannel(true);
			// The handshake's button mode is "As before": the log triggers are held, not offered.
			assertEquals(Arrays.asList("button_mode", "ttl_input"), offered232(c));
			assertTrue(keys(c).containsAll(offered232(c)));
			assertFalse(keys(c).contains("log_triggers"));
			assertFalse(keys(c).contains("audio_mode"));
			c.setAudio(true);
			List<String> all = keys(c);
			assertTrue(all.containsAll(offered232(c)));
			assertTrue(all.containsAll(BYTE_233));
			assertEquals("and nothing else changed", plain.size() + 4, all.size());
			c.setEventChannel(false);
			c.setAudio(false);
			assertEquals(plain, keys(c));
		}
		// A Shimmer3 has no microphone: saying it records audio brings nothing in.
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			replay(p, "status_read_shimmer3");
			try (Configuration c = p.editConfiguration()) {
				List<String> before = keys(c);
				c.setAudio(true);
				assertEquals(before, keys(c));
			}
		}
	}

	/**
	 * The firmware's checks, made for the connected device: its own configuration needs no correcting
	 * twice, and a press that cannot start logging has Start Logging On Button Press held off.
	 */
	@Test
	public void theFirmwaresChecksAreMadeOnAConfiguration() throws IOException {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			replay(p, "event_channel_probe_answered");
			byte[] bytes;
			try (Configuration c = p.editConfiguration()) {
				c.applyFirmwareRules(p);
				assertEquals(0, c.applyFirmwareRules(p));
				// Every press recorded and an undock start: a press cannot start logging.
				c.set("button_mode", 5);
				c.set("log_triggers", 1);
				c.set("button_start", 1);
				assertEquals(1, c.applyFirmwareRules(p));
				assertEquals(0, c.get("button_start"));
				assertEquals(5, c.get("button_mode"));
				assertEquals(0, c.applyFirmwareRules(p));
				bytes = c.getBytes();
			}
			// A protocol that has read no device: only the TCXO rule, whatever the bytes hold.
			bytes[218] |= 0x10;
			bytes[232] = (byte) 0xFF;
			bytes[233] = (byte) 0xFF;
			try (Configuration other = new Configuration(bytes, 10, 1, 1, 25, 48, 8, 1);
					LogAndStreamProtocol fresh = new LogAndStreamProtocol()) {
				assertEquals(1, other.applyFirmwareRules(fresh));
				byte[] after = other.getBytes();
				assertEquals(0, after[218] & 0x10);
				assertEquals((byte) 0xFF, after[232]);
				assertEquals((byte) 0xFF, after[233]);
				fresh.close();
				try {
					other.applyFirmwareRules(fresh);
					fail("a closed protocol was used");
				} catch (IllegalStateException expected) {
					assertTrue(expected.getMessage().contains("closed"));
				}
			}
		}
	}

	/**
	 * C ABI 45, after the event_channel_probe_answered trace: the board's inputs, on this device's board
	 * and on a Shimmer3R's SR48-6-0; byte 232's behaviour as the firmware reads it, with Start Logging
	 * On Button Press; the sound level read back; the default names a host shows as placeholders; and
	 * blank bytes.
	 */
	@Test
	public void aHostAsksWhatAConfigurationsDeviceDoesWithBytes232And233() throws IOException {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			replay(p, "event_channel_probe_answered");
			try (Configuration c = p.editConfiguration()) {
				assertEquals(new Configuration.BoardSupport(true, true), c.boardSupport());
				try (Configuration sr48 = new Configuration(c.getBytes(), 10, 1, 1, 25, 48, 6, 0)) {
					assertEquals(new Configuration.BoardSupport(false, false), sr48.boardSupport());
				}

				// Byte 232, Start Logging On Button Press, and the flags the firmware's reading gives.
				int[][] cases = {
						{ 0x00, 0, 8 }, // legacy: byte 217 decides
						{ 0x00, 1, 1 },
						{ 0x01, 0, 32 },
						{ 0x02, 0, 1 },
						{ 0x0B, 0, 1 | 2 | 8 },
						{ 0x05, 0, 4 },
						{ 0x12, 0, 1 | 16 },
				};
				for (int[] k : cases) {
					byte[] bytes = c.getBytes();
					bytes[232] = (byte) k[0];
					bytes[217] = (byte) (k[1] == 1 ? bytes[217] | 0x20 : bytes[217] & ~0x20);
					try (Configuration e = new Configuration(bytes, 10, 1, 1, 25, 48, 8, 1)) {
						assertNull("without the event channel", e.buttonLogModeBehaviour());
						e.setEventChannel(true);
						assertEquals("0x" + Integer.toHexString(k[0]) + ", button start " + k[1],
								new Configuration.ButtonLogModeBehaviour(k[2]), e.buttonLogModeBehaviour());
					}
				}

				assertEquals(Boolean.TRUE, Configuration.soundLevelSupportedByReadback(0x11, 0x11));
				assertEquals(Boolean.FALSE, Configuration.soundLevelSupportedByReadback(0x11, 0x01));
				assertNull(Configuration.soundLevelSupportedByReadback(0x01, 0x11));
				try {
					Configuration.soundLevelSupportedByReadback(256, 0);
					fail("a value that is not a byte");
				} catch (IllegalArgumentException expected) {
					assertEquals("byte 233 is a byte, not 256", expected.getMessage());
				}

				byte[] bytes = c.getBytes();
				String deviceName = String.format("Shimmer_%02X%02X", bytes[228] & 0xFF, bytes[229] & 0xFF);
				assertEquals(deviceName, c.defaultText("device_name"));
				assertEquals("DefaultTrial", c.defaultText("trial_name"));
				try {
					c.defaultText("gsr_range");
					fail("a number setting has no default text");
				} catch (IllegalArgumentException expected) {
					assertEquals("no text setting gsr_range", expected.getMessage());
				}
				c.setText("device_name", "");
				assertEquals(deviceName, c.getText("device_name"));

				assertFalse(c.isBlank());
				Arrays.fill(bytes, 0, 6, (byte) 0xFF);
				try (Configuration blank = new Configuration(bytes, 10, 1, 1, 25, 48, 8, 1)) {
					assertTrue(blank.isBlank());
				}
			}
		}
	}

	/** Modes 2 and 3 keep raw audio, whatever else the byte holds; a value that is not a byte is refused. */
	@Test
	public void theModesThatRecordSpeechAreTold() {
		for (int value = 0; value <= 255; value++) {
			assertEquals("0x" + Integer.toHexString(value), (value & 3) >= 2, Configuration.audioModeRecordsSpeech(value));
		}
		assertTrue(Configuration.audioModeRecordsSpeech(AudioStatus.MODE_RAW));
		assertFalse(Configuration.audioModeRecordsSpeech(AudioStatus.MODE_FINGERPRINT));
		for (int value : new int[] { 256, -1 }) {
			try {
				Configuration.audioModeRecordsSpeech(value);
				fail("a mode that is not a byte: " + value);
			} catch (IllegalArgumentException expected) {
				assertEquals("an audio mode is a byte, not " + value, expected.getMessage());
			}
		}
	}
}
