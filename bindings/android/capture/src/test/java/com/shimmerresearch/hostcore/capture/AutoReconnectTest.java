package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assume.assumeTrue;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Deque;
import java.util.List;
import java.util.concurrent.Executor;

import org.junit.Test;

import com.shimmerresearch.hostcore.ReconnectAction;
import com.shimmerresearch.hostcore.ReconnectPolicy;
import com.shimmerresearch.hostcore.logandstream.StreamResumeAction;

/**
 * Reconnecting automatically (bindings/CAPTURE.md, "Reconnecting automatically"), with no link and no
 * waiting: the library's policy on a clock the test moves, and tries the test ends. The policy is the
 * library's, a desktop build of it here, so the tests that run one run only when given one
 * ({@code -PnativeDir=<folder>}); otherwise they are skipped. The rules and the words need none.
 */
public class AutoReconnectTest {

	/** A clock the test moves: a timer runs when the time reaches it. */
	private static final class ManualClock implements AutoReconnect.Clock {
		long now = 5000;
		private final List<Object[]> timers = new ArrayList<Object[]>();

		@Override
		public long nowMs() {
			return now;
		}

		@Override
		public Runnable schedule(Runnable task, long afterMs) {
			final Object[] timer = { now + afterMs, task };
			timers.add(timer);
			return () -> timers.remove(timer);
		}

		/** Moves the time on by {@code ms}, running each timer as its time comes. */
		void advance(long ms) {
			long until = now + ms;
			for (;;) {
				Object[] next = null;
				for (Object[] t : timers) {
					if ((Long) t[0] <= until && (next == null || (Long) t[0] < (Long) next[0])) {
						next = t;
					}
				}
				if (next == null) {
					break;
				}
				timers.remove(next);
				now = Math.max(now, (Long) next[0]);
				((Runnable) next[1]).run();
			}
			now = until;
		}
	}

	/** The app's side, as the test plays it: each try ends as the next of {@code outcomes} says (null: it connects). */
	private static final class Host implements AutoReconnect.Host {
		final Deque<String> outcomes = new ArrayDeque<String>();
		final List<String> said = new ArrayList<String>();
		final List<Integer> tries = new ArrayList<Integer>();
		final List<String> released = new ArrayList<String>();
		String banner;
		AutoReconnect.Result result;

		@Override
		public void connect(int attempt) throws Exception {
			tries.add(attempt);
			String why = outcomes.isEmpty() ? null : outcomes.remove();
			if (why != null && !why.isEmpty()) {
				throw new Exception(why);
			}
		}

		@Override
		public void release(int attempt, boolean late) {
			released.add(attempt + (late ? " late" : ""));
		}

		@Override
		public void banner(String text) {
			banner = text;
		}

		@Override
		public void log(String line) {
			said.add(line);
		}

		@Override
		public void finished(AutoReconnect.Result r) {
			result = r;
			banner = null;
		}
	}

	/** Tries that end when the test runs them, as a connect that takes its time does. */
	private static final class Held implements Executor {
		final Deque<Runnable> tries = new ArrayDeque<Runnable>();

		@Override
		public void execute(Runnable task) {
			tries.add(task);
		}
	}

	private static final Executor AT_ONCE = Runnable::run;

	private final ManualClock clock = new ManualClock();
	private final Host host = new Host();

	private static void needsTheLibrary() {
		assumeTrue("needs -PnativeDir", System.getProperty("shimmer.nativeDir") != null);
	}

	@Test
	public void theSettingIsOnUnlessItWasTurnedOff() {
		assertTrue(AutoReconnect.settingOn(null));
		assertTrue(AutoReconnect.settingOn("on"));
		assertTrue(AutoReconnect.settingOn("something else"));
		assertFalse(AutoReconnect.settingOn("off"));
		assertEquals("off", AutoReconnect.remembered(false));
		assertEquals("on", AutoReconnect.remembered(true));
		assertEquals("Reconnect automatically if the link drops", AutoReconnect.SETTING);
	}

	@Test
	public void aCableAModuleUpdatesOwnDropACancelledReconnectAndTheSettingOffAreNotReconnected() {
		assertNull(AutoReconnect.heldReason(true, false, false, false));
		assertEquals("a cable does not go out of range, so it is not reconnected", AutoReconnect.heldReason(true, true, false, false));
		assertEquals("the Bluetooth module's update dropped the link itself, so it is not reconnected",
				AutoReconnect.heldReason(true, false, true, false));
		assertEquals("the reconnect was cancelled, so it is not reconnected", AutoReconnect.heldReason(true, false, false, true));
		assertEquals("\"Reconnect automatically if the link drops\" is off", AutoReconnect.heldReason(false, false, false, false));
	}

