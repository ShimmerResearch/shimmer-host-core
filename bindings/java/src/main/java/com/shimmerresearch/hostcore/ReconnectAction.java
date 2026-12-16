package com.shimmerresearch.hostcore;

import java.util.Arrays;
import java.util.Locale;

import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * What a host does next in a reconnect (C ABI 33), as {@link Reconnector} returns it: its
 * {@link #kind}, and what that kind carries. Immutable.
 */
public final class ReconnectAction {

	/** The C ABI's SHIMMER_RECONNECT_ACTION_* codes from 1, in their order. */
	public enum Kind {
		/**
		 * Start try {@link #attempt}: open a new link to the same device and run the handshake, then
		 * report it with {@link Reconnector#attemptSucceeded} or {@link Reconnector#attemptFailed}.
		 */
		START_ATTEMPT,
		/**
		 * Stop try {@link #attempt} and release what it holds (for BLE, disconnect the device, which
		 * ends a connect still pending), for {@link #reason}; report it over with
		 * {@link Reconnector#attemptFailed} once it has unwound.
		 */
		ABANDON_ATTEMPT,
		/**
		 * Try {@link #attempt} failed, {@link #timedOut} or not: the next is due in
		 * {@link #nextDelayMs}, or -1 when the reconnect gives up.
		 */
		ATTEMPT_FAILED,
		/** Try {@link #attempt}, already abandoned, connected anyway: close that link. */
		CLOSE_LATE_LINK,
		/** The reconnect is over: {@link #outcome}. */
		FINISHED
	}

	/** Why a try was abandoned: the C ABI's SHIMMER_RECONNECT_ABANDONED_* codes from 1. */
	public enum Reason {
		/** It overran the policy's attempt timeout. */
		TIMEOUT,
		/** The host cancelled the reconnect. */
		CANCELLED
	}

	/** How a reconnect ended: the C ABI's SHIMMER_RECONNECT_OUTCOME_* codes from 1. */
	public enum Outcome {
		CONNECTED,
		CANCELLED,
		/** Its limit on tries or on time ran out. */
		GAVE_UP
	}

	public final Kind kind;
	/** The try, from 1; 0 for {@link Kind#FINISHED}. */
	public final int attempt;
	/** {@link Kind#ABANDON_ATTEMPT} only; null otherwise. */
	public final Reason reason;
	/** {@link Kind#ATTEMPT_FAILED} only: it was abandoned for overrunning. False otherwise. */
	public final boolean timedOut;
	/** {@link Kind#ATTEMPT_FAILED} only: the wait until the next try in ms, -1 when giving up. -1 otherwise. */
	public final long nextDelayMs;
	/** {@link Kind#FINISHED} only; null otherwise. */
	public final Outcome outcome;

	ReconnectAction(Kind kind, int attempt, Reason reason, boolean timedOut, long nextDelayMs, Outcome outcome) {
		this.kind = kind;
		this.attempt = attempt;
		this.reason = reason;
		this.timedOut = timedOut;
		this.nextDelayMs = nextDelayMs;
		this.outcome = outcome;
	}

	/**
	 * From reconnector_next_action's code (not NONE) and reconnector_action_values's three values:
	 * the attempt, the detail (the reason, whether it timed out, or the outcome) and the next try's
	 * wait, -1 for none.
	 */
	static ReconnectAction of(int code, double[] values) {
		int attempt = (int) values[0];
		int detail = (int) values[1];
		switch (code) {
		case NativeLibrary.RECONNECT_ACTION_START_ATTEMPT:
			return new ReconnectAction(Kind.START_ATTEMPT, attempt, null, false, -1, null);
		case NativeLibrary.RECONNECT_ACTION_ABANDON_ATTEMPT:
			return new ReconnectAction(Kind.ABANDON_ATTEMPT, attempt, Reason.values()[detail - 1], false, -1, null);
		case NativeLibrary.RECONNECT_ACTION_ATTEMPT_FAILED:
			return new ReconnectAction(Kind.ATTEMPT_FAILED, attempt, null, detail == 1,
					values[2] < 0 ? -1 : (long) values[2], null);
		case NativeLibrary.RECONNECT_ACTION_CLOSE_LATE_LINK:
			return new ReconnectAction(Kind.CLOSE_LATE_LINK, attempt, null, false, -1, null);
		case NativeLibrary.RECONNECT_ACTION_FINISHED:
			return new ReconnectAction(Kind.FINISHED, 0, null, false, -1, Outcome.values()[detail - 1]);
		default:
			throw new IllegalStateException("unknown reconnect action " + code + " from the shimmer-host-core library");
		}
	}

	/** Start try {@code attempt}. */
	public static ReconnectAction startAttempt(int attempt) {
		return new ReconnectAction(Kind.START_ATTEMPT, attempt, null, false, -1, null);
	}

	/** Abandon try {@code attempt}, for {@code reason}. */
	public static ReconnectAction abandonAttempt(int attempt, Reason reason) {
		return new ReconnectAction(Kind.ABANDON_ATTEMPT, attempt, reason, false, -1, null);
	}

	/** Try {@code attempt} failed; the next in {@code nextDelayMs}, -1 when giving up. */
	public static ReconnectAction attemptFailed(int attempt, boolean timedOut, long nextDelayMs) {
		return new ReconnectAction(Kind.ATTEMPT_FAILED, attempt, null, timedOut, nextDelayMs, null);
	}

	/** Close try {@code attempt}'s late link. */
	public static ReconnectAction closeLateLink(int attempt) {
		return new ReconnectAction(Kind.CLOSE_LATE_LINK, attempt, null, false, -1, null);
	}

	/** The reconnect is over. */
	public static ReconnectAction finished(Outcome outcome) {
		return new ReconnectAction(Kind.FINISHED, 0, null, false, -1, outcome);
	}

	private Object[] fields() {
		return new Object[] { kind, attempt, reason, timedOut, nextDelayMs, outcome };
	}

	/** Equal when every field is. */
	@Override
	public boolean equals(Object o) {
		return o instanceof ReconnectAction && Arrays.equals(fields(), ((ReconnectAction) o).fields());
	}

	@Override
	public int hashCode() {
		return Arrays.hashCode(fields());
	}

	@Override
	public String toString() {
		switch (kind) {
		case START_ATTEMPT:
			return "start try " + attempt;
		case ABANDON_ATTEMPT:
			return "abandon try " + attempt + " (" + reason.name().toLowerCase(Locale.ROOT) + ")";
		case ATTEMPT_FAILED:
			return "try " + attempt + " failed" + (timedOut ? ", timed out" : "")
					+ (nextDelayMs < 0 ? ", giving up" : ", next in " + nextDelayMs + " ms");
		case CLOSE_LATE_LINK:
			return "close try " + attempt + "'s late link";
		default:
			return "finished, " + outcome.name().toLowerCase(Locale.ROOT).replace('_', ' ');
		}
	}
}
