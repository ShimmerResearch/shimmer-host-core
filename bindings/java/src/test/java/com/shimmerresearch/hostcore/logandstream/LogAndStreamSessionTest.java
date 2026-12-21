package com.shimmerresearch.hostcore.logandstream;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashSet;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.function.BooleanSupplier;

import org.junit.After;
import org.junit.Test;

import com.shimmerresearch.hostcore.Channel;
import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.Setting;
import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.TraceReplayTest;

/**
 * {@link LogAndStreamSession} with real threads and clocks, over a transport that answers from the recorded
 * Shimmer3R session (its conformance trace): what a new radio gets for free.
 */
public class LogAndStreamSessionTest {

	private static final long WAIT_MS = 10000;
	private static final File TRACE = new File(System.getProperty("shimmer.traces", "../../conformance/traces"),
			"logandstream/shimmer3r_session.trace");

	/** The trace's writes (TX) and the bytes the device sent (RX), in order. */
	private static final class Entry {
		final boolean tx;
		final byte[] bytes;

		Entry(boolean tx, byte[] bytes) {
			this.tx = tx;
			this.bytes = bytes;
		}
	}

	/** Answers each write with the RX entries recorded after the same write, on a radio thread. */
	private static final class RecordedDevice implements LogAndStreamSession.Transport {
		final List<Entry> entries = new ArrayList<Entry>();
		final List<String> writeThreads = Collections.synchronizedList(new ArrayList<String>());
		final List<String> unanswered = Collections.synchronizedList(new ArrayList<String>());
		final ExecutorService radio = Executors.newSingleThreadExecutor();
		volatile LogAndStreamSession host;
		int cursor = 0;

		RecordedDevice(List<String> trace) {
			for (String line : trace) {
				String[] f = line.split("\t", -1);
				if (f[0].equals("write")) {
					entries.add(new Entry(true, TraceReplayTest.unhex(f[1])));
				} else if (f[0].equals("call") && f[1].equals("receive")) {
					entries.add(new Entry(false, TraceReplayTest.unhex(f[4])));
				}
			}
		}

		/** The clock in SET_RWC always differs, so it matches on its command byte. */
		static boolean same(byte[] recorded, byte[] written) {
			return recorded[0] == written[0] && (written[0] == (byte) 0x8F || Arrays.equals(recorded, written));
		}

		@Override
		public synchronized void write(byte[] bytes) {
			writeThreads.add(Thread.currentThread().getName());
			int at = -1;
			for (int i = cursor; i < entries.size(); i++) {
				if (entries.get(i).tx) {
					at = same(entries.get(i).bytes, bytes) ? i : -1;
					break;
				}
			}
			if (at < 0) {
				unanswered.add(TraceReplayTest.hex(bytes));
				return;
			}
			int i = at + 1;
			for (; i < entries.size() && !entries.get(i).tx; i++) {
				final byte[] rx = entries.get(i).bytes;
				radio.execute(() -> host.onBytes(rx));
			}
			cursor = i;
		}
	}

	/**
	 * The recorded device, which also runs the data-rate test: it answers the start with its ACK and
	 * 200 test packets, and the stop with its ACK (the session has one checksum byte, so 0xFF 0xF4).
	 */
	private static final class RateTestDevice implements LogAndStreamSession.Transport {
		final RecordedDevice recorded;

		RateTestDevice(RecordedDevice recorded) {
			this.recorded = recorded;
		}

		@Override
		public void write(byte[] bytes) {
			if (bytes[0] != (byte) 0xA4) {
				recorded.write(bytes);
				return;
			}
			byte[] reply = new byte[bytes[1] == 1 ? 2 + 5 * 200 : 2];
			reply[0] = (byte) 0xFF;
			reply[1] = (byte) 0xF4;
			for (int i = 0; 2 + 5 * i < reply.length; i++) {
				reply[2 + 5 * i] = (byte) 0xA5;
				reply[3 + 5 * i] = (byte) i; // counters 0 to 199: only the low byte is not 0
			}
			recorded.radio.execute(() -> recorded.host.onBytes(reply));
		}
	}

	/**
	 * The recorded device, which also logs to its SD card: it acknowledges SET_RWC and the logging
	 * commands (0xFF 0xF4, with the session's checksum byte).
	 */
	private static final class LoggingDevice implements LogAndStreamSession.Transport {
		final RecordedDevice recorded;

