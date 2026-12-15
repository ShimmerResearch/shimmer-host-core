package com.shimmerresearch.hostcore.logandstream;

import com.shimmerresearch.hostcore.Event;

/**
 * What the firmware's data-rate test measured: so far, in a
 * {@link Event.Type#DATA_RATE_PROGRESS} event, or in the end, in the one
 * {@link Event.Type#DATA_RATE_RESULT}. See {@link LogAndStreamProtocol#startDataRateTest}.
 */
public final class DataRate {

	/** Bytes received from the device's start ACK to the end of the test, whole packets or not. */
	public final long bytes;
	/** Over how long, in milliseconds on the monotonic clock. */
	public final long elapsedMs;
	/** Kibibytes per second (bytes / 1024 per second); 0 over no time. */
	public final double kibPerSecond;
	/** Whole test packets among those bytes. */
	public final long packets;
	/** Packets missing between them, by their counters. */
	public final long missingPackets;
	/** Bytes not in a whole test packet: a lost byte makes the rest of its packet unusable. */
	public final long droppedBytes;
	/**
	 * In a result, whether the test measured for its whole duration and the device then stopped;
	 * if not, the event's message says why. Always false in progress.
	 */
	public final boolean complete;

	/** A DATA_RATE_PROGRESS's or DATA_RATE_RESULT's figures; null for any other event. */
	public static DataRate of(Event event) {
		boolean dataRate = event.type == Event.Type.DATA_RATE_PROGRESS || event.type == Event.Type.DATA_RATE_RESULT;
		return dataRate ? new DataRate(event.values) : null;
	}

	/** From the event's seven values, in the C ABI's order. */
	DataRate(double[] values) {
		bytes = (long) values[0];
		elapsedMs = (long) values[1];
		kibPerSecond = values[2];
		packets = (long) values[3];
		missingPackets = (long) values[4];
		droppedBytes = (long) values[5];
		complete = values[6] != 0;
	}

	@Override
	public String toString() {
		return String.format("%d bytes in %d ms, %.2f KiB/s: %d packets, %d missing, %d bytes dropped%s", bytes,
				elapsedMs, kibPerSecond, packets, missingPackets, droppedBytes, complete ? "" : " (incomplete)");
	}
}
