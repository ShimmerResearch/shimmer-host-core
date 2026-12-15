package com.shimmerresearch.hostcore;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import org.junit.Test;

import com.sun.jna.ptr.IntByReference;

/**
 * Reconnecting after a lost link (C ABI 33): {@link Reconnector}, its {@link ReconnectPolicy} and
 * {@link ReconnectAction}s, and {@link Reconnector#planStreamResume}. The traces replay the same
 * through {@link TraceReplayTest}; these check the binding's own types and arguments.
 */
public class ReconnectorTest {

	private static List<ReconnectAction> list(ReconnectAction... actions) {
		return Arrays.asList(actions);
	}

	private static final List<ReconnectAction> NOTHING = Collections.emptyList();

	/**
	 * The default policy is the library's: tries at 1 s, then 2, 4, 8 and every 15 s after, each
	 * allowed 30 s; the constructor without a policy and the one with {@link ReconnectPolicy#DEFAULT}
	 * schedule the same tries.
	 */
	@Test
	public void theDefaultPolicyTriesAtOneTwoFourEightThenEveryFifteenSeconds() {
		ReconnectPolicy d = ReconnectPolicy.DEFAULT;
		assertEquals(1000, d.initialDelayMs);
		assertEquals(2000, d.retryDelayMs);
		assertEquals(2.0, d.backoffFactor, 0);
		assertEquals(15000, d.maxDelayMs);
		assertEquals(30000, d.attemptTimeoutMs);
		assertEquals(5000, d.settleMs);
		assertNull(d.maxAttempts);
		assertNull(d.maxDurationMs);
		long[] waits = { 2000, 4000, 8000, 15000, 15000, 15000 };
		try (Reconnector byDefault = new Reconnector(0); Reconnector withDefault = new Reconnector(d, 0)) {
			for (Reconnector r : new Reconnector[] { byDefault, withDefault }) {
				assertEquals(1000, r.getNextDeadline());
				assertEquals(NOTHING, r.tick(999));
				assertEquals(1000, r.getNextDeadline());
				long now = 1000;
				for (int attempt = 1; attempt <= waits.length; attempt++) {
					assertEquals(list(ReconnectAction.startAttempt(attempt)), r.tick(now));
					assertEquals(now + 30000, r.getNextDeadline());
					assertEquals(list(ReconnectAction.attemptFailed(attempt, false, waits[attempt - 1])),
							r.attemptFailed(attempt, now));
					now += waits[attempt - 1];
					assertEquals(now, r.getNextDeadline());
				}
			}
		}
	}

	/**
	 * A try that overruns its timeout is abandoned; once it settles, or connects late, it has failed
	 * timed out, and a late link is closed. The next try connects, and the reconnect is over: every
	 * call after it returns nothing.
	 */
	@Test
	public void aTryThatOverrunsIsAbandonedAndItsLateLinkClosed() {
		ReconnectPolicy policy = new ReconnectPolicy(1000, 2000, 2.0, 15000, 500, 100, null, null);
		try (Reconnector r = new Reconnector(policy, 0)) {
			assertEquals(list(ReconnectAction.startAttempt(1)), r.tick(1000));
			assertEquals(1500, r.getNextDeadline());
			assertEquals(NOTHING, r.tick(1499));
			assertEquals(list(ReconnectAction.abandonAttempt(1, ReconnectAction.Reason.TIMEOUT)), r.tick(1500));
			assertEquals(1600, r.getNextDeadline());
			assertEquals(list(ReconnectAction.closeLateLink(1), ReconnectAction.attemptFailed(1, true, 2000)),
					r.attemptSucceeded(1, 1550));
			assertEquals(3550, r.getNextDeadline());
			assertEquals(list(ReconnectAction.startAttempt(2)), r.tick(3550));
			assertEquals(list(ReconnectAction.finished(ReconnectAction.Outcome.CONNECTED)), r.attemptSucceeded(2, 3600));
			assertEquals(-1, r.getNextDeadline());
			assertEquals(NOTHING, r.tick(100000));
			assertEquals(NOTHING, r.attemptFailed(2, 100000));
			assertEquals(NOTHING, r.cancel());
			assertEquals(-1, r.getNextDeadline());
		}
	}

