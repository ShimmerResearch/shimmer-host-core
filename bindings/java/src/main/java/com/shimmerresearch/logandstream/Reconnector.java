package com.shimmerresearch.logandstream;

import java.util.ArrayList;
import java.util.List;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

/**
 * One reconnect after a lost link, from the loss to its outcome, as the shimmer-logandstream library
 * runs it (C ABI 33): when to try, when to abandon a try that overran, and when to give up. Made
 * when the link is lost. A host reconnects by the platform's id for the same device (BLE) or by
 * reopening the same serial port (Classic), each try a new link and a new
 * {@link LogAndStreamProtocol}.
 * <p>
 * Driven like the protocol, with no I/O and no timers of its own: the host passes its monotonic
 * time (ms) to every call, calls {@link #tick} at {@link #getNextDeadline()}, and reports how each
 * try it started ended ({@link #attemptSucceeded}, {@link #attemptFailed}); {@link #cancel} stops it.
 * Each call returns what the host does next, in order. A report about a try that is not the current
 * one is ignored, except that an abandoned try connecting anyway is answered with
 * {@link ReconnectAction.Kind#CLOSE_LATE_LINK}. Once back, {@link #planStreamResume} says what to
 * send.
 * <p>
 * Not wired into {@link LogAndStreamSession}: a session whose link is lost stays ended, and an app
 * that reconnects drives this itself. Not thread-safe: one thread at a time; {@link #close()} it
 * when done.
 */
public final class Reconnector implements AutoCloseable {

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mReconnector;

	/** A reconnect with the {@link ReconnectPolicy#DEFAULT default policy}, the link lost at {@code nowMs}. */
	public Reconnector(long nowMs) {
		mReconnector = created(mLib.shimmer_logandstream_reconnector_new(nowMs));
	}

	/** A reconnect with {@code policy}, the link lost at {@code nowMs}. */
	public Reconnector(ReconnectPolicy policy, long nowMs) {
		if (policy == null) {
			throw new IllegalArgumentException("no policy: use ReconnectPolicy.DEFAULT, or the constructor without one");
		}
		mReconnector = created(mLib.shimmer_logandstream_reconnector_new_with_policy(policy.initialDelayMs,
				policy.retryDelayMs, policy.backoffFactor, policy.maxDelayMs, policy.attemptTimeoutMs, policy.settleMs,
				policy.maxAttempts == null ? -1 : policy.maxAttempts.longValue(),
				policy.maxDurationMs == null ? -1 : policy.maxDurationMs.longValue(), nowMs));
	}

	/** The monotonic time has reached {@link #getNextDeadline()}: a try due starts, one that overran is abandoned. */
	public List<ReconnectAction> tick(long nowMs) {
		return actions(mLib.shimmer_logandstream_reconnector_tick(reconnector(), nowMs));
	}

	/** Try {@code attempt} connected and finished its handshake. */
	public List<ReconnectAction> attemptSucceeded(int attempt, long nowMs) {
		return actions(mLib.shimmer_logandstream_reconnector_attempt_succeeded(reconnector(), attempt, nowMs));
	}

	/** Try {@code attempt} failed, or, once abandoned, has unwound. */
	public List<ReconnectAction> attemptFailed(int attempt, long nowMs) {
		return actions(mLib.shimmer_logandstream_reconnector_attempt_failed(reconnector(), attempt, nowMs));
	}

	/** The host stops reconnecting: a try under way is abandoned, and the reconnect ends cancelled. */
	public List<ReconnectAction> cancel() {
		return actions(mLib.shimmer_logandstream_reconnector_cancel(reconnector()));
	}

	/**
	 * When to {@link #tick} next, on the monotonic clock; -1 if nothing is due (a try under way that
	 * has not overrun has its deadline; the reconnect over has none).
	 */
	public long getNextDeadline() {
		return mLib.shimmer_logandstream_reconnector_next_deadline(reconnector());
	}

	/**
	 * What to send to a Shimmer3 or Shimmer3R once reconnected, to put back what was running when the
	 * link was lost. The firmware stops the stream on a lost link and leaves an SD log running
	 * (log-and-stream-common Comms/shimmer_bt_uart.c, Sensing/shimmer_sensing.c), so a stream comes
	 * back as a stream, and as a stream and a log only when the status read once back says the log
	 * ended too. Without a status a second log is never started on a guess, and a log running on its
	 * own is left to run. A Verisense has no SD log in this sense: pass false for it.
	 *
	 * @param streamingBefore whether it was streaming to this host when the link was lost
	 * @param sdLoggingBefore whether it was logging to its SD card then
	 * @param streamingAfter whether it is streaming, as the status read once back says; null for unknown
	 * @param sdLoggingAfter whether it is logging, as that status says; null for unknown (both null: no status)
	 */
	public static StreamResumeAction planStreamResume(boolean streamingBefore, boolean sdLoggingBefore,
			Boolean streamingAfter, Boolean sdLoggingAfter) {
		int code = NativeLibrary.Holder.LIB.shimmer_logandstream_plan_stream_resume(streamingBefore ? 1 : 0,
				sdLoggingBefore ? 1 : 0, known(streamingAfter), known(sdLoggingAfter));
		if (code < 0 || code >= StreamResumeAction.values().length) {
			throw new IllegalStateException("unknown stream resume " + code + " from the shimmer-logandstream library");
		}
		return StreamResumeAction.values()[code];
	}

	/**
	 * As {@link #planStreamResume(boolean, boolean, Boolean, Boolean)}, from the
	 * {@link Event.Type#STATUS} read once back ({@link LogAndStreamProtocol#readStatus}); null for none.
	 */
	public static StreamResumeAction planStreamResume(boolean streamingBefore, boolean sdLoggingBefore,
			DeviceStatus statusAfter) {
		return statusAfter == null ? planStreamResume(streamingBefore, sdLoggingBefore, null, null)
				: planStreamResume(streamingBefore, sdLoggingBefore, statusAfter.streaming, statusAfter.sdLogging);
	}

	@Override
	public void close() {
		if (mReconnector != null) {
			mLib.shimmer_logandstream_reconnector_free(mReconnector);
			mReconnector = null;
		}
	}

	private static int known(Boolean value) {
		return value == null ? -1 : value ? 1 : 0;
	}

	private static Pointer created(Pointer p) {
		if (p == null) {
			throw new IllegalStateException("the shimmer-logandstream library made no reconnector");
		}
		return p;
	}

	private Pointer reconnector() {
		if (mReconnector == null) {
			throw new IllegalStateException("this Reconnector is closed");
		}
		return mReconnector;
	}

	private List<ReconnectAction> actions(int code) {
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException(
					"the shimmer-logandstream library failed internally; this Reconnector can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-logandstream library refused the call (" + code + ")");
		}
		Pointer r = reconnector();
		IntByReference n = new IntByReference();
		List<ReconnectAction> actions = new ArrayList<ReconnectAction>();
		for (int kind = mLib.shimmer_logandstream_reconnector_next_action(r); kind != NativeLibrary.RECONNECT_ACTION_NONE;
				kind = mLib.shimmer_logandstream_reconnector_next_action(r)) {
			Pointer values = mLib.shimmer_logandstream_reconnector_action_values(r, n);
			if (values == null || n.getValue() < 3) {
				throw new IllegalStateException("a reconnect action without its three values from the shimmer-logandstream library");
			}
			actions.add(ReconnectAction.of(kind, values.getDoubleArray(0, 3)));
		}
		return actions;
	}
}
