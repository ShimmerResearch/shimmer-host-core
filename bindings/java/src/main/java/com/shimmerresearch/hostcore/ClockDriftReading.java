package com.shimmerresearch.hostcore;

import java.util.Arrays;

/** The device's clock read once, as a {@link ClockDriftMonitor} holds it (C ABI 50). Immutable. */
public final class ClockDriftReading {

	/** This host's wall clock at the middle of the read's round trip, in seconds since the Unix epoch. */
	public final double hostS;
	/** The device's clock as read, in seconds since the Unix epoch. */
	public final double deviceS;
	/** The read's round trip, in milliseconds. */
	public final double roundTripMs;
	/** This host's monotonic clock at the read, in milliseconds. */
	public final double monotonicMs;
	/** The device's clock less this host's, in seconds. */
	public final double offsetS;

	public ClockDriftReading(double hostS, double deviceS, double roundTripMs, double monotonicMs, double offsetS) {
		this.hostS = hostS;
		this.deviceS = deviceS;
		this.roundTripMs = roundTripMs;
		this.monotonicMs = monotonicMs;
		this.offsetS = offsetS;
	}

	private double[] fields() {
		return new double[] { hostS, deviceS, roundTripMs, monotonicMs, offsetS };
	}

	/** Equal when every field is. */
	@Override
	public boolean equals(Object o) {
		return o instanceof ClockDriftReading && Arrays.equals(fields(), ((ClockDriftReading) o).fields());
	}

	@Override
	public int hashCode() {
		return Arrays.hashCode(fields());
	}

	@Override
	public String toString() {
		return "host " + hostS + " s, device " + deviceS + " s, round trip " + roundTripMs + " ms, monotonic "
				+ monotonicMs + " ms, offset " + offsetS + " s";
	}
}