	/** An abandoned try that never reports back has failed, timed out, once the settle has passed. */
	@Test
	public void anAbandonedTryThatNeverReportsFailsAfterTheSettle() {
		ReconnectPolicy policy = new ReconnectPolicy(1000, 2000, 2.0, 15000, 500, 100, null, null);
		try (Reconnector r = new Reconnector(policy, 0)) {
			r.tick(1000);
			r.tick(1500);
			assertEquals(list(ReconnectAction.attemptFailed(1, true, 2000)), r.tick(1600));
			assertEquals(3600, r.getNextDeadline());
			// Reported over after all: it was already counted.
			assertEquals(NOTHING, r.attemptFailed(1, 1700));
		}
	}

	/** The limits on tries and on time end the reconnect given up. */
	@Test
	public void aLimitOnTriesOrOnTimeGivesUp() {
		try (Reconnector r = new Reconnector(ReconnectPolicy.DEFAULT.withMaxAttempts(1), 0)) {
			assertEquals(list(ReconnectAction.startAttempt(1)), r.tick(1000));
			assertEquals(list(ReconnectAction.attemptFailed(1, false, -1), ReconnectAction.finished(ReconnectAction.Outcome.GAVE_UP)),
					r.attemptFailed(1, 1200));
			assertEquals(-1, r.getNextDeadline());
		}
		// 1200 ms since the loss and a 2000 ms wait would start the next past 2500 ms.
		try (Reconnector r = new Reconnector(ReconnectPolicy.DEFAULT.withMaxDurationMs(2500L), 0)) {
			r.tick(1000);
			assertEquals(list(ReconnectAction.attemptFailed(1, false, -1), ReconnectAction.finished(ReconnectAction.Outcome.GAVE_UP)),
					r.attemptFailed(1, 1200));
		}
		try (Reconnector r = new Reconnector(ReconnectPolicy.DEFAULT.withMaxDurationMs(3200L), 0)) {
			r.tick(1000);
			assertEquals(list(ReconnectAction.attemptFailed(1, false, 2000)), r.attemptFailed(1, 1200));
		}
	}

	/**
	 * Cancelling abandons the try under way and ends the reconnect cancelled; that try connecting
	 * after all is closed, once. Cancelled while waiting, no try is abandoned.
	 */
	@Test
	public void cancellingAbandonsTheTryUnderWay() {
		try (Reconnector r = new Reconnector(0)) {
			r.tick(1000);
			assertEquals(list(ReconnectAction.abandonAttempt(1, ReconnectAction.Reason.CANCELLED),
					ReconnectAction.finished(ReconnectAction.Outcome.CANCELLED)), r.cancel());
			assertEquals(-1, r.getNextDeadline());
			assertEquals(list(ReconnectAction.closeLateLink(1)), r.attemptSucceeded(1, 2000));
			assertEquals(NOTHING, r.attemptSucceeded(1, 2001));
		}
		try (Reconnector r = new Reconnector(0)) {
			assertEquals(list(ReconnectAction.finished(ReconnectAction.Outcome.CANCELLED)), r.cancel());
		}
	}

	/** Reports about a try that is not the current one change nothing. */
	@Test
	public void reportsAboutAnotherTryAreIgnored() {
		try (Reconnector r = new Reconnector(0)) {
			r.tick(1000);
			assertEquals(NOTHING, r.attemptFailed(7, 1100));
			assertEquals(NOTHING, r.attemptSucceeded(7, 1100));
			assertEquals(31000, r.getNextDeadline());
		}
	}

	/** What the policy cannot use is replaced by the library: the default's factor and timeout. */
	@Test
	public void thePolicyIsSanitizedByTheLibrary() {
		try (Reconnector r = new Reconnector(new ReconnectPolicy(1000, 2000, 0.5, 15000, 0, 5000, 0, 0L), 0)) {
			r.tick(1000);
			assertEquals(31000, r.getNextDeadline());
			assertEquals(list(ReconnectAction.attemptFailed(1, false, 2000)), r.attemptFailed(1, 1000));
			r.tick(3000);
			// The default factor of 2, not 0.5; and no limit on tries, for 0.
			assertEquals(list(ReconnectAction.attemptFailed(2, false, 4000)), r.attemptFailed(2, 3000));
		}
	}

