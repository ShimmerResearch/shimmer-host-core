package com.shimmerresearch.hostcore.neurolynq;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import org.junit.Test;

import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.Output;
import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.TraceReplayTest;
import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * The NeuroLynQ Span through {@link SpanProtocol}, with bytes captured from a Span and its nodes:
 * the typed fields of its events (the staged traces check them line by line; here each is checked by
 * name), its queries, a call refused unsent, and a closed handle; and each of the Span's codes as
 * the header defines it, which the traces cannot see.
 */
public class SpanProtocolTest {

	// Captured from a Span (firmware 2.1.0) and two nodes.
	private static final byte[] RX_VER = unhex("24 02 09 01 03 07 0B 00 02 00 01 00 33 FD");
	private static final byte[] RX_SETTINGS_TRIAL = unhex("24 02 09 09 00 13 9B C8 00 00 03 34 E8 E8");
	private static final byte[] RX_ACK = unhex("24 FF D9 B2");
	private static final byte[] RX_SETTINGS_CHANNEL_20 = unhex("24 02 09 09 00 14 9B C8 00 00 03 34 AC F1");
	private static final byte[] RX_STATUS_NODE_1 = unhex("24 02 10 09 06 00 00 00 01 9D 00 FB 09 C0 C0 08 00 00 E9 CA 6C");
	private static final byte[] RX_DATA_NODE_1 = unhex("24 02 0B 09 06 00 00 00 01 9B A8 02 FF E9 B1 7E");

	private static final long T = 1790960000000L;

	private static byte[] unhex(String text) {
		return TraceReplayTest.unhex(text.replace(" ", ""));
	}

	private static String hex(byte[] bytes) {
		return TraceReplayTest.hex(bytes);
	}

	/** The one event of {@code type} the call produced. */
	private static Event only(Output out, Event.Type type) {
		Event found = null;
		for (Event e : out.getEvents()) {
			if (e.type == type) {
				assertNull("one event of type " + type, found);
				found = e;
			}
		}
		assertNotNull("one event of type " + type, found);
		return found;
	}

	/** A Span connected as captured: READY on channel 19. */
	private static SpanProtocol ready() {
		SpanProtocol span = new SpanProtocol();
		assertEquals("2403020103cadc", hex(span.connect(1000, T).getWrites().get(0)));
		span.receive(RX_VER, 1005, T + 5);
		Output out = span.receive(RX_SETTINGS_TRIAL, 1010, T + 10);
		assertEquals(new SpanSettings(19, 0x9BC8, 0, 820), SpanSettings.of(only(out, Event.Type.SPAN_SETTINGS)));
		String initialised = only(out, Event.Type.INITIALISED).message;
		assertTrue(initialised, initialised.startsWith("Span, firmware 2.1.0, channel 19"));
		assertEquals(State.READY, span.getState());
		return span;
	}

	@Test
	public void connectIdentifiesTheSpanAndReadsItsSettings() {
		try (SpanProtocol span = new SpanProtocol()) {
			assertNull(span.getSpanVersion());
			assertNull(span.getSettings());
		}
		try (SpanProtocol span = ready()) {
			SpanVersion v = span.getSpanVersion();
			assertEquals(SpanVersion.HARDWARE, v.hardware);
			assertEquals(SpanVersion.FIRMWARE_IDENTIFIER, v.firmwareIdentifier);
			assertEquals(2, v.major);
			assertEquals(1, v.minor);
			assertEquals(0, v.internal);
			assertEquals("2.1.0", v.getFirmwareText());
			assertEquals(new SpanSettings(19, 0x9BC8, 0, 820), span.getSettings());
			assertEquals(25.024, span.getSettings().getWindowMs(), 0.0005);
			assertEquals(Long.MAX_VALUE, span.nextDeadline());
		}
	}

	@Test
	public void aSettingsWriteEndsWithTheSettingsReadBackAndItsResult() {
		try (SpanProtocol span = ready()) {
			span.writeSettings(new SpanSettings(20, 0x9BC8, 0, 820), 1100, T + 100);
			span.receive(RX_ACK, 1110, T + 110);
			Output out = span.receive(RX_SETTINGS_CHANNEL_20, 1120, T + 120);
			assertEquals(20, SpanSettings.of(only(out, Event.Type.SPAN_SETTINGS)).channel);
			SpanResult result = SpanResult.of(only(out, Event.Type.SPAN_RESULT));
			assertEquals(SpanResult.Request.WRITE_SETTINGS, result.request);
			assertEquals(SpanResult.Outcome.COMPLETE, result.outcome);
			assertTrue(result.isComplete());
			assertEquals(20, span.getSettings().channel);
		}
	}

