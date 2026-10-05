package com.shimmerresearch.protocolcore;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.util.Arrays;

import org.junit.Test;

/** The Java binding's own behaviour, beyond what the traces cover. */
public class LogAndStreamProtocolCoreTest {

	private static final long MONO = 1000;
	private static final long WALL = 1790960000000L;

	@Test
	public void theLibraryIsTheVersionThisBindingWasBuiltFor() {
		assertEquals("0.1.0", LogAndStreamProtocolCore.coreVersion());
	}

	@Test
	public void aNewProtocolIsDisconnectedWithNothingPending() {
		try (LogAndStreamProtocolCore p = new LogAndStreamProtocolCore()) {
			assertEquals(LogAndStreamProtocolCore.State.DISCONNECTED, p.getState());
			assertEquals(Long.MAX_VALUE, p.nextDeadline());
			assertTrue(Double.isNaN(p.getSamplingRate()));
			assertTrue(p.getChannels().isEmpty());
		}
	}

	@Test
	public void theHandshakeStartsOnTheMonotonicClock() {
		try (LogAndStreamProtocolCore p = new LogAndStreamProtocolCore()) {
			CoreOutput out = p.connect(MONO, WALL);
			assertTrue(out.getWrites().isEmpty());
			assertEquals(MONO + 300, p.nextDeadline());
			// The wall clock jumping a day ahead does not start it early.
			assertTrue(p.tick(MONO + 299, WALL + 86_400_000L).isEmpty());
			out = p.tick(MONO + 300, WALL);
			assertEquals(1, out.getWrites().size());
			assertTrue(Arrays.equals(new byte[] { 0x3F }, out.getWrites().get(0)));
		}
	}

	@Test
	public void aClosedProtocolRefusesCalls() {
		LogAndStreamProtocolCore p = new LogAndStreamProtocolCore();
		p.close();
		p.close(); // a second close does nothing
		try {
			p.connect(MONO, WALL);
			fail("a closed protocol was used");
		} catch (IllegalStateException expected) {
			assertTrue(expected.getMessage().contains("closed"));
		}
	}

	@Test
	public void aLinkLostReasonComesBackAsGiven() {
		try (LogAndStreamProtocolCore p = new LogAndStreamProtocolCore()) {
			p.connect(MONO, WALL);
			String reason = "déconnecté: 设备已关闭";
			CoreOutput out = p.linkLost(reason, MONO + 10, WALL + 10);
			assertEquals(CoreEvent.Type.LINK_LOST, out.getEvents().get(0).type);
			assertEquals(reason, out.getEvents().get(0).message);
			assertEquals(LogAndStreamProtocolCore.State.DISCONNECTED, p.getState());
			assertFalse(out.getEvents().isEmpty());
		}
	}
}