	/** A negative time or limit, and no policy, are refused before the library sees them. */
	@Test
	public void aNegativeTimeOrLimitIsRefused() {
		long[][] cases = { { -1, 0, 0, 0, 0 }, { 0, -1, 0, 0, 0 }, { 0, 0, -1, 0, 0 }, { 0, 0, 0, -1, 0 }, { 0, 0, 0, 0, -1 } };
		for (long[] c : cases) {
			try {
				new ReconnectPolicy(c[0], c[1], 2, c[2], c[3], c[4], null, null);
				fail(Arrays.toString(c));
			} catch (IllegalArgumentException expected) {
			}
		}
		try {
			ReconnectPolicy.DEFAULT.withMaxAttempts(-1);
			fail("max attempts -1");
		} catch (IllegalArgumentException expected) {
		}
		try {
			ReconnectPolicy.DEFAULT.withMaxDurationMs(-1L);
			fail("max duration -1");
		} catch (IllegalArgumentException expected) {
		}
		try {
			new Reconnector(null, 0);
			fail("no policy");
		} catch (IllegalArgumentException expected) {
		}
		assertEquals(ReconnectPolicy.DEFAULT, new ReconnectPolicy(1000, 2000, 2.0, 15000, 30000, 5000, null, null));
		assertEquals(ReconnectPolicy.DEFAULT.hashCode(),
				new ReconnectPolicy(1000, 2000, 2.0, 15000, 30000, 5000, null, null).hashCode());
		assertFalse(ReconnectPolicy.DEFAULT.equals(ReconnectPolicy.DEFAULT.withMaxAttempts(3)));
		assertEquals(Integer.valueOf(3), ReconnectPolicy.DEFAULT.withMaxAttempts(3).maxAttempts);
		assertEquals(250, ReconnectPolicy.DEFAULT.withAttemptTimeoutMs(250).attemptTimeoutMs);
	}

	/** Each action from the C ABI's code and three values, as the binding's factories make it. */
	@Test
	public void anActionIsTheCAbisCodeAndThreeValues() {
		assertEquals(ReconnectAction.startAttempt(4), ReconnectAction.of(NativeLibrary.RECONNECT_ACTION_START_ATTEMPT,
				new double[] { 4, 0, -1 }));
		assertEquals(ReconnectAction.abandonAttempt(2, ReconnectAction.Reason.TIMEOUT),
				ReconnectAction.of(NativeLibrary.RECONNECT_ACTION_ABANDON_ATTEMPT, new double[] { 2, 1, -1 }));
		assertEquals(ReconnectAction.abandonAttempt(2, ReconnectAction.Reason.CANCELLED),
				ReconnectAction.of(NativeLibrary.RECONNECT_ACTION_ABANDON_ATTEMPT, new double[] { 2, 2, -1 }));
		assertEquals(ReconnectAction.attemptFailed(3, true, 8000),
				ReconnectAction.of(NativeLibrary.RECONNECT_ACTION_ATTEMPT_FAILED, new double[] { 3, 1, 8000 }));
		assertEquals(ReconnectAction.attemptFailed(3, false, -1),
				ReconnectAction.of(NativeLibrary.RECONNECT_ACTION_ATTEMPT_FAILED, new double[] { 3, 0, -1 }));
		assertEquals(ReconnectAction.closeLateLink(5),
				ReconnectAction.of(NativeLibrary.RECONNECT_ACTION_CLOSE_LATE_LINK, new double[] { 5, 0, -1 }));
		ReconnectAction.Outcome[] outcomes = ReconnectAction.Outcome.values();
		for (int code = 1; code <= outcomes.length; code++) {
			assertEquals(ReconnectAction.finished(outcomes[code - 1]),
					ReconnectAction.of(NativeLibrary.RECONNECT_ACTION_FINISHED, new double[] { 0, code, -1 }));
		}
		try {
			ReconnectAction.of(6, new double[] { 0, 0, -1 });
			fail("an unknown action");
		} catch (IllegalStateException expected) {
		}
		ReconnectAction failed = ReconnectAction.attemptFailed(3, true, 8000);
		assertEquals(ReconnectAction.Kind.ATTEMPT_FAILED, failed.kind);
		assertEquals(3, failed.attempt);
		assertNull(failed.reason);
		assertTrue(failed.timedOut);
		assertEquals(8000, failed.nextDelayMs);
		assertNull(failed.outcome);
		assertEquals("try 3 failed, timed out, next in 8000 ms", failed.toString());
		assertEquals("try 1 failed, giving up", ReconnectAction.attemptFailed(1, false, -1).toString());
		assertEquals("abandon try 2 (timeout)", ReconnectAction.abandonAttempt(2, ReconnectAction.Reason.TIMEOUT).toString());
		assertEquals("finished, gave up", ReconnectAction.finished(ReconnectAction.Outcome.GAVE_UP).toString());
		assertFalse(failed.equals(ReconnectAction.attemptFailed(3, false, 8000)));
		assertEquals(failed.hashCode(), ReconnectAction.attemptFailed(3, true, 8000).hashCode());
	}