	@Test
	public void aNodesStatusAndReadingArriveAsTypedEventsEachWithItsFrame() {
		try (SpanProtocol span = ready()) {
			span.setSweep(SpanProtocol.DEFAULT_WINDOW_TICKS, 1);
			Output sent = span.requestStatus(SpanProtocol.BROADCAST, 1100, T + 100);
			assertEquals("2401060905ffff9c0015cd", hex(sent.getWrites().get(0)));
			Event status = only(span.receive(RX_STATUS_NODE_1, 1105, T + 105), Event.Type.NODE_STATUS);
			NodeStatus st = NodeStatus.of(status);
			assertEquals(0, st.status);
			assertEquals(0x09FB, st.batteryAdc);
			assertEquals(0xC0, st.charger);
			assertEquals(Long.valueOf(2240), st.usedKib);
			RadioFrame frame = RadioFrame.of(status);
			assertEquals(1, frame.source);
			assertEquals(0, frame.destination);
			assertEquals(0x9D, frame.am);
			assertEquals(-23, frame.rssiRaw);
			assertEquals(-68, frame.rssiDbm);
			assertEquals(1105, frame.monotonicMs);
			assertEquals(T + 105, frame.wallMs);
			assertEquals("00fb09c0c0080000", hex(frame.payload));
			assertArrayEquals(frame.payload, status.packet);
			// The highest node 0x0001: one slot of 131 ticks, a 4 ms sweep.
			SpanResult swept = SpanResult.of(only(span.tick(1104, T + 104), Event.Type.SPAN_RESULT));
			assertEquals(SpanResult.Request.REQUEST_STATUS, swept.request);
			assertEquals("GET_STATUS: to every node; 1 node(s) answered within the 4 ms sweep", swept.message);

			span.requestData(1, 1200, T + 200);
			Output out = span.receive(RX_DATA_NODE_1, 1205, T + 205);
			NodeData data = NodeData.of(only(out, Event.Type.NODE_DATA));
			assertEquals(0, data.gsrRange);
			assertEquals(0x02A8, data.gsrAdc);
			assertNull(data.heartRate);
			SpanResult answered = SpanResult.of(only(out, Event.Type.SPAN_RESULT));
			assertEquals(SpanResult.Request.REQUEST_DATA, answered.request);
			assertEquals("GET_DATA: node 0x0001 answered RSP_DATA", answered.message);
		}
	}

	@Test
	public void aCallTheNodesDoNotTakeEndsAtOnceSendsNothingAndTheSessionGoesOn() {
		try (SpanProtocol span = ready()) {
			Output out = span.testCommand(SpanProtocol.BROADCAST, 6, 1100, T + 100);
			assertTrue(out.getWrites().isEmpty());
			SpanResult result = SpanResult.of(only(out, Event.Type.SPAN_RESULT));
			assertEquals(SpanResult.Outcome.NOT_SENT, result.outcome);
			assertFalse(result.isComplete());
			assertEquals(State.READY, span.getState());
			assertEquals(1, span.testCommand(SpanProtocol.BROADCAST, SpanProtocol.TEST_SET_LED, 3, 1101, T + 101).getWrites().size());
		}
	}

	@Test
	public void aValueThatDoesNotFitItsFieldThrowsAndAClosedSpanThrows() {
		SpanProtocol span = ready();
		try {
			span.requestData(0x10000, 1100, T + 100);
			fail("destination 0x10000 taken");
		} catch (IllegalArgumentException expected) {
			// SHIMMER_ERROR_ARGUMENT, and nothing sent
		}
		try {
			span.setSweep(0x10000, SpanProtocol.DEFAULT_HIGHEST_ADDRESS);
			fail("a window of 0x10000 ticks taken");
		} catch (IllegalArgumentException expected) {
			// SHIMMER_ERROR_ARGUMENT
		}
		assertEquals(State.READY, span.getState());
		span.close();
		span.close();
		try {
			span.getState();
			fail("a closed Span answered");
		} catch (IllegalStateException expected) {
			assertTrue(expected.getMessage(), expected.getMessage().contains("closed"));
		}
	}

	@Test
	public void theSpansCodesAreTheHeaders() throws Exception {
		String header = new String(Files.readAllBytes(new File("../../include/shimmer_host_core.h").toPath()),
				StandardCharsets.UTF_8);
		// The seven events, each the binding's event type of the header's name.
		String[] events = { "SPAN_SETTINGS", "SPECTRUM", "NODE_DATA", "NODE_STATUS", "RADIO_FRAME", "POWER_ON_RESET",
				"SPAN_RESULT" };
		for (String name : events) {
			assertEquals(name, defined(header, "EVENT_NEUROLYNQ_" + name),
					NativeLibrary.class.getField("EVENT_NEUROLYNQ_" + name).getInt(null));
			Event.Type.valueOf(name);
		}
		for (String name : new String[] { "CHANNEL", "GROUP", "ADDRESS", "WINDOW_TICKS" }) {
			assertEquals(name, defined(header, "NEUROLYNQ_SPAN_SETTING_" + name),
					NativeLibrary.class.getField("NEUROLYNQ_SPAN_SETTING_" + name).getInt(null));
		}
		for (SpanResult.Request r : SpanResult.Request.values()) {
			assertEquals(r.name(), defined(header, "NEUROLYNQ_SPAN_REQUEST_" + r.name()), r.ordinal());
		}
		assertEquals(11, SpanResult.Request.values().length);
		for (SpanResult.Outcome o : SpanResult.Outcome.values()) {
			assertEquals(o.name(), defined(header, "NEUROLYNQ_SPAN_" + o.name()), o.ordinal());
		}
		assertEquals(10, SpanResult.Outcome.values().length);
	}

	/** The value the header defines SHIMMER_{@code name} as. */
	private static int defined(String header, String name) {
		Matcher m = Pattern.compile("#define SHIMMER_" + name + " +(\\d+)\\b").matcher(header);
		assertTrue("SHIMMER_" + name + " in the header", m.find());
		return Integer.parseInt(m.group(1));
	}
}
