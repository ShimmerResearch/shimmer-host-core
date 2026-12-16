package com.shimmerresearch.hostcore.verisense;

import com.sun.jna.Pointer;

import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * Whether a host tries a Verisense connection again, across the {@link VerisenseSession}s of its
 * attempts, as the shimmer-host-core library decides it: after a timeout, a lost link or an
 * unexpected reply during the bootstrap, as often as the retries given; never once the host itself
 * has disconnected while an attempt ran ({@link #cancel}). {@link #begin} starts a fresh round.
 * <p>
 * Not thread-safe: one thread at a time. {@link #close()} it when done.
 */
public final class VerisenseConnectRetry implements AutoCloseable {

	/** The retries a host makes by default. */
	public static final int DEFAULT_RETRIES = 2;

	/** What to do after an attempt failed. */
	public enum Decision {
		/** Not worth another, or none left. */
		GIVE_UP,
		/** Try again: {@link VerisenseConnectRetry#getRetry()} and {@link VerisenseConnectRetry#getReason()}. */
		AGAIN,
		/** The host's own disconnect came while the attempt ran: no more. */
		CANCELLED
	}

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mRetry;

	/** {@code retries} retries after the first attempt. */
	public VerisenseConnectRetry(int retries) {
		if (retries < 0) {
			throw new IllegalArgumentException(retries + " retries is not a whole positive number");
		}
		mRetry = mLib.shimmer_host_core_verisense_connect_retry_new(retries);
	}

	/** A fresh round of attempts: what came before, a cancel among it, is forgotten. */
	public void begin() {
		check(mLib.shimmer_host_core_verisense_connect_retry_begin(retry()));
	}

	/** The host disconnected: the attempt under way is the last. */
	public void cancel() {
		check(mLib.shimmer_host_core_verisense_connect_retry_cancel(retry()));
	}

	/**
	 * The attempt failed: the session's {@link VerisenseSession.Event.Kind#ERROR} cause, or null for any
	 * other failure (the link did not open, Bluetooth is off). What to do.
	 */
	public Decision failed(VerisenseSession.Cause cause) {
		int code = mLib.shimmer_host_core_verisense_connect_retry_failed(retry(), cause == null ? -1 : cause.ordinal());
		return Decision.values()[check(code)];
	}

	/** After {@link Decision#AGAIN}, the retry about to be made, from 1; 0 otherwise. */
	public int getRetry() {
		return mLib.shimmer_host_core_verisense_connect_retry_again(retry());
	}

	/**
	 * After {@link Decision#AGAIN}, why: "request-timeout", "gatt-disconnected" or
	 * "unexpected-response-property"; null otherwise.
	 */
	public String getReason() {
		Pointer p = mLib.shimmer_host_core_verisense_connect_retry_reason(retry());
		return p == null ? null : p.getString(0, "UTF-8");
	}

	@Override
	public void close() {
		if (mRetry != null) {
			mLib.shimmer_host_core_verisense_connect_retry_free(mRetry);
			mRetry = null;
		}
	}

	private Pointer retry() {
		if (mRetry == null) {
			throw new IllegalStateException("this VerisenseConnectRetry is closed");
		}
		return mRetry;
	}

	private static int check(int code) {
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException(
					"the shimmer-host-core library failed internally; this VerisenseConnectRetry can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-host-core library refused the call (" + code + ")");
		}
		return code;
	}
}
