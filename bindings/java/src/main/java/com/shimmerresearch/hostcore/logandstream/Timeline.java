package com.shimmerresearch.hostcore.logandstream;

import java.util.Arrays;
import java.util.Locale;

/**
 * How a stream's RealTime values were placed on the device's clock (C ABI 32), as
 * {@link LogAndStreamProtocol#getTimeline()} gives it; see
 * {@link LogAndStreamProtocol#setSensorClockTime}. Immutable.
 */
public final class Timeline {

	/** What anchored the stream. */
	public final TimelineSource source;
	/** The stream's first sample, in ms since 1970 on the device's clock. */
	public final double firstSampleMs;
	/**
	 * How far {@link #firstSampleMs} may be off, in ms: 0 for {@link TimelineSource#EXACT}, half the
	 * clock read's round trip for {@link TimelineSource#ESTIMATED}, and NaN for
	 * {@link TimelineSource#HOST}.
	 */
	public final double uncertaintyMs;
	/** The counter's wraps that a gap in the stream hid and the host's clock showed, added back. */
	public final long recoveredWraps;
	/**
	 * {@link TimelineSource#EXACT} only: how far the estimate of the first packet's clock was from the
	 * value another wrap of the counter would have given, in ms (the anchor holds while it is above
	 * 0); NaN otherwise.
	 */
	public final double wrapMarginMs;
	/**
	 * The device's clock minus the host's, in ms, from the clock read that anchored the stream: the
	 * value read against the host's clock at the read's midpoint, give or take half its round trip.
	 * Above 0 when the device is ahead; NaN for {@link TimelineSource#HOST} (C ABI 37).
	 */
	public final double skewMs;

	Timeline(TimelineSource source, double firstSampleMs, double uncertaintyMs, long recoveredWraps,
			double wrapMarginMs, double skewMs) {
		this.source = source;
		this.firstSampleMs = firstSampleMs;
		this.uncertaintyMs = uncertaintyMs;
		this.recoveredWraps = recoveredWraps;
		this.wrapMarginMs = wrapMarginMs;
		this.skewMs = skewMs;
	}

	/**
	 * From timeline_values's six values: the source (0 not placed yet, then 1 to 3 in
	 * {@link TimelineSource}'s order), the first sample's time, the uncertainty, the wraps added back,
	 * the wrap margin and the skew. Null for source 0.
	 */
	static Timeline of(double[] values) {
		int code = (int) values[0];
		return code == 0 ? null
				: new Timeline(TimelineSource.values()[code - 1], values[1], values[2], (long) values[3], values[4],
						values[5]);
	}

	/** The six values as the C ABI gives them; for none, those of a stream not placed yet. */
	static double[] values(Timeline timeline) {
		return timeline == null ? new double[] { 0, Double.NaN, Double.NaN, 0, Double.NaN, Double.NaN }
				: new double[] { timeline.source.ordinal() + 1, timeline.firstSampleMs, timeline.uncertaintyMs,
						timeline.recoveredWraps, timeline.wrapMarginMs, timeline.skewMs };
	}

	/** Equal when every field is, a NaN equal to a NaN. */
	@Override
	public boolean equals(Object o) {
		return o instanceof Timeline && Arrays.equals(values(this), values((Timeline) o));
	}

	@Override
	public int hashCode() {
		return Arrays.hashCode(values(this));
	}

	@Override
	public String toString() {
		StringBuilder sb = new StringBuilder();
		sb.append(source.name().toLowerCase(Locale.ROOT)).append(", first sample at ").append(firstSampleMs)
				.append(" ms");
		if (!Double.isNaN(uncertaintyMs)) {
			sb.append(" +/- ").append(uncertaintyMs).append(" ms");
		}
		if (recoveredWraps != 0) {
			sb.append(", ").append(recoveredWraps).append(recoveredWraps == 1 ? " wrap" : " wraps").append(" added back");
		}
		if (!Double.isNaN(wrapMarginMs)) {
			sb.append(", wrap margin ").append(wrapMarginMs).append(" ms");
		}
		if (!Double.isNaN(skewMs)) {
			sb.append(", device clock ").append(skewMs).append(" ms from the host's");
		}
		return sb.toString();
	}
}
