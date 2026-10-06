package com.shimmerresearch.protocolcore;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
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

/**
 * {@link CoreHost} with real threads and clocks, over a transport that answers from the recorded
 * Shimmer3R session (its conformance trace): what a new radio gets for free. A port of the Java
 * driver's API_00029_ProtocolHostTest.
 */
public class CoreHostTest {

	private static final long WAIT_MS = 10000;
	private static final File TRACE = new File(System.getProperty("shimmer.traces", "../../conformance/traces"),
			"shimmer3r_session.trace");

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
	private static final class RecordedDevice implements CoreHost.Transport {
		final List<Entry> entries = new ArrayList<Entry>();
		final List<String> writeThreads = Collections.synchronizedList(new ArrayList<String>());
		final List<String> unanswered = Collections.synchronizedList(new ArrayList<String>());
		final ExecutorService radio = Executors.newSingleThreadExecutor();
		volatile CoreHost host;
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

	private static final class Recorder implements CoreHost.Listener {
		final List<CoreEvent> events = Collections.synchronizedList(new ArrayList<CoreEvent>());
		final List<String> threads = Collections.synchronizedList(new ArrayList<String>());

		@Override
		public void onEvent(CoreEvent event) {
			threads.add(Thread.currentThread().getName());
			events.add(event);
		}

		List<CoreEvent> ofType(CoreEvent.Type type) {
			List<CoreEvent> found = new ArrayList<CoreEvent>();
			synchronized (events) {
				for (CoreEvent e : events) {
					if (e.type == type) {
						found.add(e);
					}
				}
			}
			return found;
		}
	}

	private RecordedDevice mDevice;
	private CoreHost mHost;

	private CoreHost start(CoreHost.Listener listener) throws IOException {
		mDevice = new RecordedDevice(Files.readAllLines(TRACE.toPath(), StandardCharsets.UTF_8));
		mHost = new CoreHost(mDevice, listener);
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
		CoreHost host = start(recorder);

		waitUntil(() -> !recorder.ofType(CoreEvent.Type.INITIALISED).isEmpty());
		assertEquals(LogAndStreamProtocolCore.State.READY, host.getState());
		assertEquals(51.2, host.getSamplingRate(), 1e-9);
		host.startStreaming();
		waitUntil(() -> recorder.ofType(CoreEvent.Type.SAMPLE).size() >= expected.size());

		assertEquals(Collections.emptyList(), recorder.ofType(CoreEvent.Type.ERROR));
		assertEquals(LogAndStreamProtocolCore.State.STREAMING, host.getState());
		assertEquals(Collections.emptyList(), mDevice.unanswered);
		List<CoreEvent> samples = recorder.ofType(CoreEvent.Type.SAMPLE);
		assertEquals(expected.size(), samples.size());
		List<CoreChannel> channels = host.getChannels();
		for (int i = 0; i < expected.size(); i++) {
			CoreEvent sample = samples.get(i);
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
		assertEquals(Collections.singleton("CoreHost-protocol"), new HashSet<String>(mDevice.writeThreads));
		assertEquals(Collections.singleton("CoreHost-events"), new HashSet<String>(recorder.threads));
	}

	@Test
	public void aLostLinkIsDeliveredAndEndsTheSession() throws Exception {
		Recorder recorder = new Recorder();
		CoreHost host = start(recorder);
		waitUntil(() -> !recorder.ofType(CoreEvent.Type.INITIALISED).isEmpty());
		int writesBefore = mDevice.writeThreads.size();

		host.onLinkLost("device switched off");
		waitUntil(() -> host.getState() == LogAndStreamProtocolCore.State.DISCONNECTED
				&& !recorder.ofType(CoreEvent.Type.LINK_LOST).isEmpty());
		host.startStreaming();
		Thread.sleep(200);

		assertEquals("device switched off", recorder.ofType(CoreEvent.Type.LINK_LOST).get(0).message);
		CoreEvent secondLast = recorder.events.get(recorder.events.size() - 2);
		CoreEvent last = recorder.events.get(recorder.events.size() - 1);
		assertEquals(CoreEvent.Type.LINK_LOST, secondLast.type);
		assertEquals(LogAndStreamProtocolCore.State.DISCONNECTED, last.state);
		assertEquals("nothing is written after the link is lost", writesBefore, mDevice.writeThreads.size());
	}

	@Test
	public void aListenerThatThrowsDoesNotStopLaterEvents() throws Exception {
		Recorder recorder = new Recorder();
		CoreHost host = start(event -> {
			recorder.onEvent(event);
			if (event.type == CoreEvent.Type.STATE_CHANGED) {
				throw new IllegalStateException("thrown on purpose by the test listener");
			}
		});

		waitUntil(() -> !recorder.ofType(CoreEvent.Type.INITIALISED).isEmpty());

		assertEquals(LogAndStreamProtocolCore.State.READY, host.getState());
	}

	@Test
	public void aClosedHostIgnoresLaterCalls() throws Exception {
		Recorder recorder = new Recorder();
		CoreHost host = start(recorder);
		waitUntil(() -> !recorder.ofType(CoreEvent.Type.INITIALISED).isEmpty());

		host.close();
		host.close(); // a second close does nothing
		host.onBytes(new byte[] { 0x00 });
		host.startStreaming();
		Thread.sleep(100);

		assertTrue(recorder.ofType(CoreEvent.Type.ERROR).isEmpty());
		assertArrayEquals(new Object[0], recorder.ofType(CoreEvent.Type.SAMPLE).toArray());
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