		LoggingDevice(RecordedDevice recorded) {
			this.recorded = recorded;
		}

		@Override
		public void write(byte[] bytes) {
			if (bytes[0] != (byte) 0x8F && bytes[0] != (byte) 0x92 && bytes[0] != (byte) 0x93) {
				recorded.write(bytes);
				return;
			}
			recorded.radio.execute(() -> recorded.host.onBytes(new byte[] { (byte) 0xFF, (byte) 0xF4 }));
		}
	}

	/**
	 * The recorded device, which also runs its factory test: the status read before it answered idle
	 * (the session's checksum byte last), SET_FACTORY_TEST acknowledged (0xFF 0xF4, with the session's
	 * checksum byte), then its report as plain text, two writes, then a status it pushed.
	 */
	private static final class FactoryTestDevice implements LogAndStreamSession.Transport {
		static final String REPORT = "//**************************** TEST START ************************************//\r\n"
				+ "Firmware version: v1.01.016\r\n" + "\r\nOverall Result = PASS\r\n"
				+ "//***************************** TEST END *************************************//\r\n";
		final RecordedDevice recorded;
		/** The host has asked for the test, so a status read is the one before it. */
		volatile boolean testing;

		FactoryTestDevice(RecordedDevice recorded) {
			this.recorded = recorded;
		}

		@Override
		public void write(byte[] bytes) {
			if (bytes[0] == (byte) 0x72 && testing) {
				byte[] idle = { (byte) 0xFF, (byte) 0x8A, 0x71, 0x24, 0x00, (byte) 0xBC };
				recorded.radio.execute(() -> recorded.host.onBytes(idle));
				return;
			}
			if (bytes[0] != (byte) 0xA8) {
				recorded.write(bytes);
				return;
			}
			byte[] text = REPORT.getBytes(StandardCharsets.US_ASCII);
			byte[] first = new byte[2 + 40];
			first[0] = (byte) 0xFF;
			first[1] = (byte) 0xF4;
			System.arraycopy(text, 0, first, 2, 40);
			byte[] rest = Arrays.copyOfRange(text, 40, text.length);
			recorded.radio.execute(() -> recorded.host.onBytes(first));
			recorded.radio.execute(() -> recorded.host.onBytes(rest));
		}
	}

	private static final class Recorder implements LogAndStreamSession.Listener {
		final List<Event> events = Collections.synchronizedList(new ArrayList<Event>());
		final List<String> threads = Collections.synchronizedList(new ArrayList<String>());

		@Override
		public void onEvent(Event event) {
			threads.add(Thread.currentThread().getName());
			events.add(event);
		}

		List<Event> ofType(Event.Type type) {
			List<Event> found = new ArrayList<Event>();
			synchronized (events) {
				for (Event e : events) {
					if (e.type == type) {
						found.add(e);
					}
				}
			}
			return found;
		}
	}

	private RecordedDevice mDevice;
	private LogAndStreamSession mHost;

	private LogAndStreamSession start(LogAndStreamSession.Listener listener) throws IOException {
		mDevice = new RecordedDevice(Files.readAllLines(TRACE.toPath(), StandardCharsets.UTF_8));
		mHost = new LogAndStreamSession(mDevice, listener);
		mDevice.host = mHost;
		mHost.connect();
		return mHost;
	}

	@After
	public void stop() {
		if (mHost != null) {
			mHost.close();
		}
		if (mDevice != null) {
			mDevice.radio.shutdownNow();
		}
	}