	@Test
	public void theFirstTryComesOneSecondAfterTheDropAndConnectingEndsIt() {
		needsTheLibrary();
		AutoReconnect r = AutoReconnect.start(ReconnectPolicy.DEFAULT, clock, AT_ONCE, "BLE", host);
		assertEquals("The link dropped. Reconnecting over BLE\u2026", host.banner);
		clock.advance(999);
		assertTrue(host.tries.isEmpty());
		assertTrue(r.running());
		clock.advance(1);
		assertEquals(Arrays.asList(1), host.tries);
		assertFalse(r.running());
		assertEquals(ReconnectAction.Outcome.CONNECTED, host.result.outcome);
		assertEquals(1, host.result.attempts);
		assertEquals(1000, host.result.elapsedMs);
		assertNull(host.result.lastError);
		assertEquals(Arrays.asList("reconnected after 1 try, 1.0 s after the drop"), host.said);
		assertTrue(host.released.isEmpty());
		// Nothing more comes of it.
		clock.advance(60_000);
		assertEquals(Arrays.asList(1), host.tries);
	}

	@Test
	public void failedTriesWaitTwoFourEightThenFifteenSecondsAndTheBannerSaysTheNextWait() {
		needsTheLibrary();
		host.outcomes.addAll(Arrays.asList("the port did not open", "refused", "refused", "refused", "refused", ""));
		AutoReconnect.start(ReconnectPolicy.DEFAULT, clock, AT_ONCE, "Classic, COM7", host);
		clock.advance(1000);
		assertEquals(Arrays.asList(1), host.tries);
		assertEquals("The link dropped. Try 1 failed; trying again in 2 s\u2026", host.banner);
		assertEquals("reconnect try 1 failed: the port did not open; next in 2 s", host.said.get(0));
		clock.advance(1999);
		assertEquals(Arrays.asList(1), host.tries);
		clock.advance(1);
		assertEquals(Arrays.asList(1, 2), host.tries);
		assertEquals("The link dropped. Try 2 failed; trying again in 4 s\u2026", host.banner);
		clock.advance(4000);
		assertEquals("The link dropped. Try 3 failed; trying again in 8 s\u2026", host.banner);
		clock.advance(8000);
		assertEquals("The link dropped. Try 4 failed; trying again in 15 s\u2026", host.banner);
		clock.advance(15_000);
		assertEquals("The link dropped. Try 5 failed; trying again in 15 s\u2026", host.banner);
		assertNull(host.result);
		clock.advance(15_000);
		assertEquals(Arrays.asList(1, 2, 3, 4, 5, 6), host.tries);
		assertEquals(ReconnectAction.Outcome.CONNECTED, host.result.outcome);
		assertEquals(6, host.result.attempts);
		assertEquals(45_000, host.result.elapsedMs);
		assertEquals("refused", host.result.lastError);
		assertEquals("reconnected after 6 tries, 45.0 s after the drop", host.said.get(host.said.size() - 1));
	}

	@Test
	public void theBannerNamesTheTryUnderWay() {
		needsTheLibrary();
		Held held = new Held();
		AutoReconnect.start(ReconnectPolicy.DEFAULT, clock, held, "BLE", host);
		clock.advance(1000);
		assertEquals("The link dropped. Reconnecting over BLE (try 1)\u2026", host.banner);
		host.outcomes.add("no answer");
		held.tries.remove().run();
		clock.advance(2000);
		assertEquals("The link dropped. Reconnecting over BLE (try 2)\u2026", host.banner);
	}

	@Test
	public void cancelBetweenTriesEndsItForGood() {
		needsTheLibrary();
		host.outcomes.add("refused");
		AutoReconnect r = AutoReconnect.start(ReconnectPolicy.DEFAULT, clock, AT_ONCE, "BLE", host);
		clock.advance(1000);
		r.cancel();
		assertFalse(r.running());
		assertEquals(ReconnectAction.Outcome.CANCELLED, host.result.outcome);
		assertEquals(1, host.result.attempts);
		assertEquals("automatic reconnect cancelled", host.said.get(host.said.size() - 1));
		clock.advance(60_000);
		assertEquals(Arrays.asList(1), host.tries);
		// Cancelled again, nothing.
		r.cancel();
		assertEquals(1, count(host.said, "automatic reconnect cancelled"));
	}

	@Test
	public void cancelDuringATryReleasesItAndTheLinkItMakesAfterThatIsClosed() {
		needsTheLibrary();
		Held held = new Held();
		AutoReconnect r = AutoReconnect.start(ReconnectPolicy.DEFAULT, clock, held, "BLE", host);
		clock.advance(1000);
		assertEquals(1, held.tries.size());
		r.cancel();
		assertEquals(Arrays.asList("1"), host.released);
		assertEquals(ReconnectAction.Outcome.CANCELLED, host.result.outcome);
		assertTrue(host.said.toString(), host.said.contains("reconnect try 1 cancelled; releasing it"));
		// The try connects all the same: what it opened is closed.
		held.tries.remove().run();
		assertEquals(Arrays.asList("1", "1 late"), host.released);
		assertTrue(host.said.toString(), host.said.contains("reconnect try 1 connected after it was given up on; closing that link"));
	}

