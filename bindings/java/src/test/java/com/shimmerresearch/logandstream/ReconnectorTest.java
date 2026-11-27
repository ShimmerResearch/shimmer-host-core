package com.shimmerresearch.logandstream;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import java.util.List;

import org.junit.Test;

/** The reconnect policy through the C ABI; the traces are replayed by {@link TraceReplayTest}. */
public class ReconnectorTest {

	@Test
	public void theDefaultPolicyStartsItsFirstTryAfterOneSecond() {
		try (Reconnector r = new Reconnector(1000)) {
			assertEquals(2000, r.getNextDeadline());
			List<Reconnector.Step> steps = r.tick(2000);
			assertEquals(1, steps.size());
			assertEquals(Reconnector.Step.Kind.START, steps.get(0).kind);
			assertEquals(1, r.getAttempts());
			assertNull(r.getOutcome());
			steps = r.attemptSucceeded(1, 2100);
			assertEquals(Reconnector.Outcome.CONNECTED, steps.get(0).outcome);
			assertEquals(-1, r.getNextDeadline());
		}
	}

	@Test
	public void aFailedTrySaysHowLongUntilTheNext() {
		try (Reconnector r = new Reconnector(0)) {
			r.tick(1000);
			Reconnector.Step s = r.attemptFailed(1, 1000).get(0);
			assertEquals(Reconnector.Step.Kind.FAILED, s.kind);
			assertEquals(2000, s.nextDelayMs);
		}
	}

	@Test
	public void whatToSendOnceBack() {
		assertEquals(Reconnector.Resume.NONE, Reconnector.planStreamResume(false, false, false, false));
		assertEquals(Reconnector.Resume.NONE, Reconnector.planStreamResume(true, false, true, false));
		assertEquals(Reconnector.Resume.START_STREAMING, Reconnector.planStreamResume(true, false, false, false));
		assertEquals(Reconnector.Resume.START_STREAMING, Reconnector.planStreamResume(true, true, false, true));
		assertEquals(Reconnector.Resume.START_STREAMING_AND_LOGGING, Reconnector.planStreamResume(true, true, false, false));
		assertEquals(Reconnector.Resume.START_STREAMING, Reconnector.planStreamResume(true, true, null, null));
	}

	@Test(expected = IllegalStateException.class)
	public void aClosedReconnectorRefusesCalls() {
		Reconnector r = new Reconnector(0);
		r.close();
		r.close();
		r.tick(1);
	}

	@Test(expected = IllegalArgumentException.class)
	public void aNegativeTimeIsRefused() {
		new Reconnector(0, -1, 2000, 2.0, 15000, 30000, 5000, 0, 0);
	}

	@Test(expected = IllegalArgumentException.class)
	public void aBackoffThatIsNotANumberIsRefused() {
		new Reconnector(0, 1000, 2000, Double.NaN, 15000, 30000, 5000, 0, 0);
	}
}
