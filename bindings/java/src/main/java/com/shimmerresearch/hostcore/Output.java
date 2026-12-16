package com.shimmerresearch.hostcore;

import java.util.Collections;
import java.util.List;

/**
 * What one call produced: the bytes the host must write to the device, one entry per write, and
 * the events to deliver, both in order.
 */
public final class Output {

	private final List<byte[]> mWrites;
	private final List<Event> mEvents;

	/** What a family's protocol produced: its writes and its events, both in order. */
	public Output(List<byte[]> writes, List<Event> events) {
		mWrites = Collections.unmodifiableList(writes);
		mEvents = Collections.unmodifiableList(events);
	}

	public List<byte[]> getWrites() {
		return mWrites;
	}

	public List<Event> getEvents() {
		return mEvents;
	}

	public boolean isEmpty() {
		return mWrites.isEmpty() && mEvents.isEmpty();
	}
}
