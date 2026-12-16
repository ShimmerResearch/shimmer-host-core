package com.shimmerresearch.hostcore.smartdock;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.nio.charset.StandardCharsets;
import java.util.List;

import org.junit.Test;

import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.Output;
import com.shimmerresearch.hostcore.State;

/**
 * The Java binding's base, beyond what the traces cover: the traces compare the C ABI's codes as
 * the binding writes them back, so here each code is read as the name it stands for.
 */
public class SmartDockProtocolTest {

	private static final long MONO = 1000;
	private static final long WALL = 1790960000000L;

	private static byte[] ascii(String text) {
		return text.getBytes(StandardCharsets.US_ASCII);
	}

	private static String written(Output out) {
		return new String(out.getWrites().get(0), StandardCharsets.US_ASCII);
	}

	private static Event last(Output out, Event.Type type) {
		Event found = null;
		for (Event e : out.getEvents()) {
			if (e.type == type) {
				found = e;
			}
		}
		return found;
	}

	/** A Base6 with Shimmers in slots 1, 2 and 4, READY. */
	private static SmartDockProtocol base6() {
		SmartDockProtocol b = new SmartDockProtocol();
		assertEquals("SDV$", written(b.connect(MONO, WALL)));
		assertEquals("SDQ$", written(b.receive(ascii("V,2,3,0,5,0\r\n"), MONO, WALL)));
		Output out = b.receive(ascii("Q,110100\r\n"), MONO, WALL);
		assertArrayEquals(new boolean[] { true, true, false, true, false, false }, last(out, Event.Type.OCCUPANCY).occupancy);
		assertEquals(State.READY, b.getState());
		return b;
	}

	@Test
	public void theBaseIsReadAsItsVersionAndSlots() {
		try (SmartDockProtocol b = new SmartDockProtocol()) {
			assertNull(b.getSmartDockVersion());
			assertEquals(0, b.getSlotCount());
		}
		try (SmartDockProtocol b = base6()) {
			SmartDockVersion v = b.getSmartDockVersion();
			assertEquals(SmartDockVersion.BASE6, v.hardware);
			assertEquals("Base6", v.getName());
			assertEquals("0.5.0", v.getFirmwareText());
			assertEquals(6, b.getSlotCount());
		}
	}

	@Test
	public void aSlotSelectedWithItsSdCardIsReadAsSuch() {
		try (SmartDockProtocol b = base6()) {
			assertEquals("SDC,04$", written(b.selectSlot(4, SlotAccess.WITH_SD_CARD, MONO, WALL)));
			b.receive(ascii("C,04\r\n"), MONO + 5, WALL + 5);
			assertEquals(MONO + 5 + 6000, b.nextDeadline());
			Output out = b.tick(MONO + 5 + 6000, WALL + 5 + 6000);
			assertEquals(new ActiveSlot(4, SlotAccess.WITH_SD_CARD), ActiveSlot.of(last(out, Event.Type.ACTIVE_SLOT)));
			SmartDockResult result = SmartDockResult.of(last(out, Event.Type.SMARTDOCK_RESULT));
			assertEquals(SmartDockResult.Request.SELECT_SLOT, result.request);
			assertEquals(SmartDockResult.Outcome.COMPLETE, result.outcome);
			assertEquals("SDP,02$", written(b.selectSlot(2, SlotAccess.WITHOUT_SD_CARD, MONO + 7000, WALL + 7000)));
		}
	}

	/**
	 * The command in flight answered {@code line} at once on every try, or never if null. Each
	 * failed try but the last is a DISCARDED saying which, and the command is sent again at
	 * {@code nextDeadline()}, 2000 ms later: 15 tries in all. The last try's output, which holds the
	 * result; {@code clock[0]} ends at its time.
	 */
	private static Output everyTry(SmartDockProtocol b, String line, long[] clock) {
		for (int attempt = 1;; attempt++) {
			Output out;
			if (line == null) {
				clock[0] = b.nextDeadline();
				out = b.tick(clock[0], WALL + clock[0] - MONO);
			} else {
				out = b.receive(ascii(line), clock[0], WALL + clock[0] - MONO);
			}
			if (attempt == 15) {
				return out;
			}
			String why = last(out, Event.Type.DISCARDED).message;
			assertTrue(why, why.endsWith("try " + attempt + " of 15; sent again in 2000 ms"));
			assertEquals(clock[0] + 2000, b.nextDeadline());
			clock[0] = b.nextDeadline();
			assertEquals(1, b.tick(clock[0], WALL + clock[0] - MONO).getWrites().size());
		}
	}

