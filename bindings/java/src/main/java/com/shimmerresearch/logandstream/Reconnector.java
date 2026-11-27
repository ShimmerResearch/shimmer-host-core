package com.shimmerresearch.logandstream;

import java.util.ArrayList;
import java.util.List;

import com.sun.jna.Pointer;

/**
 * One reconnect after a lost link, from the lost link to its outcome, as the shimmer-logandstream
 * library plans it through its C ABI (bindings/HOST.md): when to try again, when a try has run too
 * long, when to give up. Created when the link is lost ({@code nowMs}, on the monotonic clock): its
 * first try is due {@code initialDelayMs} later. The host passes its monotonic time to every call,
 * calls {@link #tick} when {@link #getNextDeadline()} is due, and acts on the steps each call returns,
 * in order. A report about a try that is not the current one is ignored, except that an abandoned try
 * connecting anyway is answered with {@link Step.Kind#CLOSE_LATE_LINK}.
 * <p>
 * No I/O and no timers of its own. The host reconnects to the device it already has (by the
 * platform's id over BLE, by the same serial port over Bluetooth Classic), so no try asks the user to
 * choose the device again. Not thread-safe: one thread at a time; {@link #close()} it when done.
 */
public final class Reconnector implements AutoCloseable {

	/** The library's default policy: tries at 1 s, then 2, 4, 8 and every 15 s after that, each allowed 30 s. */
	public static final long DEFAULT_INITIAL_DELAY_MS = 1000;
	public static final long DEFAULT_RETRY_DELAY_MS = 2000;
	public static final double DEFAULT_BACKOFF_FACTOR = 2.0;
	public static final long DEFAULT_MAX_DELAY_MS = 15000;
	public static final long DEFAULT_ATTEMPT_TIMEOUT_MS = 30000;
	public static final long DEFAULT_SETTLE_MS = 5000;

	/** How a reconnect ended. */
	public enum Outcome {
		CONNECTED, CANCELLED, GAVE_UP
	}

	/** What to send once reconnected. */
	public enum Resume {
		NONE, START_STREAMING, START_STREAMING_AND_LOGGING
	}

	/** What the host does next: {@link #kind} and what it carries. */
	public static final class Step {
		public enum Kind {
			/** Open a new link to the same device and run the handshake, then report {@link #attempt}. */
			START,
			/** Release this try ({@link #attempt}, {@link #reason}), then report it with attemptFailed. */
			ABANDON,
			/** This try failed ({@link #attempt}, {@link #timedOut}); {@link #nextDelayMs} is -1 when giving up. */
			FAILED,
			/** This try, already abandoned, connected anyway: close that link ({@link #attempt}). */
			CLOSE_LATE_LINK,
			/** The reconnect is over: {@link #outcome}. */
			FINISHED
		}

		public final Kind kind;
		public final int attempt;
		/** An ABANDON's reason: "timeout" or "cancelled"; empty for another step. */
		public final String reason;
		public final boolean timedOut;
		/** A FAILED's wait until the next try; -1 when giving up and for another step. */
		public final long nextDelayMs;
		/** A FINISHED's outcome; null for another step. */
		public final Outcome outcome;

		Step(Kind kind, int attempt, String reason, boolean timedOut, long nextDelayMs, Outcome outcome) {
			this.kind = kind;
			this.attempt = attempt;
			this.reason = reason;
			this.timedOut = timedOut;
			this.nextDelayMs = nextDelayMs;
			this.outcome = outcome;
		}
	}

	private static final int STEP_NONE = 0;
	private static final int STEP_START = 1;
	private static final int STEP_ABANDON = 2;
	private static final int STEP_FAILED = 3;
	private static final int STEP_CLOSE_LATE_LINK = 4;
	private static final int STEP_FINISHED = 5;

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mReconnect;

	/** A reconnect with the library's default policy, until cancelled. */
	public Reconnector(long nowMs) {
		this(nowMs, DEFAULT_INITIAL_DELAY_MS, DEFAULT_RETRY_DELAY_MS, DEFAULT_BACKOFF_FACTOR, DEFAULT_MAX_DELAY_MS,
				DEFAULT_ATTEMPT_TIMEOUT_MS, DEFAULT_SETTLE_MS, 0, 0);
	}

	/**
	 * A reconnect with this policy, times in milliseconds. {@code maxAttempts} and {@code maxDurationMs}
	 * (from the loss) of 0 are no limit; a backoff factor below 1, and an attempt timeout of 0, take the
	 * default's.
	 */
	public Reconnector(long nowMs, long initialDelayMs, long retryDelayMs, double backoffFactor, long maxDelayMs,
			long attemptTimeoutMs, long settleMs, int maxAttempts, long maxDurationMs) {
		if (nowMs < 0 || initialDelayMs < 0 || retryDelayMs < 0 || maxDelayMs < 0 || attemptTimeoutMs < 0 || settleMs < 0
				|| maxAttempts < 0 || maxDurationMs < 0) {
			throw new IllegalArgumentException("a time or a limit of the policy is negative");
		}
		if (Double.isNaN(backoffFactor) || Double.isInfinite(backoffFactor)) {
			throw new IllegalArgumentException("backoffFactor of " + backoffFactor + " is not a number");
		}
		mReconnect = mLib.shimmer_logandstream_reconnect_new(nowMs, initialDelayMs, retryDelayMs, backoffFactor, maxDelayMs,
				attemptTimeoutMs, settleMs, maxAttempts, maxDurationMs);
	}

