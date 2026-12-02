package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;

import org.junit.After;
import org.junit.Before;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import com.shimmerresearch.hostcore.ReconnectAction;
import com.shimmerresearch.hostcore.ReconnectPolicy;
import com.shimmerresearch.hostcore.RecordedDevice;

/**
 * Reconnecting automatically (bindings/CAPTURE.md, "Reconnecting automatically") on the app's device,
 * against the recorded sensor: the test drops its link, as a device going out of range would, has
 * the next tries refused, and the stream and the recording come back.
 */
public class DeviceReconnectTest {

	/** The library's policy with no waits, so that the test need not sit through them. */
	private static final ReconnectPolicy AT_ONCE = new ReconnectPolicy(0, 0, 1, 0, 30_000, 5000, null, null);

	@Rule
	public TemporaryFolder folder = new TemporaryFolder();

	private final List<String> log = Collections.synchronizedList(new ArrayList<String>());
	private final List<Device> devices = Collections.synchronizedList(new ArrayList<Device>());
	private final AtomicReference<AutoReconnect.Before> before = new AtomicReference<AutoReconnect.Before>();
	private final AtomicReference<String> reason = new AtomicReference<String>();
	private final AtomicInteger drops = new AtomicInteger();
	/** How many of the next opens are refused. */
	private final AtomicInteger refusals = new AtomicInteger();
	private RecordedDevice recorded;

	@Before
	public void theRecordedSensor() throws Exception {
		recorded = RecordedSensor.device(RecordingTest.TRACES, false);
	}

	@After
	public void close() {
		for (Device d : new ArrayList<Device>(devices)) {
			d.disconnect();
		}
		recorded.close();
	}

	/** A connection to the one recorded sensor, as the app makes one at each connect; its open refused while told so. */
	private Device device() {
		final RecordedSensor sensor = new RecordedSensor(recorded, "Recorded");
		Link link = new Link() {
			@Override
			public String description() {
				return sensor.description();
			}

			@Override
			public void open(Receiver receiver) throws IOException {
				if (refusals.getAndUpdate(n -> Math.max(0, n - 1)) > 0) {
					throw new IOException("the test refused it");
				}
				sensor.open(receiver);
			}

			@Override
			public void write(byte[] bytes) throws IOException {
				sensor.write(bytes);
			}

			@Override
			public void close() {
				sensor.close();
			}
		};
		Device d = new Device(RecordedSensor.NAME, link, false, log::add);
		d.onDropped((why, was) -> {
			reason.set(why);
			before.set(was);
			drops.incrementAndGet();
		});
		devices.add(d);
		return d;
	}

	/** One reconnect, as the window runs it: each try a new device's connect; the device that came back, or null. */
	private Device reconnect(ReconnectPolicy policy, List<String> banners, AtomicReference<AutoReconnect.Result> result) {
		final AtomicReference<Device> back = new AtomicReference<Device>();
		AutoReconnect.start(policy, AutoReconnect.SYSTEM_CLOCK, task -> new Thread(task).start(), "Recorded", new AutoReconnect.Host() {
			@Override
			public void connect(int attempt) throws Exception {
				Device next = device();
				if (!next.connect()) {
					throw new Exception(next.figures().endReason);
				}
				back.set(next);
			}

			@Override
			public void release(int attempt, boolean late) {
			}

			@Override
			public void banner(String text) {
				banners.add(text);
			}

			@Override
			public void log(String line) {
				log.add(line);
			}

			@Override
			public void finished(AutoReconnect.Result r) {
				result.set(r);
			}
		});
		assertTrue("the reconnect ended: " + log, Device.await(() -> result.get() != null, 20_000));
		return back.get();
	}