	/**
	 * What to send once back, the core's table: a stream comes back as a stream, and as stream and
	 * log only when the status says the log ended too; never a second log on a guess.
	 */
	@Test
	public void theStreamComesBackAndALogOnlyWhenTheStatusSaysItEnded() {
		assertEquals(StreamResumeAction.NONE, Reconnector.planStreamResume(false, false, null, null));
		assertEquals(StreamResumeAction.NONE, Reconnector.planStreamResume(false, true, false, false));
		assertEquals(StreamResumeAction.NONE, Reconnector.planStreamResume(true, false, true, false));
		assertEquals(StreamResumeAction.NONE, Reconnector.planStreamResume(true, true, true, null));
		assertEquals(StreamResumeAction.START_STREAMING, Reconnector.planStreamResume(true, false, false, false));
		assertEquals(StreamResumeAction.START_STREAMING, Reconnector.planStreamResume(true, true, false, true));
		assertEquals(StreamResumeAction.START_STREAMING_AND_LOGGING, Reconnector.planStreamResume(true, true, false, false));
		assertEquals(StreamResumeAction.START_STREAMING, Reconnector.planStreamResume(true, true, null, null));
		assertEquals(StreamResumeAction.START_STREAMING, Reconnector.planStreamResume(true, true, false, null));
		assertEquals(StreamResumeAction.START_STREAMING_AND_LOGGING, Reconnector.planStreamResume(true, true, null, false));
		// From a STATUS event's status: docked, sensing, rtcSet, sdLogging, streaming, then the rest.
		DeviceStatus loggingOnly = new DeviceStatus(new double[] { 0, 1, 1, 1, 0, 1, 0, 0, -1, -1, -1 });
		DeviceStatus idle = new DeviceStatus(new double[] { 0, 0, 1, 0, 0, 1, 0, 0, -1, -1, -1 });
		DeviceStatus streaming = new DeviceStatus(new double[] { 0, 1, 1, 0, 1, 1, 0, 0, -1, -1, -1 });
		assertEquals(StreamResumeAction.START_STREAMING, Reconnector.planStreamResume(true, true, loggingOnly));
		assertEquals(StreamResumeAction.START_STREAMING_AND_LOGGING, Reconnector.planStreamResume(true, true, idle));
		assertEquals(StreamResumeAction.NONE, Reconnector.planStreamResume(true, false, streaming));
		assertEquals(StreamResumeAction.START_STREAMING, Reconnector.planStreamResume(true, true, (DeviceStatus) null));
	}

	/** A closed reconnector refuses every call, and closing twice is harmless. */
	@Test
	public void aClosedReconnectorRefusesEveryCall() {
		Reconnector r = new Reconnector(0);
		r.close();
		r.close();
		Runnable[] calls = { () -> r.tick(1000), () -> r.attemptSucceeded(1, 1000), () -> r.attemptFailed(1, 1000),
				() -> r.cancel(), () -> r.getNextDeadline() };
		for (Runnable call : calls) {
			try {
				call.run();
				fail("a call on a closed Reconnector");
			} catch (IllegalStateException expected) {
			}
		}
	}

