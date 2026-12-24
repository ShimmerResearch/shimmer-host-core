package com.shimmerresearch.hostcore.verisense;

import com.sun.jna.Pointer;

import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * Whether to make another attempt at a Verisense's firmware update after one finishes, as the
 * shimmer-host-core library decides it: only after one worth another (its
 * {@link VerisenseDfu.Outcome#transient_}), {@link #RETRY_DELAY_MS} later, and only as many times in
 * all as given. A bootloader's refusal, or a package it cannot take, is never tried again.
 * <p>
 * Not thread-safe: one thread at a time. {@link #close()} it when done.
 */
public final class VerisenseDfuAttempts implements AutoCloseable {

	/** The attempts a host makes by default, the first included. */
	public static final int DEFAULT_ATTEMPTS = 3;
	/** How long between attempts, for the unit to finish rebooting or the link to settle. */
	public static final int RETRY_DELAY_MS = 2000;

	/** What a run of attempts is at, in the order of the C ABI's codes. */
	public enum Stage {
		/** The buttonless entry: drop the link altogether and connect again before another. */
		ENTER_DFU_MODE,
		/** The transfer: connect to the bootloader again, and it goes on from what it still holds. */
		TRANSFER
	}

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mAttempts;
	private String mStatus;

	/** {@code total} attempts at {@code stage}, the first included; at least 1. */
	public VerisenseDfuAttempts(Stage stage, int total) {
		if (total < 0) {
			throw new IllegalArgumentException(total + " attempts is not a whole positive number");
		}
		mAttempts = mLib.shimmer_host_core_verisense_dfu_attempts_new(stage.ordinal(), total);
	}

	public int getTotal() {
		return mLib.shimmer_host_core_verisense_dfu_attempts_total(attempts());
	}

	/** The attempt being made: 1 at first. */
	public int getAttempt() {
		return mLib.shimmer_host_core_verisense_dfu_attempts_attempt(attempts());
	}

	/**
	 * The attempt just made ended so: the attempt to make next, after {@link #RETRY_DELAY_MS} and saying
	 * {@link #getStatus()}; 0 for none (it was complete, cancelled, not worth another, or the last).
	 */
	public int failed(VerisenseDfu.Outcome outcome) {
		return failed(outcome.complete, outcome.cancelled, outcome.transient_);
	}

	/** As {@link #failed(VerisenseDfu.Outcome)}, from the outcome's three flags. */
	public int failed(boolean complete, boolean cancelled, boolean transient_) {
		Pointer a = attempts();
		int next = mLib.shimmer_host_core_verisense_dfu_attempts_failed(a, complete ? 1 : 0, cancelled ? 1 : 0,
				transient_ ? 1 : 0);
		Pointer status = mLib.shimmer_host_core_verisense_dfu_attempts_status(a);
		mStatus = status == null ? null : status.getString(0, "UTF-8");
		return next;
	}

	/**
	 * What a person watching is told of the attempt {@link #failed} last gave ("Reconnecting to
	 * bootloader (attempt 2 of 3)..."); null after it gave none.
	 */
	public String getStatus() {
		return mStatus;
	}

	@Override
	public void close() {
		if (mAttempts != null) {
			mLib.shimmer_host_core_verisense_dfu_attempts_free(mAttempts);
			mAttempts = null;
		}
	}

	private Pointer attempts() {
		if (mAttempts == null) {
			throw new IllegalStateException("these VerisenseDfuAttempts are closed");
		}
		return mAttempts;
	}
}
