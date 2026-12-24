package com.shimmerresearch.hostcore.verisense;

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

import org.junit.Test;

import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.TraceReplayTest;
import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * C ABI 51: a Verisense session's queries, as a host uses them: their codes and names, the reply read
 * as fields, the clock set, and what each refuses. Every query is replayed by {@link TraceReplayTest}.
 */
public class Abi51Test {

	private static final File CLOCK = new File(
			"../../conformance/traces/verisense/verisense_session_clock_read_and_set.trace");

	/** Takes a session through its bootstrap, READY, with the clock trace's unit. */
	static void ready(VerisenseSession s) throws IOException {
		s.connect(1000);
		int received = 0;
		for (String line : Files.readAllLines(CLOCK.toPath(), StandardCharsets.UTF_8)) {
			String[] call = line.split("\t");
			if (received < 2 && line.startsWith("call\treceive\t")) {
				s.receive(TraceReplayTest.unhex(call[3]), Long.parseLong(call[2]));
				received++;
			}
		}
		assertEquals(State.READY, s.getState());
	}

	@Test
	public void theQueriesCodesAndNamesAreTheLibrarys() throws IOException {
		String header = new String(Files.readAllBytes(new File("../../include/shimmer_host_core.h").toPath()),
				StandardCharsets.UTF_8);
		assertEquals(53, NativeLibrary.ABI_VERSION);
		assertEquals(NativeLibrary.ABI_VERSION, VerisenseSessionTest.defined(header, "SHIMMER_HOST_CORE_ABI_VERSION"));
		assertEquals(NativeLibrary.EVENT_VERISENSE_QUERY_RESULT,
				VerisenseSessionTest.defined(header, "SHIMMER_EVENT_VERISENSE_QUERY_RESULT"));
		String[] names = { "status", "status2", "time", "set_time", "ble_link_parameters", "ble_link_optimisation",
				"pending_events", "event_log", "record_buffer_details", "rwc_schedule", "flash_lookup_table",
				"production_config", "operational_config" };
		assertEquals(names.length, VerisenseSession.Query.values().length);
		for (VerisenseSession.Query q : VerisenseSession.Query.values()) {
			assertEquals(q.ordinal(), VerisenseSessionTest.defined(header, "SHIMMER_VERISENSE_QUERY_" + q.name()));
			assertEquals(names[q.ordinal()], q.libraryName);
		}
	}

	@Test
	public void aQuerysReplyIsReadAsFields() throws IOException {
		try (VerisenseSession s = new VerisenseSession(); VerisenseMessages m = new VerisenseMessages()) {
			ready(s);
			VerisenseSession.Output out = s.query(VerisenseSession.Query.TIME, 1040);
			assertEquals(1, out.writes.size());
			assertArrayEquals(TraceReplayTest.unhex("150000"), out.writes.get(0).bytes);
			out = s.receive(TraceReplayTest.unhex("350700f888c801ae0700"), 1060);
			assertEquals(1, out.events.size());
			VerisenseSession.Event e = out.events.get(0);
			assertEquals(VerisenseSession.Event.Kind.QUERY_RESULT, e.kind);
			assertEquals(VerisenseSession.Query.TIME, e.query);
			assertTrue(e.complete);
			VerisensePayload clock = m.parsePayload(VerisensePayload.Kind.TIME, e.bytes);
			assertEquals(29919480, clock.fields.number("minutes"), 0);
			assertEquals(1966, clock.fields.number("ticks"), 0);
			assertEquals(State.READY, s.getState());
		}
	}

	@Test
	public void theClockIsSetAndATimeBefore1970IsNotSent() throws IOException {
		try (VerisenseSession s = new VerisenseSession()) {
			ready(s);
			VerisenseSession.Output out = s.setTime(1795172400000L, 1040);
			assertArrayEquals(TraceReplayTest.unhex("2507003489c801000000"), out.writes.get(0).bytes);
			VerisenseSession.Event e = s.receive(TraceReplayTest.unhex("450000"), 1060).events.get(0);
			assertEquals(VerisenseSession.Query.SET_TIME, e.query);
			assertTrue(e.complete);
			assertNull(e.bytes);
			assertEquals("the clock set", e.message);
			out = s.setTime(-1, 1080);
			assertTrue(out.writes.isEmpty());
			assertEquals(VerisenseSession.Query.SET_TIME, out.events.get(0).query);
			assertFalse(out.events.get(0).complete);
			assertEquals(State.READY, s.getState());
		}
	}

	@Test
	public void whatAQueryRefusesLeavesTheSessionAsItWas() {
		try (VerisenseSession s = new VerisenseSession()) {
			try {
				s.query(VerisenseSession.Query.SET_TIME, 0);
				fail("a clock set without a time");
			} catch (IllegalArgumentException expected) {
				// It takes a time: setTime.
			}
			assertEquals(State.DISCONNECTED, s.getState());
			// Before the bootstrap a query is out of place: the session fails, as for any call.
			assertEquals(VerisenseSession.Cause.REFUSED,
					s.query(VerisenseSession.Query.STATUS2, 0).events.get(0).cause);
			assertEquals(State.FAILED, s.getState());
		}
	}
}