	/**
	 * For a null handle the C ABI's input calls refuse the argument, the deadline is -1, there is no
	 * action and no values, and free ignores it: none of which the binding reaches.
	 */
	@Test
	public void theCAbiTakesANullHandle() {
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		assertEquals(-1, lib.shimmer_host_core_reconnector_next_deadline(null));
		assertEquals(NativeLibrary.ERROR_ARGUMENT, lib.shimmer_host_core_reconnector_tick(null, 0));
		assertEquals(NativeLibrary.ERROR_ARGUMENT, lib.shimmer_host_core_reconnector_attempt_succeeded(null, 1, 0));
		assertEquals(NativeLibrary.ERROR_ARGUMENT, lib.shimmer_host_core_reconnector_attempt_failed(null, 1, 0));
		assertEquals(NativeLibrary.ERROR_ARGUMENT, lib.shimmer_host_core_reconnector_cancel(null));
		assertEquals(NativeLibrary.RECONNECT_ACTION_NONE, lib.shimmer_host_core_reconnector_next_action(null));
		IntByReference count = new IntByReference(9);
		assertNull(lib.shimmer_host_core_reconnector_action_values(null, count));
		assertEquals(0, count.getValue());
		lib.shimmer_host_core_reconnector_free(null);
	}

	/** The binding's codes are the header's, by name. */
	@Test
	public void theCodesAreTheHeaders() throws Exception {
		String header = new String(Files.readAllBytes(new File("../../include/shimmer_host_core.h").toPath()),
				StandardCharsets.UTF_8);
		String[] names = { "RECONNECT_ACTION_NONE", "RECONNECT_ACTION_START_ATTEMPT", "RECONNECT_ACTION_ABANDON_ATTEMPT",
				"RECONNECT_ACTION_ATTEMPT_FAILED", "RECONNECT_ACTION_CLOSE_LATE_LINK", "RECONNECT_ACTION_FINISHED",
				"RECONNECT_ABANDONED_TIMEOUT", "RECONNECT_ABANDONED_CANCELLED", "RECONNECT_OUTCOME_CONNECTED",
				"RECONNECT_OUTCOME_CANCELLED", "RECONNECT_OUTCOME_GAVE_UP", "STREAM_RESUME_NONE",
				"STREAM_RESUME_START_STREAMING", "STREAM_RESUME_START_STREAMING_AND_LOGGING" };
		for (String name : names) {
			Matcher m = Pattern.compile("#define SHIMMER_" + (name.startsWith("STREAM_RESUME_") ? "LOGANDSTREAM_" : "")
					+ name + " +(\\d+)\\b").matcher(header);
			assertTrue(name, m.find());
			assertEquals(name, Integer.parseInt(m.group(1)), NativeLibrary.class.getField(name).getInt(null));
		}
		// The enums are the codes from 1 (from 0 for StreamResumeAction), in order.
		assertEquals(NativeLibrary.RECONNECT_ACTION_FINISHED, ReconnectAction.Kind.values().length);
		assertEquals(NativeLibrary.RECONNECT_ABANDONED_CANCELLED, ReconnectAction.Reason.CANCELLED.ordinal() + 1);
		assertEquals(NativeLibrary.RECONNECT_OUTCOME_GAVE_UP, ReconnectAction.Outcome.GAVE_UP.ordinal() + 1);
		assertEquals(NativeLibrary.STREAM_RESUME_START_STREAMING_AND_LOGGING,
				StreamResumeAction.START_STREAMING_AND_LOGGING.ordinal());
	}

	/** The reconnect traces are there to replay, each of the reconnect kind. */
	@Test
	public void theReconnectTracesAreThere() throws Exception {
		File dir = new File(System.getProperty("shimmer.traces", "../../conformance/traces"));
		File[] files = dir.listFiles((d, name) -> name.startsWith("reconnect_") && name.endsWith(".trace"));
		assertTrue("no reconnect traces in " + dir.getAbsolutePath(), files != null);
		assertTrue("only " + files.length + " reconnect traces", files.length >= 5);
		for (File f : files) {
			assertEquals(f.getName(), TraceReplayTest.RECONNECT_HEADER,
					Files.readAllLines(f.toPath(), StandardCharsets.UTF_8).get(0));
		}
	}
}