	@Test
	public void theHostStreamsTheSameSamplesAsTheTrace() throws Exception {
		List<String> trace = Files.readAllLines(TRACE.toPath(), StandardCharsets.UTF_8);
		List<String[]> expected = new ArrayList<String[]>(); // {packet, values}
		for (String line : trace) {
			if (line.startsWith("event\tsample\t")) {
				String[] f = line.split("\t");
				expected.add(new String[] { f[2], f[3] });
			}
		}
		Recorder recorder = new Recorder();
		LogAndStreamSession host = start(recorder);

		waitUntil(() -> !recorder.ofType(Event.Type.INITIALISED).isEmpty());
		assertEquals(State.READY, host.getState());
		assertEquals(51.2, host.getSamplingRate(), 1e-9);
		host.startStreaming();
		waitUntil(() -> recorder.ofType(Event.Type.SAMPLE).size() >= expected.size());

		assertEquals(Collections.emptyList(), recorder.ofType(Event.Type.ERROR));
		assertEquals(State.STREAMING, host.getState());
		assertEquals(Collections.emptyList(), mDevice.unanswered);
		List<Event> samples = recorder.ofType(Event.Type.SAMPLE);
		assertEquals(expected.size(), samples.size());
		List<Channel> channels = host.getChannels();
		for (int i = 0; i < expected.size(); i++) {
			Event sample = samples.get(i);
			assertEquals("sample " + i + " packet", expected.get(i)[0], TraceReplayTest.hex(sample.packet));
			String[] bits = expected.get(i)[1].split(" ");
			for (int c = 0; c < channels.size(); c++) {
				// The PC-clock channels come from this run's clock, not the trace's.
				if (!channels.get(c).name.startsWith("System_Timestamp")) {
					assertEquals("sample " + i + ", " + channels.get(c), bits[c],
							String.format("%016x", Double.doubleToRawLongBits(sample.values[c])));
				}
			}
		}
		// One thread talks to the device and another delivers events.
		assertEquals(Collections.singleton("LogAndStreamSession-protocol"), new HashSet<String>(mDevice.writeThreads));
		assertEquals(Collections.singleton("LogAndStreamSession-events"), new HashSet<String>(recorder.threads));
	}

	@Test
	public void theHostRunsADataRateTestOnItsOwnClockAndHandsTheLinkBack() throws Exception {
		mDevice = new RecordedDevice(Files.readAllLines(TRACE.toPath(), StandardCharsets.UTF_8));
		Recorder recorder = new Recorder();
		mHost = new LogAndStreamSession(new RateTestDevice(mDevice), recorder);
		mDevice.host = mHost;
		mHost.connect();
		waitUntil(() -> !recorder.ofType(Event.Type.INITIALISED).isEmpty());

		mHost.startDataRateTest(300);
		waitUntil(() -> !recorder.ofType(Event.Type.DATA_RATE_RESULT).isEmpty());

		Event result = recorder.ofType(Event.Type.DATA_RATE_RESULT).get(0);
		assertTrue(result.message, DataRate.of(result).complete);
		assertEquals(1000, DataRate.of(result).bytes);
		assertEquals(200, DataRate.of(result).packets);
		assertEquals(0, DataRate.of(result).missingPackets);
		assertTrue("measured for the test's duration", DataRate.of(result).elapsedMs >= 300);
		waitUntil(() -> mHost.getState() == State.READY);
		assertEquals(Collections.emptyList(), mDevice.unanswered);
	}

	@Test
	public void theHostStartsAndStopsLoggingAndTheLinkStaysReady() throws Exception {
		mDevice = new RecordedDevice(Files.readAllLines(TRACE.toPath(), StandardCharsets.UTF_8));
		Recorder recorder = new Recorder();
		mHost = new LogAndStreamSession(new LoggingDevice(mDevice), recorder);
		mDevice.host = mHost;
		mHost.connect();
		waitUntil(() -> !recorder.ofType(Event.Type.INITIALISED).isEmpty());

		mHost.startLogging();
		waitUntil(() -> recorder.ofType(Event.Type.LOGGING_RESULT).size() == 1);
		mHost.stopLogging();
		waitUntil(() -> recorder.ofType(Event.Type.LOGGING_RESULT).size() == 2);

		List<Event> results = recorder.ofType(Event.Type.LOGGING_RESULT);
		assertArrayEquals(new double[] { 1, 1 }, results.get(0).values, 0);
		assertTrue(results.get(0).message, results.get(0).message.startsWith("SD logging start: acknowledged"));
		assertArrayEquals(new double[] { 1, 0 }, results.get(1).values, 0);
		assertEquals("SD logging stop: acknowledged", results.get(1).message);
		assertEquals(State.READY, mHost.getState());
		assertEquals(Collections.emptyList(), recorder.ofType(Event.Type.ERROR));
		assertEquals(Collections.emptyList(), mDevice.unanswered);
	}

