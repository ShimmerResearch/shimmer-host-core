package com.shimmerresearch.hostcore.logandstream;

import static org.junit.Assert.assertEquals;

import org.junit.Test;

/**
 * What to send to a Shimmer3 or Shimmer3R once reconnected (C ABI 33):
 * {@link StreamResumeAction#plan}. The reconnect traces replay the same through the trace replay;
 * this checks the binding's own arguments.
 */
public class StreamResumeActionTest {

	/**
	 * What to send once back, the core's table: a stream comes back as a stream, and as stream and
	 * log only when the status says the log ended too; never a second log on a guess.
	 */
	@Test
	public void theStreamComesBackAndALogOnlyWhenTheStatusSaysItEnded() {
		assertEquals(StreamResumeAction.NONE, StreamResumeAction.plan(false, false, null, null));
		assertEquals(StreamResumeAction.NONE, StreamResumeAction.plan(false, true, false, false));
		assertEquals(StreamResumeAction.NONE, StreamResumeAction.plan(true, false, true, false));
		assertEquals(StreamResumeAction.NONE, StreamResumeAction.plan(true, true, true, null));
		assertEquals(StreamResumeAction.START_STREAMING, StreamResumeAction.plan(true, false, false, false));
		assertEquals(StreamResumeAction.START_STREAMING, StreamResumeAction.plan(true, true, false, true));
		assertEquals(StreamResumeAction.START_STREAMING_AND_LOGGING, StreamResumeAction.plan(true, true, false, false));
		assertEquals(StreamResumeAction.START_STREAMING, StreamResumeAction.plan(true, true, null, null));
		assertEquals(StreamResumeAction.START_STREAMING, StreamResumeAction.plan(true, true, false, null));
		assertEquals(StreamResumeAction.START_STREAMING_AND_LOGGING, StreamResumeAction.plan(true, true, null, false));
		// From a STATUS event's status: docked, sensing, rtcSet, sdLogging, streaming, then the rest.
		DeviceStatus loggingOnly = new DeviceStatus(new double[] { 0, 1, 1, 1, 0, 1, 0, 0, -1, -1, -1 });
		DeviceStatus idle = new DeviceStatus(new double[] { 0, 0, 1, 0, 0, 1, 0, 0, -1, -1, -1 });
		DeviceStatus streaming = new DeviceStatus(new double[] { 0, 1, 1, 0, 1, 1, 0, 0, -1, -1, -1 });
		assertEquals(StreamResumeAction.START_STREAMING, StreamResumeAction.plan(true, true, loggingOnly));
		assertEquals(StreamResumeAction.START_STREAMING_AND_LOGGING, StreamResumeAction.plan(true, true, idle));
		assertEquals(StreamResumeAction.NONE, StreamResumeAction.plan(true, false, streaming));
		assertEquals(StreamResumeAction.START_STREAMING, StreamResumeAction.plan(true, true, (DeviceStatus) null));
	}
}
