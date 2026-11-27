package com.shimmerresearch.logandstream;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

/**
 * The calibration dump's bytes and the configuration bytes the firmware rewrites (C ABI 27); the
 * traces are replayed by {@link TraceReplayTest}, and these check the calls before any handshake.
 */
public class CalibrationDumpTest {

	@Test
	public void nothingIsHandedOutBeforeTheHandshake() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			assertEquals(0, p.getCalibrationDump().length);
			assertTrue(p.getConfigRewrittenRanges().isEmpty());
		}
	}

	@Test
	public void aDumpWrittenBeforeReadyFailsTheProtocolAndSendsNothing() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			Output out = p.writeCalibrationDump(new byte[] { 2, 0, 1, 2 }, 1000, 2000);
			assertTrue(out.getWrites().isEmpty());
			assertEquals(LogAndStreamProtocol.State.FAILED, p.getState());
			assertEquals("write_calibration_dump() called in state Disconnected", out.getEvents().get(0).message);
		}
	}
}
