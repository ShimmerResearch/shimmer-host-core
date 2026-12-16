package com.shimmerresearch.hostcore.logandstream;

import static org.junit.Assert.assertTrue;

import org.junit.Test;

/**
 * The configuration bytes the firmware rewrites on a write (C ABI 34); the trace is replayed by
 * {@link TraceReplayTest}, and this checks the call before any handshake.
 */
public class RewrittenBytesTest {

	@Test
	public void nothingIsHandedOutBeforeTheHandshake() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			assertTrue(p.getConfigRewrittenRanges().isEmpty());
		}
	}
}