	@Test
	public void eachRequestAndOutcomeIsReadByItsCode() {
		try (SmartDockProtocol b = base6()) {
			long[] clock = { MONO };
			b.readOccupancy(MONO, WALL);
			SmartDockResult refused = SmartDockResult.of(last(everyTry(b, "E\r\n", clock), Event.Type.SMARTDOCK_RESULT));
			assertEquals(SmartDockResult.Request.READ_OCCUPANCY, refused.request);
			assertEquals(SmartDockResult.Outcome.REFUSED, refused.outcome);
			assertEquals("occupancy read: SDQ$: refused (E), try 15 of 15", refused.message);
			assertEquals(MONO + 14 * 2000, clock[0]);
			b.readActiveSlot(clock[0], WALL);
			SmartDockResult unanswered = SmartDockResult.of(last(everyTry(b, null, clock), Event.Type.SMARTDOCK_RESULT));
			assertEquals(SmartDockResult.Request.READ_ACTIVE_SLOT, unanswered.request);
			assertEquals(SmartDockResult.Outcome.UNANSWERED, unanswered.outcome);
			long t = clock[0];
			b.selectSlot(3, SlotAccess.WITHOUT_SD_CARD, t, WALL);
			Output out = everyTry(b, "P,05\r\n", clock);
			assertEquals(new ActiveSlot(5, SlotAccess.WITHOUT_SD_CARD), ActiveSlot.of(last(out, Event.Type.ACTIVE_SLOT)));
			assertEquals(SmartDockResult.Outcome.OTHER_SLOT, SmartDockResult.of(last(out, Event.Type.SMARTDOCK_RESULT)).outcome);
			t = clock[0];
			b.disconnectAllSlots(t, WALL);
			out = b.receive(ascii("D\r\n"), t, WALL);
			assertNull(ActiveSlot.of(last(out, Event.Type.ACTIVE_SLOT)));
			assertEquals(SmartDockResult.Request.DISCONNECT_ALL_SLOTS, SmartDockResult.of(last(out, Event.Type.SMARTDOCK_RESULT)).request);
			b.readOccupancy(t, WALL);
			out = b.receive(ascii("Q,1101\r\n"), t, WALL);
			assertEquals(SmartDockResult.Outcome.MALFORMED_REPLY, SmartDockResult.of(last(out, Event.Type.SMARTDOCK_RESULT)).outcome);
			b.readOccupancy(t, WALL);
			List<Event> lost = b.linkLost("unplugged", t, WALL).getEvents();
			assertEquals(SmartDockResult.Outcome.UNFINISHED, SmartDockResult.of(lost.get(0)).outcome);
		}
	}

	@Test
	public void aRefusedCommandIsSentAgainAndTakenOnALaterTry() {
		// A Base6 on the bench refused most slot changes at random; each was taken when sent again.
		try (SmartDockProtocol b = base6()) {
			assertEquals("SDC,02$", written(b.selectSlot(2, SlotAccess.WITH_SD_CARD, MONO, WALL)));
			Output out = b.receive(ascii("E\r\n"), MONO + 15, WALL + 15);
			assertEquals("SDC,02$: refused (E), try 1 of 15; sent again in 2000 ms", last(out, Event.Type.DISCARDED).message);
			assertNull(last(out, Event.Type.SMARTDOCK_RESULT));
			assertEquals(MONO + 15 + 2000, b.nextDeadline());
			assertEquals("SDC,02$", written(b.tick(MONO + 15 + 2000, WALL + 15 + 2000)));
			b.receive(ascii("C,02\r\n"), MONO + 3500, WALL + 3500);
			out = b.tick(MONO + 3500 + 6000, WALL + 3500 + 6000);
			SmartDockResult result = SmartDockResult.of(last(out, Event.Type.SMARTDOCK_RESULT));
			assertEquals(SmartDockResult.Outcome.COMPLETE, result.outcome);
			assertEquals("slot 2 with its SD card routed on try 2 of 15, settled 6000 ms; the Shimmer's UART is its Shimmer's",
					result.message);
		}
	}

	@Test
	public void aSlotThatIsNotAByteIsRefusedByTheBinding() {
		try (SmartDockProtocol b = base6()) {
			try {
				b.selectSlot(256, SlotAccess.WITHOUT_SD_CARD, MONO, WALL);
				fail("slot 256 taken");
			} catch (IllegalArgumentException expected) {
				// SHIMMER_ERROR_ARGUMENT, and nothing sent
			}
			assertEquals(State.READY, b.getState());
			assertEquals(Event.Type.SMARTDOCK_RESTARTED,
					b.receive(ascii("Shimmer SmartDock Initialised\r\n"), MONO, WALL).getEvents().get(0).type);
		}
	}
}
