package com.shimmerresearch.hostcore.smartdock;

import com.shimmerresearch.hostcore.Event;

/**
 * How a {@link SmartDockProtocol} request ended (C ABI 18, SMARTDOCK_RESULT): every call but
 * {@link SmartDockProtocol#connect} ends with exactly one, in the order the calls were made.
 */
public final class SmartDockResult {

	/** What was asked, by the C ABI's fixed codes (SHIMMER_SMARTDOCK_REQUEST_), in their order. */
	public enum Request {
		READ_OCCUPANCY, READ_ACTIVE_SLOT, SELECT_SLOT, DISCONNECT_ALL_SLOTS
	}

	/** How it ended, by the C ABI's fixed codes (SHIMMER_SMARTDOCK_), in their order. */
	public enum Outcome {
		COMPLETE,
		/** The base answered E. */
		REFUSED,
		/** No answer within 1000 ms, or 10000 ms for a slot change. */
		UNANSWERED,
		/** The answer does not hold what it holds. */
		MALFORMED_REPLY,
		/** A slot change the base answered with another slot, or none. */
		OTHER_SLOT,
		/** The link was lost, or the protocol failed, first. */
		UNFINISHED
	}

	public final Request request;
	public final Outcome outcome;
	/** What was done, or why not. */
	public final String message;

	/** A SMARTDOCK_RESULT's result; null for any other event. */
	public static SmartDockResult of(Event event) {
		return event.type == Event.Type.SMARTDOCK_RESULT ? new SmartDockResult(event.values, event.message) : null;
	}

	SmartDockResult(double[] values, String message) {
		this.request = Request.values()[(int) values[0]];
		this.outcome = Outcome.values()[(int) values[1]];
		this.message = message;
	}

	public boolean isComplete() {
		return outcome == Outcome.COMPLETE;
	}

	/** The request and the outcome as the C ABI gives them, its codes as doubles. */
	public double[] values() {
		return new double[] { request.ordinal(), outcome.ordinal() };
	}

	@Override
	public String toString() {
		return request + " " + outcome + ": " + message;
	}
}
