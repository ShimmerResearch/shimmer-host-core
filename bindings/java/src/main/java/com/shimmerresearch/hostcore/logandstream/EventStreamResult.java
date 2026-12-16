package com.shimmerresearch.hostcore.logandstream;

import com.shimmerresearch.hostcore.Event;

/**
 * How an event channel probe or opt-in ended (C ABI 22):
 * {@link LogAndStreamProtocol#probeEventChannel} or {@link LogAndStreamProtocol#setEventStream}. In
 * every {@link Event.Type#EVENT_STREAM_RESULT} event.
 */
public final class EventStreamResult {

	/** The device acknowledged it. If not, it refused it (a NACK), it was not sent, or the link was lost first. */
	public final boolean complete;
	/** What was asked: true for an opt-in, false for an opt-out or the probe. */
	public final boolean enabled;
	/** What happened. */
	public final String message;

	/** An EVENT_STREAM_RESULT's result; null for any other event. */
	public static EventStreamResult of(Event event) {
		return event.type == Event.Type.EVENT_STREAM_RESULT ? new EventStreamResult(event.values, event.message) : null;
	}

	/** From EVENT_STREAM_RESULT's two values, in the C ABI's order, and its message. */
	EventStreamResult(double[] values, String message) {
		complete = values[0] != 0;
		enabled = values[1] != 0;
		this.message = message;
	}

	/** Its values, as the C ABI gives them. */
	public double[] values() {
		return new double[] { complete ? 1 : 0, enabled ? 1 : 0 };
	}

	@Override
	public String toString() {
		return message;
	}
}
