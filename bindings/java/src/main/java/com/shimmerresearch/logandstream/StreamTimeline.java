package com.shimmerresearch.logandstream;

/**
 * What places a stream on the time axis, and how far to trust it (C ABI 30), as
 * {@link LogAndStreamProtocol#getStreamTimeline()} gives it.
 */
public final class StreamTimeline {

	/** What places the stream. */
	public enum Source {
		/** The device is not known yet. */
		NONE,
		/** The host's clock at the first packet, with the device's time added to it. */
		HOST,
		/** The device's real-time clock as the last read gave it, taken forward by the host's time since. */
		CLOCK_ESTIMATED,
		/** As {@link #CLOCK_ESTIMATED}, aligned to the packet's own 24-bit counter (a Shimmer3R's). */
		CLOCK_ALIGNED
	}

	public final Source source;
	/** The device's clock minus the host's at the middle of the read's round trip; NaN for NONE and HOST. */
	public final double skewMs;
	/** The most the placement can be out by; NaN for NONE and HOST. */
	public final double uncertaintyMs;

	StreamTimeline(Source source, double skewMs, double uncertaintyMs) {
		this.source = source;
		this.skewMs = skewMs;
		this.uncertaintyMs = uncertaintyMs;
	}
}