	@Test
	public void aCancelledTryThatFailsAfterwardsSaysNothingMore() {
		needsTheLibrary();
		Held held = new Held();
		AutoReconnect r = AutoReconnect.start(ReconnectPolicy.DEFAULT, clock, held, "BLE", host);
		clock.advance(1000);
		r.cancel();
		int said = host.said.size();
		host.outcomes.add("the try was released");
		held.tries.remove().run();
		assertEquals(Arrays.asList("1"), host.released);
		assertEquals(said, host.said.size());
	}

	@Test
	public void aTryThatOverrunsThirtySecondsIsReleasedAndTheNextMadeOnceItHasUnwound() {
		needsTheLibrary();
		Held held = new Held();
		AutoReconnect.start(ReconnectPolicy.DEFAULT, clock, held, "BLE", host);
		clock.advance(1000);
		clock.advance(29_999);
		assertTrue(host.released.isEmpty());
		clock.advance(1);
		assertEquals(Arrays.asList("1"), host.released);
		assertTrue(host.said.toString(), host.said.contains("reconnect try 1 took too long; releasing it"));
		// Released, its connect fails: the next try is due.
		host.outcomes.add("released");
		held.tries.remove().run();
		assertEquals("The link dropped. Try 1 took too long; trying again in 2 s\u2026", host.banner);
		assertTrue(host.said.toString(), host.said.contains("reconnect try 1 took too long; next in 2 s"));
		clock.advance(2000);
		assertEquals(2, held.tries.size() + host.tries.size());
		held.tries.remove().run();
		assertEquals(ReconnectAction.Outcome.CONNECTED, host.result.outcome);
		assertEquals(2, host.result.attempts);
		// A try that overran gave no reason of its own.
		assertNull(host.result.lastError);
	}

	@Test
	public void aTryThatConnectsAfterItWasGivenUpOnIsClosedAndTheReconnectGoesOn() {
		needsTheLibrary();
		Held held = new Held();
		AutoReconnect r = AutoReconnect.start(ReconnectPolicy.DEFAULT, clock, held, "BLE", host);
		clock.advance(31_000);
		assertEquals(Arrays.asList("1"), host.released);
		held.tries.remove().run();
		assertEquals(Arrays.asList("1", "1 late"), host.released);
		assertTrue(r.running());
		assertNull(host.result);
	}

	@Test
	public void itGivesUpOnlyWhenThePolicysLimitsRunOutAndSaysWhyTheLastTryFailed() {
		needsTheLibrary();
		host.outcomes.addAll(Arrays.asList("refused", "the handshake did not finish"));
		AutoReconnect r = AutoReconnect.start(ReconnectPolicy.DEFAULT.withMaxAttempts(2), clock, AT_ONCE, "BLE", host);
		clock.advance(3000);
		assertFalse(r.running());
		assertEquals(ReconnectAction.Outcome.GAVE_UP, host.result.outcome);
		assertEquals("the handshake did not finish", host.result.lastError);
		assertEquals(2, host.result.attempts);
		assertEquals("reconnect try 2 failed: the handshake did not finish", host.said.get(1));
		assertEquals("ERROR automatic reconnect gave up: the handshake did not finish", host.said.get(2));
		assertEquals("The sensor did not come back. Connect again by hand.", AutoReconnect.GAVE_UP);
	}

	@Test
	public void theLogSaysWhatIsPutBackOnceReconnected() {
		AutoReconnect.Before stream = new AutoReconnect.Before(true, false, false);
		AutoReconnect.Before both = new AutoReconnect.Before(true, true, true);
		AutoReconnect.Before neither = new AutoReconnect.Before(false, false, false);
		assertEquals("restarting the stream", AutoReconnect.resumeLine(StreamResumeAction.START_STREAMING, stream));
		assertEquals("restarting the stream; the SD log went on through the drop",
				AutoReconnect.resumeLine(StreamResumeAction.START_STREAMING, both));
		assertEquals("restarting the stream and the SD log, which ended with the link",
				AutoReconnect.resumeLine(StreamResumeAction.START_STREAMING_AND_LOGGING, both));
		assertEquals("WARN the sensor reports it is still streaming, so no start was sent",
				AutoReconnect.resumeLine(StreamResumeAction.NONE, stream));
		assertNull(AutoReconnect.resumeLine(StreamResumeAction.NONE, neither));
		assertEquals("WARN the link dropped (out of range); reconnecting over BLE automatically, Cancel stops it",
				AutoReconnect.droppedLine("out of range", "BLE"));
	}

	private static int count(List<String> lines, String line) {
		int n = 0;
		for (String l : lines) {
			n += l.equals(line) ? 1 : 0;
		}
		return n;
	}
}
