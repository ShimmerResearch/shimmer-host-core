package com.shimmerresearch.hostcore;

import java.util.ArrayList;
import java.util.List;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * One reconnect after a lost link, from the loss to its outcome, as the shimmer-host-core library
 * runs it (C ABI 33): when to try, when to abandon a try that overran, and when to give up. Made
 * when the link is lost. A host reconnects by the platform's id for the same device (BLE) or by
 * reopening the same serial port (Classic), each try a new link and a new
 * {@link com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol}.
 * <p>
 * Driven like the protocol, with no I/O and no timers of its own: the host passes its monotonic
 * time (ms) to every call, calls {@link #tick} at {@link #getNextDeadline()}, and reports how each
 * try it started ended ({@link #attemptSucceeded}, {@link #attemptFailed}); {@link #cancel} stops it.
 * Each call returns what the host does next, in order. A report about a try that is not the current
 * one is ignored, except that an abandoned try connecting anyway is answered with
 * {@link ReconnectAction.Kind#CLOSE_LATE_LINK}. Once back,
 * {@link com.shimmerresearch.hostcore.logandstream.StreamResumeAction#plan} says what to send.
 * <p>
 * Not wired into {@link com.shimmerresearch.hostcore.logandstream.LogAndStreamSession}: a session whose link is lost stays ended, and an app
 * that reconnects drives this itself. Not thread-safe: one thread at a time; {@link #close()} it
 * when done.
 */
public final class Reconnector implements AutoCloseable {

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mReconnector;

	/** A reconnect with the {@link ReconnectPolicy#DEFAULT default policy}, the link lost at {@code nowMs}. */
	public Reconnector(long nowMs) {
		mReconnector = created(mLib.shimmer_host_core_reconnector_new(nowMs));
	}

	/** A reconnect with {@code policy}, the link lost at {@code nowMs}. */
	public Reconnector(ReconnectPolicy policy, long nowMs) {
		if (policy == null) {
			throw new IllegalArgumentException("no policy: use ReconnectPolicy.DEFAULT, or the constructor without one");
		}
		mReconnector = created(mLib.shimmer_host_core_reconnector_new_with_policy(policy.initialDelayMs,
				policy.retryDelayMs, policy.backoffFactor, policy.maxDelayMs, policy.attemptTimeoutMs, policy.settleMs,
				policy.maxAttempts == null ? -1 : policy.maxAttempts.longValue(),
				policy.maxDurationMs == null ? -1 : policy.maxDurationMs.longValue(), nowMs));
	}

	/** The monotonic time has reached {@link #getNextDeadline()}: a try due starts, one that overran is abandoned. */
	public List<ReconnectAction> tick(long nowMs) {
		return actions(mLib.shimmer_host_core_reconnector_tick(reconnector(), nowMs));
	}

	/** Try {@code attempt} connected and finished its handshake. */
	public List<ReconnectAction> attemptSucceeded(int attempt, long nowMs) {
		return actions(mLib.shimmer_host_core_reconnector_attempt_succeeded(reconnector(), attempt, nowMs));
	}

	/** Try {@code attempt} failed, or, once abandoned, has unwound. */
	public List<ReconnectAction> attemptFailed(int attempt, long nowMs) {
		return actions(mLib.shimmer_host_core_reconnector_attempt_failed(reconnector(), attempt, nowMs));
	}

	/** The host stops reconnecting: a try under way is abandoned, and the reconnect ends cancelled. */
	public List<ReconnectAction> cancel() {
		return actions(mLib.shimmer_host_core_reconnector_cancel(reconnector()));
	}

	/**
	 * When to {@link #tick} next, on the monotonic clock; -1 if nothing is due (a try under way that
	 * has not overrun has its deadline; the reconnect over has none).
	 */
	public long getNextDeadline() {
		return mLib.shimmer_host_core_reconnector_next_deadline(reconnector());
	}

	@Override
	public void close() {
		if (mReconnector != null) {
			mLib.shimmer_host_core_reconnector_free(mReconnector);
			mReconnector = null;
		}
	}

	private static Pointer created(Pointer p) {
		if (p == null) {
			throw new IllegalStateException("the shimmer-host-core library made no reconnector");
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
					"the shimmer-host-core library failed internally; this Reconnector can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-host-core library refused the call (" + code + ")");
		}
		Pointer r = reconnector();
		IntByReference n = new IntByReference();
		List<ReconnectAction> actions = new ArrayList<ReconnectAction>();
		for (int kind = mLib.shimmer_host_core_reconnector_next_action(r); kind != NativeLibrary.RECONNECT_ACTION_NONE;
				kind = mLib.shimmer_host_core_reconnector_next_action(r)) {
			Pointer values = mLib.shimmer_host_core_reconnector_action_values(r, n);
			if (values == null || n.getValue() < 3) {
				throw new IllegalStateException("a reconnect action without its three values from the shimmer-host-core library");
			}
			actions.add(ReconnectAction.of(kind, values.getDoubleArray(0, 3)));
		}
		return actions;
	}
}
