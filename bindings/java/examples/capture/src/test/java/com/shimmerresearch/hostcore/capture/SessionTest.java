package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;

import org.junit.Test;

/** How a session ends: a command the device never answers fails the protocol, and the session ends saying why. */
public class SessionTest {

	@Test
	public void aCommandTheDeviceNeverAnswersEndsTheSessionWithTheProtocolsError() throws Exception {
		List<String> log = Collections.synchronizedList(new ArrayList<String>());
		// The session alone, with the answer to the event markers' probe asked at READY.
		RecordedSensor sensor = new RecordedSensor(
				RecordedSensor.read(RecordingTest.TRACES, Arrays.asList("shimmer3r_session", "events_and_audio_view")),
				"Recorded");
		Device device = new Device(RecordedSensor.NAME, sensor, false, log::add);
		assertTrue(device.connect());
		assertTrue(log.toString(), device.figures().ready());
		// The device now acknowledges a toggle of the red LED that no trace recorded (it keeps the LED), so
		// its answer is held, never released: the toggle goes unanswered.
		sensor.device().holdReplies(0x06);
		assertFalse(device.toggleLed());
		Figures f = device.figures();
		assertTrue(f.ended);
		// The protocol's ERROR, and the status read it failed.
		assertEquals(log.toString(), 2, f.errors);
		// Ended by the protocol's ERROR, with its words, not only by its failed state after it.
		String error = null;
		synchronized (log) {
			for (String line : log) {
				// The first: the protocol's own; the status read after the toggle then fails by it.
				if (error == null && line.startsWith("ERROR ")) {
					error = line.substring("ERROR ".length());
				}
			}
		}
		assertEquals(log.toString(), error, f.endReason);
		assertTrue(f.stateText().startsWith("DISCONNECTED ("));
		// Every later command fails at once, saying why.
		assertFalse(device.readBattery());
		device.disconnect();
	}

	/** A link that opens only when told to, and counts what was asked of it. */
	private static final class SlowLink implements Link {
		final java.util.concurrent.CountDownLatch opening = new java.util.concurrent.CountDownLatch(1);
		final java.util.concurrent.CountDownLatch release = new java.util.concurrent.CountDownLatch(1);
		volatile boolean open;
		volatile int closedOnceOpen;

		@Override
		public String description() {
			return "Slow";
		}

		@Override
		public void open(Receiver receiver) throws java.io.IOException {
			opening.countDown();
			try {
				release.await();
			} catch (InterruptedException e) {
				throw new java.io.IOException("interrupted");
			}
			open = true;
		}

		@Override
		public void write(byte[] bytes) {
		}

		// One close at a time. The session closes its link from two threads when it is closed while
		// the link opens: its own, in open(), and the one that ends it (Session-close). Closing again
		// does nothing, as Link says, so two that overlap must not both find the link open.
		@Override
		public synchronized void close() {
			if (open) {
				closedOnceOpen++;
				open = false;
			}
		}
	}

	@Test
	public void aLinkThatOpensAfterItsSessionWasClosedIsClosed() throws Exception {
		// Disconnect, or a reconnect's try given up on, while the link is still opening (over Bluetooth
		// Classic, opening the port is the connect, and takes seconds).
		List<String> log = Collections.synchronizedList(new ArrayList<String>());
		SlowLink link = new SlowLink();
		Device device = new Device("Slow", link, false, log::add);
		java.util.concurrent.atomic.AtomicReference<Object> result = new java.util.concurrent.atomic.AtomicReference<Object>();
		Thread connecting = new Thread(() -> {
			try {
				result.set(device.connect());
			} catch (RuntimeException e) {
				result.set(e);
			}
		});
		connecting.start();
		assertTrue(link.opening.await(5, java.util.concurrent.TimeUnit.SECONDS));
		device.disconnect();
		link.release.countDown();
		connecting.join(5000);
		assertFalse(connecting.isAlive());
		assertEquals(log.toString(), Boolean.FALSE, result.get());
		assertFalse("the link that opened is left open", link.open);
		assertEquals(1, link.closedOnceOpen);
	}
}