	/**
	 * The recorded Shimmer3R answering GET_BT_VERSION_STR as it did (its conformance trace
	 * bt_version_read): the module's text in a COMMAND_RESULT, and the MAC from its configuration.
	 */
	@Test
	public void theHostReadsTheBluetoothModuleVersionAndTheMacAddress() throws Exception {
		File trace = new File(TRACE.getParentFile(), "bt_version_read.trace");
		mDevice = new RecordedDevice(Files.readAllLines(trace.toPath(), StandardCharsets.UTF_8));
		Recorder recorder = new Recorder();
		mHost = new LogAndStreamSession(mDevice, recorder);
		mDevice.host = mHost;
		mHost.connect();
		waitUntil(() -> !recorder.ofType(Event.Type.INITIALISED).isEmpty());
		assertEquals("E747AA7D2F31", mHost.getMacAddress());

		// The handshake has a COMMAND_RESULT of its own (the log-start NACK opt-in): count from it.
		final int before = recorder.ofType(Event.Type.COMMAND_RESULT).size();
		mHost.readBluetoothModuleVersion();
		waitUntil(() -> recorder.ofType(Event.Type.COMMAND_RESULT).size() == before + 1);

		Event result = recorder.ofType(Event.Type.COMMAND_RESULT).get(before);
		assertArrayEquals(new double[] { 1, 0xA1 }, result.values, 0);
		assertEquals("CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1", result.message);
		assertEquals(State.READY, mHost.getState());
		assertEquals(Collections.emptyList(), mDevice.unanswered);
	}

	/** A session over the recorded device of another conformance trace, connected and READY. */
	private Recorder startOn(String trace) throws Exception {
		File file = TraceReplayTest.trace(trace);
		mDevice = new RecordedDevice(Files.readAllLines(file.toPath(), StandardCharsets.UTF_8));
		Recorder recorder = new Recorder();
		mHost = new LogAndStreamSession(mDevice, recorder);
		mDevice.host = mHost;
		mHost.connect();
		waitUntil(() -> !recorder.ofType(Event.Type.INITIALISED).isEmpty());
		return recorder;
	}

	/**
	 * The recorded Shimmer3R of the conformance trace timeline_shimmer3r_exact, with the RealTime
	 * channel turned on before connect (C ABI 32): the channel comes last, nothing is placed before the
	 * stream, and after a clock read the stream is placed exactly, kept for any thread.
	 */
	@Test
	public void theHostPlacesAStreamOnTheDevicesClock() throws Exception {
		File file = new File(TRACE.getParentFile(), "timeline_shimmer3r_exact.trace");
		mDevice = new RecordedDevice(Files.readAllLines(file.toPath(), StandardCharsets.UTF_8));
		Recorder recorder = new Recorder();
		mHost = new LogAndStreamSession(mDevice, recorder);
		mDevice.host = mHost;
		mHost.setSensorClockTime(true);
		mHost.connect();
		waitUntil(() -> !recorder.ofType(Event.Type.INITIALISED).isEmpty());
		List<Channel> channels = mHost.getChannels();
		assertEquals("RealTime", channels.get(channels.size() - 1).name);
		assertTrue(mHost.query(LogAndStreamProtocol::isSensorClockTime));
		assertNull(mHost.getTimeline());

		mHost.readRealTimeClock();
		waitUntil(() -> !recorder.ofType(Event.Type.REAL_TIME_CLOCK).isEmpty());
		mHost.startStreaming();
		waitUntil(() -> mHost.getTimeline() != null);

		Timeline t = mHost.getTimeline();
		assertEquals(TimelineSource.EXACT, t.source);
		assertEquals(0, t.uncertaintyMs, 0);
		assertEquals(0, t.recoveredWraps);
		assertEquals(Collections.emptyList(), recorder.ofType(Event.Type.ERROR));
		assertEquals(Collections.emptyList(), mDevice.unanswered);
	}

	/**
	 * The recorded Shimmer3 whose low-noise accel calibration is the pre-2025 default (its conformance
	 * trace calibration_warning_stale_ln_accel_default): the session keeps the warning (C ABI 30) from
	 * the handshake on, for any thread; and a unit with its own calibration (calibration_warning_none)
	 * has none.
	 */
	@Test
	public void theHostKeepsTheCalibrationWarningsFromTheHandshake() throws Exception {
		startOn("calibration_warning_stale_ln_accel_default");
		List<CalibrationWarning> warnings = mHost.getCalibrationWarnings();
		assertEquals(1, warnings.size());
		assertEquals(CalibrationWarning.STALE_LN_ACCEL_DEFAULT, warnings.get(0).key);
		assertTrue(warnings.get(0).message, warnings.get(0).message.contains("pre-2025 default calibration"));
		assertEquals(Collections.emptyList(), mDevice.unanswered);
		stop();

		startOn("calibration_warning_none");
		assertEquals(Collections.emptyList(), mHost.getCalibrationWarnings());
		assertEquals(Collections.emptyList(), mDevice.unanswered);
	}

