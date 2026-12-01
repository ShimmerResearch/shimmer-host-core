package com.shimmerresearch.logandstream;

import java.util.Arrays;

/**
 * When a {@link Reconnector} tries, and when it stops (C ABI 33). All times in milliseconds.
 * Immutable; {@link #DEFAULT} is the library's own. The library replaces what it cannot use: a
 * {@link #backoffFactor} below 1 or not finite, and an {@link #attemptTimeoutMs} of 0, take the
 * default's; a {@link #maxAttempts} or {@link #maxDurationMs} of 0 means no limit.
 */
public final class ReconnectPolicy {

	/**
	 * The library's default: tries at 1 s, then 2, 4, 8 and every 15 s after that, each allowed 30 s,
	 * a 5 s settle after an abandoned try, until cancelled.
	 */
	public static final ReconnectPolicy DEFAULT = new ReconnectPolicy(1000, 2000, 2.0, 15000, 30000, 5000, null, null);

	/**
	 * The wait before the first try: a device that has just dropped the link takes a moment to
	 * advertise again (BLE) or to accept a new RFCOMM link.
	 */
	public final long initialDelayMs;
	/** The wait before the second try. Each later wait is this times {@link #backoffFactor}. */
	public final long retryDelayMs;
	/** How much longer each wait is than the one before; 1 keeps them equal. */
	public final double backoffFactor;
	/** The longest wait between tries. */
	public final long maxDelayMs;
	/** How long one try may take before it is abandoned. */
	public final long attemptTimeoutMs;
	/**
	 * After abandoning a try, how long to wait for the host to report it over before the next one is
	 * due: a try that still holds the link would make the next fail.
	 */
	public final long settleMs;
	/** Stop after this many tries; null, until cancelled. */
	public final Integer maxAttempts;
	/**
	 * Stop once the next try would start later than this after the link was lost; null, no limit.
	 */
	public final Long maxDurationMs;

	/**
	 * A policy of these values. A time or a limit below 0 is refused; null limits are none.
	 *
	 * @throws IllegalArgumentException for a negative time or limit
	 */
	public ReconnectPolicy(long initialDelayMs, long retryDelayMs, double backoffFactor, long maxDelayMs,
			long attemptTimeoutMs, long settleMs, Integer maxAttempts, Long maxDurationMs) {
		notNegative("initialDelayMs", initialDelayMs);
		notNegative("retryDelayMs", retryDelayMs);
		notNegative("maxDelayMs", maxDelayMs);
		notNegative("attemptTimeoutMs", attemptTimeoutMs);
		notNegative("settleMs", settleMs);
		if (maxAttempts != null) {
			notNegative("maxAttempts", maxAttempts);
		}
		if (maxDurationMs != null) {
			notNegative("maxDurationMs", maxDurationMs);
		}
		this.initialDelayMs = initialDelayMs;
		this.retryDelayMs = retryDelayMs;
		this.backoffFactor = backoffFactor;
		this.maxDelayMs = maxDelayMs;
		this.attemptTimeoutMs = attemptTimeoutMs;
		this.settleMs = settleMs;
		this.maxAttempts = maxAttempts;
		this.maxDurationMs = maxDurationMs;
	}

	/** This policy, stopping after {@code maxAttempts} tries (null: until cancelled). */
	public ReconnectPolicy withMaxAttempts(Integer maxAttempts) {
		return new ReconnectPolicy(initialDelayMs, retryDelayMs, backoffFactor, maxDelayMs, attemptTimeoutMs, settleMs,
				maxAttempts, maxDurationMs);
	}

	/** This policy, stopping {@code maxDurationMs} after the loss (null: no limit). */
	public ReconnectPolicy withMaxDurationMs(Long maxDurationMs) {
		return new ReconnectPolicy(initialDelayMs, retryDelayMs, backoffFactor, maxDelayMs, attemptTimeoutMs, settleMs,
				maxAttempts, maxDurationMs);
	}

	/** This policy, each try allowed {@code attemptTimeoutMs}. */
	public ReconnectPolicy withAttemptTimeoutMs(long attemptTimeoutMs) {
		return new ReconnectPolicy(initialDelayMs, retryDelayMs, backoffFactor, maxDelayMs, attemptTimeoutMs, settleMs,
				maxAttempts, maxDurationMs);
	}

	private static void notNegative(String name, long value) {
		if (value < 0) {
			throw new IllegalArgumentException(name + " of " + value + " is below 0");
		}
	}

	private Object[] fields() {
		return new Object[] { initialDelayMs, retryDelayMs, backoffFactor, maxDelayMs, attemptTimeoutMs, settleMs,
				maxAttempts, maxDurationMs };
	}

	/** Equal when every field is. */
	@Override
	public boolean equals(Object o) {
		return o instanceof ReconnectPolicy && Arrays.equals(fields(), ((ReconnectPolicy) o).fields());
	}

	@Override
	public int hashCode() {
		return Arrays.hashCode(fields());
	}

	@Override
	public String toString() {
		return "first try after " + initialDelayMs + " ms, then " + retryDelayMs + " ms times " + backoffFactor
				+ " up to " + maxDelayMs + " ms; each try " + attemptTimeoutMs + " ms, settle " + settleMs + " ms; "
				+ (maxAttempts == null ? "no limit on tries" : "at most " + maxAttempts + " tries") + ", "
				+ (maxDurationMs == null ? "no limit on time" : "at most " + maxDurationMs + " ms");
	}
}