	/**
	 * What to send once reconnected to put back what was running when the link was lost: the firmware
	 * stops the stream on a lost link and leaves an SD log running, so only a stream is put back (and the
	 * log with it if the log ended too). {@code nowStreaming} and {@code nowSdLogging} are the status read
	 * after the handshake; null where unknown. A Verisense has no SD log in this sense: pass false.
	 */
	public static Resume planStreamResume(boolean wasStreaming, boolean wasSdLogging, Boolean nowStreaming,
			Boolean nowSdLogging) {
		int code = NativeLibrary.Holder.LIB.shimmer_logandstream_reconnect_plan_resume(wasStreaming ? 1 : 0,
				wasSdLogging ? 1 : 0, flag(nowStreaming), flag(nowSdLogging));
		return Resume.values()[check(code)];
	}

	private static int flag(Boolean v) {
		return v == null ? -1 : v ? 1 : 0;
	}

	/** The deadline has come: starts a try that is due, abandons one that overran, or moves on from an abandoned try that never reported back. */
	public List<Step> tick(long monotonicMs) {
		return steps(mLib.shimmer_logandstream_reconnect_tick(handle(), monotonicMs));
	}

	/** Try {@code attempt} connected and its handshake is done. */
	public List<Step> attemptSucceeded(int attempt, long monotonicMs) {
		return steps(mLib.shimmer_logandstream_reconnect_attempt_succeeded(handle(), attempt, monotonicMs));
	}

	/** Try {@code attempt} failed, or an abandoned try has unwound. */
	public List<Step> attemptFailed(int attempt, long monotonicMs) {
		return steps(mLib.shimmer_logandstream_reconnect_attempt_failed(handle(), attempt, monotonicMs));
	}

	/** Stops now. A try in progress is abandoned, and the host releases it. */
	public List<Step> cancel() {
		return steps(mLib.shimmer_logandstream_reconnect_cancel(handle()));
	}

	/** When to {@link #tick}, on the monotonic clock; -1 once it has ended. */
	public long getNextDeadline() {
		return mLib.shimmer_logandstream_reconnect_next_deadline(handle());
	}

	/** Tries started so far. */
	public int getAttempts() {
		return mLib.shimmer_logandstream_reconnect_attempts(handle());
	}

	/** How it ended; null while it is active. */
	public Outcome getOutcome() {
		int o = mLib.shimmer_logandstream_reconnect_outcome(handle());
		return o < 0 ? null : Outcome.values()[o];
	}

	@Override
	public void close() {
		if (mReconnect != null) {
			mLib.shimmer_logandstream_reconnect_free(mReconnect);
			mReconnect = null;
		}
	}

	private Pointer handle() {
		if (mReconnect == null) {
			throw new IllegalStateException("this Reconnector is closed");
		}
		return mReconnect;
	}

	private List<Step> steps(int code) {
		check(code);
		Pointer r = mReconnect;
		List<Step> steps = new ArrayList<>();
		for (int kind = mLib.shimmer_logandstream_reconnect_next_step(r); kind != STEP_NONE; kind = mLib
				.shimmer_logandstream_reconnect_next_step(r)) {
			int attempt = mLib.shimmer_logandstream_reconnect_step_attempt(r);
			int stepCode = mLib.shimmer_logandstream_reconnect_step_code(r);
			switch (kind) {
			case STEP_START:
				steps.add(new Step(Step.Kind.START, attempt, "", false, -1, null));
				break;
			case STEP_ABANDON:
				steps.add(new Step(Step.Kind.ABANDON, attempt, stepCode == 0 ? "timeout" : "cancelled", false, -1, null));
				break;
			case STEP_FAILED:
				steps.add(new Step(Step.Kind.FAILED, attempt, "", stepCode == 1,
						mLib.shimmer_logandstream_reconnect_step_delay_ms(r), null));
				break;
			case STEP_CLOSE_LATE_LINK:
				steps.add(new Step(Step.Kind.CLOSE_LATE_LINK, attempt, "", false, -1, null));
				break;
			case STEP_FINISHED:
				steps.add(new Step(Step.Kind.FINISHED, 0, "", false, -1, Outcome.values()[stepCode]));
				break;
			default:
				throw new IllegalStateException("the shimmer-logandstream library gave a reconnect step this binding does not know (" + kind + ")");
			}
		}
		return steps;
	}

	private static int check(int code) {
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException(
					"the shimmer-logandstream library failed internally; this Reconnector can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-logandstream library refused the call (" + code + ")");
		}
		return code;
	}
}