	@Test
	public void aDroppedLinkSaysWhatWasRunningAndTheStreamAndTheRecordingComeBack() throws Exception {
		Device first = device();
		assertTrue("connected: " + log, first.connect());
		assertTrue(first.start());
		File recording = first.startRecording(folder.getRoot());
		assertTrue(Device.await(() -> first.figures().samples > 5, 5000));

		assertTrue(recorded.drop("the sensor went out of range"));
		assertTrue("the drop was heard: " + log, Device.await(() -> drops.get() == 1, 5000));
		assertTrue(reason.get(), reason.get().contains("the sensor went out of range"));
		assertTrue(before.get().streaming);
		assertTrue(before.get().recording);
		assertFalse(before.get().sdLogging);
		// The recording was saved when the link dropped, whole: its two header rows and its samples.
		assertFalse(first.figures().recordingNow);
		List<String> rows = Files.readAllLines(recording.toPath(), StandardCharsets.UTF_8);
		assertTrue("rows: " + rows.size(), rows.size() > 2);
		assertEquals(rows.get(0).split(",").length, rows.get(rows.size() - 1).split(",").length);

		// The next two tries are refused; the third connects.
		refusals.set(2);
		List<String> banners = Collections.synchronizedList(new ArrayList<String>());
		AtomicReference<AutoReconnect.Result> result = new AtomicReference<AutoReconnect.Result>();
		Device second = reconnect(AT_ONCE, banners, result);
		assertEquals(log.toString(), ReconnectAction.Outcome.CONNECTED, result.get().outcome);
		assertEquals(3, result.get().attempts);
		assertTrue(result.get().lastError, result.get().lastError.contains("the test refused it"));
		assertNotNull(second);
		assertEquals("The link dropped. Reconnecting over Recorded\u2026", banners.get(0));
		assertTrue(banners.toString(), banners.contains("The link dropped. Reconnecting over Recorded (try 3)\u2026"));
		assertTrue(banners.toString(), banners.contains("The link dropped. Try 2 failed; trying again in 0 s\u2026"));
		assertTrue(second.figures().ready());

		// What was running is put back: the stream, and the recording in a new file.
		assertEquals("Reconnected and streaming again", second.resume(before.get(), folder.getRoot()));
		Figures f = second.figures();
		assertTrue(f.streaming());
		assertTrue(f.recordingNow);
		assertNotEquals(recording, f.recording);
		assertTrue(log.toString(), log.contains("restarting the stream"));
		assertTrue(Device.await(() -> second.figures().samples > 5, 5000));
		assertTrue(second.stop());
		// A failed try is not a drop, and nor is this stop: one drop was heard.
		assertEquals(1, drops.get());
	}

	@Test
	public void aDropWithNothingRunningPutsNothingBack() throws Exception {
		Device first = device();
		assertTrue(first.connect());
		assertTrue(recorded.drop());
		assertTrue(Device.await(() -> drops.get() == 1, 5000));
		assertFalse(before.get().streaming);
		assertFalse(before.get().recording);
		AtomicReference<AutoReconnect.Result> result = new AtomicReference<AutoReconnect.Result>();
		Device second = reconnect(AT_ONCE, new ArrayList<String>(), result);
		assertEquals(1, result.get().attempts);
		int writes = recorded.writes().size();
		assertEquals("Reconnected to the sensor", second.resume(before.get(), folder.getRoot()));
		assertTrue(second.figures().ready());
		// The status was read, and nothing was started.
		assertEquals(1, recorded.writes().size() - writes);
	}

	@Test
	public void aStreamThatWasLoggingToTheSdCardIsStartedWithItsLogWhenTheStatusSaysTheLogEnded() throws Exception {
		Device first = device();
		assertTrue(first.connect());
		// The recorded sensor's status says it is not logging: a log that ran before the drop ended with the link.
		int writes = recorded.writes().size();
		first.resume(new AutoReconnect.Before(true, true, false), folder.getRoot());
		assertTrue(log.toString(), log.contains("restarting the stream and the SD log, which ended with the link"));
		List<byte[]> sent = recorded.writes().subList(writes, recorded.writes().size());
		// The status read (0x72), then the start of both by its own command (0x70), not a plain start (0x07).
		assertEquals("72", RecordedSensor.hex(sent.get(0)));
		assertEquals("70", RecordedSensor.hex(sent.get(1)));
	}

	@Test
	public void disconnectIsNotADropAndNorIsAConnectThatNeverFinished() throws Exception {
		Device first = device();
		assertTrue(first.connect());
		first.disconnect();
		refusals.set(1);
		Device never = device();
		assertFalse(never.connect());
		Thread.sleep(300);
		assertEquals(0, drops.get());
		assertNull(before.get());
	}

	@Test
	public void theReconnectGivesUpWhenItsLimitRunsOutAndNoDeviceComesBack() throws Exception {
		Device first = device();
		assertTrue(first.connect());
		assertTrue(recorded.drop());
		assertTrue(Device.await(() -> drops.get() == 1, 5000));
		refusals.set(5);
		AtomicReference<AutoReconnect.Result> result = new AtomicReference<AutoReconnect.Result>();
		Device second = reconnect(AT_ONCE.withMaxAttempts(2), new ArrayList<String>(), result);
		assertNull(second);
		assertEquals(ReconnectAction.Outcome.GAVE_UP, result.get().outcome);
		assertEquals(2, result.get().attempts);
		assertTrue(log.toString(), log.get(log.size() - 1).startsWith("ERROR automatic reconnect gave up: "));
	}
}
