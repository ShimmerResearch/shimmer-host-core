package com.shimmerresearch.logandstream.capture;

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
}
