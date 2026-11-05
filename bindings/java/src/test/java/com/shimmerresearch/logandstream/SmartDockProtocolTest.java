package com.shimmerresearch.logandstream;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.fail;

import java.nio.charset.StandardCharsets;
import java.util.List;

import org.junit.Test;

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
		assertEquals(LogAndStreamProtocol.State.READY, b.getState());
		return b;
	}

	@Test
	public void theBaseIsReadAsItsVersionAndSlots() {
		try (SmartDockProtocol b = new SmartDockProtocol()) {
			assertNull(b.getBaseVersion());
			assertEquals(0, b.getSlotCount());
		}
		try (SmartDockProtocol b = base6()) {
			BaseVersion v = b.getBaseVersion();
			assertEquals(BaseVersion.BASE6, v.hardware);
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
			assertEquals(new ActiveSlot(4, SlotAccess.WITH_SD_CARD), last(out, Event.Type.ACTIVE_SLOT).activeSlot);
			BaseResult result = last(out, Event.Type.BASE_RESULT).base;
			assertEquals(BaseResult.Request.SELECT_SLOT, result.request);
			assertEquals(BaseResult.Outcome.COMPLETE, result.outcome);
			assertEquals("SDP,02$", written(b.selectSlot(2, SlotAccess.WITHOUT_SD_CARD, MONO + 7000, WALL + 7000)));
		}
	}

	@Test
	public void eachRequestAndOutcomeIsReadByItsCode() {
		try (SmartDockProtocol b = base6()) {
			b.readOccupancy(MONO, WALL);
			BaseResult refused = last(b.receive(ascii("E\r\n"), MONO, WALL), Event.Type.BASE_RESULT).base;
			assertEquals(BaseResult.Request.READ_OCCUPANCY, refused.request);
			assertEquals(BaseResult.Outcome.REFUSED, refused.outcome);
			b.readActiveSlot(MONO, WALL);
			BaseResult unanswered = last(b.tick(MONO + 1000, WALL + 1000), Event.Type.BASE_RESULT).base;
			assertEquals(BaseResult.Request.READ_ACTIVE_SLOT, unanswered.request);
			assertEquals(BaseResult.Outcome.UNANSWERED, unanswered.outcome);
			b.selectSlot(3, SlotAccess.WITHOUT_SD_CARD, MONO + 1000, WALL + 1000);
			Output out = b.receive(ascii("P,05\r\n"), MONO + 1000, WALL + 1000);
			assertEquals(new ActiveSlot(5, SlotAccess.WITHOUT_SD_CARD), last(out, Event.Type.ACTIVE_SLOT).activeSlot);
			assertEquals(BaseResult.Outcome.OTHER_SLOT, last(out, Event.Type.BASE_RESULT).base.outcome);
			b.disconnectAllSlots(MONO + 1000, WALL + 1000);
			out = b.receive(ascii("D\r\n"), MONO + 1000, WALL + 1000);
			assertNull(last(out, Event.Type.ACTIVE_SLOT).activeSlot);
			assertEquals(BaseResult.Request.DISCONNECT_ALL_SLOTS, last(out, Event.Type.BASE_RESULT).base.request);
			b.readOccupancy(MONO + 1000, WALL + 1000);
			out = b.receive(ascii("Q,1101\r\n"), MONO + 1000, WALL + 1000);
			assertEquals(BaseResult.Outcome.MALFORMED_REPLY, last(out, Event.Type.BASE_RESULT).base.outcome);
			b.readOccupancy(MONO + 1000, WALL + 1000);
			List<Event> lost = b.linkLost("unplugged", MONO + 1000, WALL + 1000).getEvents();
			assertEquals(BaseResult.Outcome.UNFINISHED, lost.get(0).base.outcome);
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
			assertEquals(LogAndStreamProtocol.State.READY, b.getState());
			assertEquals(Event.Type.BASE_RESTARTED,
					b.receive(ascii("Shimmer SmartDock Initialised\r\n"), MONO, WALL).getEvents().get(0).type);
		}
	}
}
