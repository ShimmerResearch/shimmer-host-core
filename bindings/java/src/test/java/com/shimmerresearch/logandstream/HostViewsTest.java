package com.shimmerresearch.logandstream;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

/**
 * The stream's time axis and what a host shows beside a configuration (C ABI 30); the traces
 * stream_timeline, config_host_views_gsr and config_host_views_exg are replayed by
 * {@link TraceReplayTest}, and these check the calls on a configuration of bytes and before any
 * handshake.
 */
public class HostViewsTest {

	@Test
	public void aDeviceNotYetKnownHasNoTimeline() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			StreamTimeline t = p.getStreamTimeline();
			assertEquals(StreamTimeline.Source.NONE, t.source);
			assertTrue(Double.isNaN(t.skewMs) && Double.isNaN(t.uncertaintyMs));
		}
	}

	@Test
	public void aGsrBoardHoldsEcgWithItsNameAndHasNoExgModes() {
		try (Configuration c = new Configuration(new byte[384], 10, 1, 1, 16, 48, 8, 1)) {
			assertEquals("this library has no sensor nonesuch", c.sensorUnavailable("nonesuch"));
			assertTrue(c.sensorUnavailable("ecg").contains("GSR+ (SR48)"));
			assertNull(c.sensorUnavailable("gsr"));
			assertTrue(c.getExgModes().isEmpty());
			assertEquals(-1, c.getExgMode());
		}
	}

	@Test
	public void theTcxoIsAlwaysHeldAndTheEventChannelOpensWhenTheDeviceSaysSo() {
		try (Configuration c = new Configuration(new byte[384], 10, 1, 1, 16, 48, 8, 1)) {
			assertTrue(c.settingGate("tcxo").contains("firmware clears"));
			assertNull(c.settingGate("gyro_range"));
			assertTrue(c.settingGate("button_mode").contains("event channel"));
			c.setEventChannel(true);
			assertNull(c.settingGate("button_mode"));
		}
	}
}
