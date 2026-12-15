package com.shimmerresearch.hostcore.logandstream;

/**
 * Where a stream's RealTime values come from (C ABI 32), as {@link Timeline#source} gives it: the C
 * ABI's codes from 1, in their order. Its code 0, a stream not placed yet, is no {@link Timeline} at
 * all.
 */
public enum TimelineSource {
	/**
	 * No clock read anchored the stream (none since the clock was last set, or a status saying it was
	 * never set): the first packet's arrival on the host's clock, as the Java driver's
	 * System_Timestamp_Plot.
	 */
	HOST,
	/**
	 * A Shimmer3: its clock is the counter plus an offset the firmware never sends over Bluetooth,
	 * taken from the clock read's midpoint against the arrival of the packet with the least delay in
	 * the stream's first 500 ms, its samples held until then. Half the read's round trip is the
	 * uncertainty.
	 */
	ESTIMATED,
	/**
	 * A Shimmer3R: its packet timestamp is the low 24 bits of the clock the read returned, so the
	 * stream is placed to the tick.
	 */
	EXACT
}
