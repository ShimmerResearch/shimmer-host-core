package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assume.assumeTrue;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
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
 * Reconnecting automatically (bindings/CAPTURE.md, "Reconnecting automatically") on the app's
 * {@link Device}, against the recorded sensor on the JVM: the test drops its link, as a device going
 * out of range would, has the next tries refused, and the stream and the recording come back. Runs
 * only when given a desktop build of the library ({@code -PnativeDir}).
 */
public class DeviceReconnectJvmTest {

	/** The library's policy with no waits, so that the test need not sit through them. */
	private static final ReconnectPolicy AT_ONCE = new ReconnectPolicy(0, 0, 1, 0, 30_000, 5000, null, null);

	@Rule
	public TemporaryFolder mFolder = new TemporaryFolder();

	private final List<String> mLog = Collections.synchronizedList(new ArrayList<String>());
	private final List<Device> mDevices = Collections.synchronizedList(new ArrayList<Device>());
	private final AtomicReference<AutoReconnect.Before> mBefore = new AtomicReference<AutoReconnect.Before>();
	private final AtomicReference<Boolean> mByUpdate = new AtomicReference<Boolean>();
	private final AtomicInteger mDrops = new AtomicInteger();
	/** How many of the next tries are refused before a link is made. */
	private final AtomicInteger mRefusals = new AtomicInteger();
	private RecordedDevice mRecorded;

	@Before
	public void theRecordedSensor() throws Exception {
		assumeTrue("needs -PnativeDir", System.getProperty("shimmer.nativeDir") != null);
		File traces = new File(System.getProperty("shimmer.traces"));
		List<String> texts = new ArrayList<String>();
		for (String name : RecordedSensor.CAPTURE_TRACES) {
			texts.add(new String(CsvFiles.readAll(new File(traces, name + ".trace")), StandardCharsets.UTF_8));
		}
		mRecorded = new RecordedDevice(texts);
	}

	@After
	public void close() {
		for (Device d : new ArrayList<Device>(mDevices)) {
			d.disconnect();
		}
		if (mRecorded != null) {
			mRecorded.close();
		}
	}

	/** A connection to the one recorded sensor, as the app makes one at each connect. */
	private Device device() {
		Device d = new Device(RecordedSensor.NAME, new RecordedSensor(mRecorded), new Device.Listener() {
			@Override
			public void onLog(LogEntry entry) {
				mLog.add(entry.line());
			}

			@Override
			public void onSample(double[] values) {
			}
		});
		d.onDropped((why, was, byUpdate) -> {
			mBefore.set(was);
			mByUpdate.set(byUpdate);
			mDrops.incrementAndGet();
		});
		mDevices.add(d);
		return d;
	}

	private boolean logged(String text) {
		synchronized (mLog) {
			for (String line : mLog) {
				if (line.contains(text)) {
					return true;
				}
			}
		}
		return false;
	}

	private static boolean soon(java.util.function.BooleanSupplier condition, long ms) throws InterruptedException {
		long until = System.nanoTime() + ms * 1_000_000;
		while (!condition.getAsBoolean()) {
			if (System.nanoTime() > until) {
				return false;
			}
			Thread.sleep(10);
		}
		return true;
	}

