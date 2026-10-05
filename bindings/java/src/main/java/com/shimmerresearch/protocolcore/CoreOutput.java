package com.shimmerresearch.protocolcore;

import java.util.Collections;
import java.util.List;

/**
 * What one call produced: the bytes the host must write to the device, one entry per write, and
 * the events to deliver, both in order. As the Java driver's ProtocolOutput.
 */
public final class CoreOutput {

	private final List<byte[]> mWrites;
	private final List<CoreEvent> mEvents;

	CoreOutput(List<byte[]> writes, List<CoreEvent> events) {
		mWrites = Collections.unmodifiableList(writes);
		mEvents = Collections.unmodifiableList(events);
	}

	public List<byte[]> getWrites() {
		return mWrites;
	}

	public List<CoreEvent> getEvents() {
		return mEvents;
	}

	public boolean isEmpty() {
		return mWrites.isEmpty() && mEvents.isEmpty();
	}
}