	/**
	 * The recorded Shimmer3R answering the event channel's probe and status read as it did (its
	 * conformance trace event_channel_status_read): each as its event, the answer kept for any thread,
	 * and the configuration taken again after the probe with byte 232's settings.
	 */
	@Test
	public void theHostProbesTheEventChannelAndReadsItsStatus() throws Exception {
		Recorder recorder = startOn("event_channel_status_read");
		assertNull(mHost.getEventChannel());
		try (Configuration c = mHost.query(LogAndStreamProtocol::editConfiguration)) {
			assertTrue("not before the probe", !settingKeys(c).contains("button_mode"));
		}

		mHost.probeEventChannel();
		waitUntil(() -> recorder.ofType(Event.Type.EVENT_STREAM_RESULT).size() == 1);
		EventStreamResult probe = EventStreamResult.of(recorder.ofType(Event.Type.EVENT_STREAM_RESULT).get(0));
		assertTrue(probe.message, probe.complete);
		assertTrue(!probe.enabled);
		assertEquals(Boolean.TRUE, mHost.getEventChannel());
		try (Configuration c = mHost.query(LogAndStreamProtocol::editConfiguration)) {
			assertTrue(settingKeys(c).containsAll(Arrays.asList("button_mode", "ttl_input")));
			// Its button mode is "As before": the log triggers are held, not offered.
			assertTrue(c.settingGate("log_triggers").contains("As before"));
			assertFalse(settingKeys(c).contains("log_triggers"));
			// The firmware's checks, made on the protocol's thread: once made, nothing more to correct.
			mHost.query(p -> c.applyFirmwareRules(p));
			assertEquals(0, mHost.query(p -> c.applyFirmwareRules(p)).intValue());
		}

		mHost.readEventChannelStatus();
		waitUntil(() -> recorder.ofType(Event.Type.EVENT_CHANNEL_STATUS).size() == 1);
		EventChannelStatus status = EventChannelStatus.of(recorder.ofType(Event.Type.EVENT_CHANNEL_STATUS).get(0));
		assertEquals(4, status.nextSeq);
		assertEquals(2, status.linkLost);
		assertEquals(State.READY, mHost.getState());
		assertEquals(Collections.emptyList(), recorder.ofType(Event.Type.ERROR));
		assertEquals(Collections.emptyList(), mDevice.unanswered);
	}

	/**
	 * The recorded Shimmer3R taking the opt-in and the opt-out as it did (its conformance trace
	 * event_channel_opted_in_and_out): each result, and the inputs' state as the first record.
	 */
	@Test
	public void theHostOptsInToTheEventStreamAndGetsItsRecords() throws Exception {
		Recorder recorder = startOn("event_channel_opted_in_and_out");

		mHost.setEventStream(true);
		waitUntil(() -> recorder.ofType(Event.Type.EVENT_RECORD).size() == 1);
		EventStreamResult in = EventStreamResult.of(recorder.ofType(Event.Type.EVENT_STREAM_RESULT).get(0));
		assertTrue(in.message, in.complete && in.enabled);
		EventRecord first = EventRecord.of(recorder.ofType(Event.Type.EVENT_RECORD).get(0));
		assertEquals(EventRecord.INITIAL_STATE, first.kind);
		assertEquals("Initial state", first.message);
		assertEquals(Boolean.TRUE, mHost.getEventChannel());

		mHost.setEventStream(false);
		waitUntil(() -> recorder.ofType(Event.Type.EVENT_STREAM_RESULT).size() == 2);
		EventStreamResult out = EventStreamResult.of(recorder.ofType(Event.Type.EVENT_STREAM_RESULT).get(1));
		assertTrue(out.message, out.complete && !out.enabled);
		assertEquals(Collections.emptyList(), recorder.ofType(Event.Type.ERROR));
		assertEquals(Collections.emptyList(), mDevice.unanswered);
	}