	/** One reconnect, as the app runs it: each try a new link and a new device's connect; the device that came back, or null. */
	private Device reconnect(ReconnectPolicy policy, List<String> banners, AtomicReference<AutoReconnect.Result> result)
			throws InterruptedException {
		final AtomicReference<Device> back = new AtomicReference<Device>();
		AutoReconnect.start(policy, AutoReconnect.SYSTEM_CLOCK, task -> new Thread(task).start(), "Recorded", new AutoReconnect.Host() {
			@Override
			public void connect(int attempt) throws Exception {
				if (mRefusals.getAndUpdate(n -> Math.max(0, n - 1)) > 0) {
					throw new IOException("the test refused it");
				}
				Device next = device();
				if (!next.connect()) {
					throw new Exception(next.figures().lastError);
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
				mLog.add(line);
			}

			@Override
			public void finished(AutoReconnect.Result r) {
				result.set(r);
			}
		});
		assertTrue("the reconnect ended: " + mLog, soon(() -> result.get() != null, 20_000));
		return back.get();
	}

	@Test
	public void aDroppedLinkSaysWhatWasRunningAndTheStreamAndTheRecordingComeBack() throws Exception {
		Device first = device();
		assertTrue("connected: " + mLog, first.connect());
		assertTrue(first.startStreaming());
		File recording = first.startRecording(mFolder.getRoot());
		assertTrue(soon(() -> first.figures().samples > 5, 5000));

		assertTrue(mRecorded.drop("the sensor went out of range"));
		assertTrue("the drop was heard: " + mLog, soon(() -> mDrops.get() == 1, 5000));
		assertTrue(mBefore.get().streaming);
		assertTrue(mBefore.get().recording);
		assertFalse(mBefore.get().sdLogging);
		assertEquals(Boolean.FALSE, mByUpdate.get());
		// The recording was saved when the link dropped, whole.
		assertFalse(first.figures().recordingNow);
		List<String> rows = java.nio.file.Files.readAllLines(recording.toPath(), StandardCharsets.UTF_8);
		assertTrue("rows: " + rows.size(), rows.size() > 2);
		assertEquals(rows.get(0).split(",").length, rows.get(rows.size() - 1).split(",").length);

		// The next two tries are refused; the third connects.
		mRefusals.set(2);
		List<String> banners = Collections.synchronizedList(new ArrayList<String>());
		AtomicReference<AutoReconnect.Result> result = new AtomicReference<AutoReconnect.Result>();
		Device second = reconnect(AT_ONCE, banners, result);
		assertEquals(mLog.toString(), ReconnectAction.Outcome.CONNECTED, result.get().outcome);
		assertEquals(3, result.get().attempts);
		assertEquals("the test refused it", result.get().lastError);
		assertNotNull(second);
		assertEquals("The link dropped. Reconnecting over Recorded\u2026", banners.get(0));
		assertTrue(banners.toString(), banners.contains("The link dropped. Reconnecting over Recorded (try 3)\u2026"));
		assertTrue(second.figures().ready());

		// What was running is put back: the stream, and the recording in a new file.
		assertEquals("Reconnected and streaming again", second.resume(mBefore.get(), mFolder.getRoot()));
		DeviceFigures f = second.figures();
		assertTrue(f.streaming());
		assertTrue(f.recordingNow);
		assertNotEquals(recording.getAbsolutePath(), f.recording);
		assertTrue(mLog.toString(), logged("restarting the stream"));
		assertTrue(soon(() -> second.figures().samples > 5, 5000));
		assertTrue(second.stopStreaming());
		// A refused try is not a drop, and nor is this stop: one drop was heard.
		assertEquals(1, mDrops.get());
	}

	@Test
	public void aDropWithNothingRunningPutsNothingBack() throws Exception {
		Device first = device();
		assertTrue(first.connect());
		assertTrue(mRecorded.drop());
		assertTrue(soon(() -> mDrops.get() == 1, 5000));
		assertFalse(mBefore.get().streaming);
		assertFalse(mBefore.get().recording);
		AtomicReference<AutoReconnect.Result> result = new AtomicReference<AutoReconnect.Result>();
		Device second = reconnect(AT_ONCE, new ArrayList<String>(), result);
		assertEquals(1, result.get().attempts);
		int writes = mRecorded.writes().size();
		assertEquals("Reconnected to the sensor", second.resume(mBefore.get(), mFolder.getRoot()));
		assertTrue(second.figures().ready());
		// The status was read, and nothing was started.
		assertEquals(1, mRecorded.writes().size() - writes);
	}

	@Test
	public void aStreamThatWasLoggingToTheSdCardGetsItsLogBackWhenTheStatusSaysTheLogEnded() throws Exception {
		Device first = device();
		assertTrue(first.connect());
		// The recorded sensor's status says it is not logging: a log that ran before the drop ended with the link.
		int writes = mRecorded.writes().size();
		assertEquals("Reconnected and streaming again", first.resume(new AutoReconnect.Before(true, true, false), mFolder.getRoot()));
		assertTrue(mLog.toString(), logged("restarting the stream and the SD log, which ended with the link"));
		List<String> sent = new ArrayList<String>();
		for (byte[] w : mRecorded.writes().subList(writes, mRecorded.writes().size())) {
			sent.add(RecordedSensor.hex(w));
		}
		// The status read (0x72), the stream's start (0x07), then the log's own start (0x92) while it streams.
		assertEquals("72", sent.get(0));
		assertTrue(sent.toString(), sent.indexOf("07") > 0 && sent.indexOf("92") > sent.indexOf("07"));
	}

	@Test
	public void disconnectIsNotADropAndNorIsAHandshakeThatNeverFinished() throws Exception {
		Device first = device();
		assertTrue(first.connect());
		first.disconnect();
		// A link that drops before the handshake has finished: nothing to come back to.
		Device never = device();
		RecordedDevice.Hold hold = mRecorded.holdReplies(0x3f);
		Thread connecting = new Thread(never::connect);
		connecting.start();
		assertTrue(soon(() -> hold.held() > 0, 5000));
		assertTrue(mRecorded.drop());
		connecting.join(10_000);
		hold.release();
		assertFalse(never.figures().connected());
		Thread.sleep(300);
		assertEquals(0, mDrops.get());
		assertNull(mBefore.get());
	}

	@Test
	public void theReconnectGivesUpWhenItsLimitRunsOutAndNoDeviceComesBack() throws Exception {
		Device first = device();
		assertTrue(first.connect());
		assertTrue(mRecorded.drop());
		assertTrue(soon(() -> mDrops.get() == 1, 5000));
		mRefusals.set(5);
		AtomicReference<AutoReconnect.Result> result = new AtomicReference<AutoReconnect.Result>();
		Device second = reconnect(AT_ONCE.withMaxAttempts(2), new ArrayList<String>(), result);
		assertNull(second);
		assertEquals(ReconnectAction.Outcome.GAVE_UP, result.get().outcome);
		assertEquals(2, result.get().attempts);
		assertTrue(mLog.toString(), logged("ERROR automatic reconnect gave up: the test refused it"));
	}
}