	/**
	 * The recorded Shimmer3R answering the audio probe and the recorder's status read as it did (its
	 * conformance trace audio_status_read), and the configuration taken again after the probe with
	 * byte 233's settings.
	 */
	@Test
	public void theHostProbesAudioAndReadsTheRecordersStatus() throws Exception {
		Recorder recorder = startOn("audio_status_read");
		assertNull(mHost.getAudio());

		mHost.probeAudio();
		waitUntil(() -> recorder.ofType(Event.Type.AUDIO_SUPPORT).size() == 1);
		assertEquals(Boolean.TRUE, recorder.ofType(Event.Type.AUDIO_SUPPORT).get(0).audioSupport);
		assertEquals(Boolean.TRUE, mHost.getAudio());
		assertNull("the event channel was not asked about", mHost.getEventChannel());
		try (Configuration c = mHost.query(LogAndStreamProtocol::editConfiguration)) {
			assertTrue(settingKeys(c).containsAll(Arrays.asList("audio_mode", "sound_level")));
		}

		mHost.readAudioStatus();
		waitUntil(() -> recorder.ofType(Event.Type.AUDIO_STATUS).size() == 1);
		AudioStatus status = AudioStatus.of(recorder.ofType(Event.Type.AUDIO_STATUS).get(0));
		assertEquals(AudioStatus.MODE_FINGERPRINT_RAW, status.mode);
		assertEquals(AudioStatus.STATE_RECORDING, status.state);
		assertEquals(240, status.seconds);
		assertEquals(State.READY, mHost.getState());
		assertEquals(Collections.emptyList(), recorder.ofType(Event.Type.ERROR));
		assertEquals(Collections.emptyList(), mDevice.unanswered);
	}

	private static List<String> settingKeys(Configuration c) {
		List<String> keys = new ArrayList<String>();
		for (Setting s : c.getSettings()) {
			keys.add(s.key);
		}
		return keys;
	}

	@Test
	public void theHostRunsTheFactoryTestAndGetsItsReport() throws Exception {
		mDevice = new RecordedDevice(Files.readAllLines(TRACE.toPath(), StandardCharsets.UTF_8));
		Recorder recorder = new Recorder();
		FactoryTestDevice device = new FactoryTestDevice(mDevice);
		mHost = new LogAndStreamSession(device, recorder);
		mDevice.host = mHost;
		mHost.connect();
		waitUntil(() -> !recorder.ofType(Event.Type.INITIALISED).isEmpty());

		device.testing = true;
		mHost.startFactoryTest(2);
		waitUntil(() -> recorder.ofType(Event.Type.FACTORY_TEST_RESULT).size() == 1);
		waitUntil(() -> mHost.getState() == State.READY);

		Event result = recorder.ofType(Event.Type.FACTORY_TEST_RESULT).get(0);
		assertArrayEquals(new double[] { 1, Event.FACTORY_TEST_COMPLETE, 2, Event.FACTORY_TEST_VERDICT_PASS, 0 },
				result.values, 0);
		assertEquals(FactoryTestDevice.REPORT, result.message);
		List<State> states = new ArrayList<State>();
		for (Event e : recorder.ofType(Event.Type.STATE_CHANGED)) {
			states.add(e.state);
		}
		assertTrue(states.toString(), states.contains(State.FACTORY_TESTING));
		assertEquals(Collections.emptyList(), recorder.ofType(Event.Type.ERROR));
		assertEquals(Collections.emptyList(), mDevice.unanswered);
	}

	@Test
	public void theProtocolCanBeAskedWhatTheSessionKeepsNoCopyOf() throws Exception {
		Recorder recorder = new Recorder();
		LogAndStreamSession host = start(recorder);
		waitUntil(() -> !recorder.ofType(Event.Type.INITIALISED).isEmpty());

		assertEquals("Acme-2F31-BT", host.query(p -> p.namePreview(Names.BT_CLASSIC, "Acme")));
		assertEquals("stamp/e747aa7d2f31/data/a/000", host.query(p -> p.sdBackupPath("data/a/000", "stamp")));
		assertEquals("LogAndStreamSession-protocol", host.query(p -> Thread.currentThread().getName()));
		// Asked from the protocol thread itself, it answers at once rather than waiting on itself.
		assertEquals("Acme", host.query(p -> host.query(q -> "Acme")));
		try (Configuration c = host.query(LogAndStreamProtocol::editConfiguration)) {
			assertArrayEquals(host.getConfiguration(), c.getBytes());
		}
		host.close();
		try {
			host.query(LogAndStreamProtocol::getNames);
			org.junit.Assert.fail("a closed session answers nothing");
		} catch (IllegalStateException expected) {
			assertEquals("the session is closed", expected.getMessage());
		}
	}

	@Test
	public void theHostReadsConfigurationAgain() throws Exception {
		List<String> lines = Files.readAllLines(TRACE.toPath(), StandardCharsets.UTF_8);
		Recorder recorder = new Recorder();
		try (com.shimmerresearch.hostcore.RecordedDevice device = new com.shimmerresearch.hostcore.RecordedDevice(
				Collections.singletonList(String.join("\n", lines)))) {
			com.shimmerresearch.hostcore.RecordedDevice.Link link = device.link();
			LogAndStreamSession host = new LogAndStreamSession(bytes -> {
				try {
					link.write(bytes);
				} catch (IOException e) {
					throw new RuntimeException(e);
				}
			}, recorder);
			link.open(new com.shimmerresearch.hostcore.RecordedDevice.Receiver() {
				@Override
				public void onBytes(byte[] b) {
					host.onBytes(b);
				}

				@Override
				public void onLost(String reason) {
					host.onLinkLost(reason);
				}
			});
			try {
				host.connect();
				waitUntil(() -> !recorder.ofType(Event.Type.INITIALISED).isEmpty());
				byte[] held = host.getConfiguration();
				host.readConfiguration();
				waitUntil(() -> !recorder.ofType(Event.Type.COMMAND_RESULT).isEmpty());
				Event r = recorder.ofType(Event.Type.COMMAND_RESULT).get(0);
				assertEquals(1.0, r.values[0], 0);
				assertArrayEquals(held, host.getConfiguration());
			} finally {
				host.close();
				link.close();
			}
		}
	}

	@Test
	public void aLostLinkIsDeliveredAndEndsTheSession() throws Exception {
		Recorder recorder = new Recorder();
		LogAndStreamSession host = start(recorder);
		waitUntil(() -> !recorder.ofType(Event.Type.INITIALISED).isEmpty());
		int writesBefore = mDevice.writeThreads.size();

		host.onLinkLost("device switched off");
		waitUntil(() -> host.getState() == State.DISCONNECTED
				&& !recorder.ofType(Event.Type.LINK_LOST).isEmpty());
		host.startStreaming();
		Thread.sleep(200);

		assertEquals("device switched off", recorder.ofType(Event.Type.LINK_LOST).get(0).message);
		Event secondLast = recorder.events.get(recorder.events.size() - 2);
		Event last = recorder.events.get(recorder.events.size() - 1);
		assertEquals(Event.Type.LINK_LOST, secondLast.type);
		assertEquals(State.DISCONNECTED, last.state);
		assertEquals("nothing is written after the link is lost", writesBefore, mDevice.writeThreads.size());
	}

	@Test
	public void aListenerThatThrowsDoesNotStopLaterEvents() throws Exception {
		Recorder recorder = new Recorder();
		LogAndStreamSession host = start(event -> {
			recorder.onEvent(event);
			if (event.type == Event.Type.STATE_CHANGED) {
				throw new IllegalStateException("thrown on purpose by the test listener");
			}
		});

		waitUntil(() -> !recorder.ofType(Event.Type.INITIALISED).isEmpty());

		assertEquals(State.READY, host.getState());
	}

	@Test
	public void aClosedHostIgnoresLaterCalls() throws Exception {
		Recorder recorder = new Recorder();
		LogAndStreamSession host = start(recorder);
		waitUntil(() -> !recorder.ofType(Event.Type.INITIALISED).isEmpty());

		host.close();
		host.close(); // a second close does nothing
		host.onBytes(new byte[] { 0x00 });
		host.startStreaming();
		Thread.sleep(100);

		assertTrue(recorder.ofType(Event.Type.ERROR).isEmpty());
		assertArrayEquals(new Object[0], recorder.ofType(Event.Type.SAMPLE).toArray());
	}

	private static void waitUntil(BooleanSupplier condition) throws InterruptedException {
		long deadline = System.currentTimeMillis() + WAIT_MS;
		while (!condition.getAsBoolean()) {
			if (System.currentTimeMillis() > deadline) {
				throw new AssertionError("timed out after " + WAIT_MS + " ms");
			}
			Thread.sleep(10);
		}
	}
}
