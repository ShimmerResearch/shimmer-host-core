package com.shimmerresearch.hostcore.neurolynq;

import com.shimmerresearch.hostcore.Event;

/**
 * How a {@link SpanProtocol} request ended (C ABI 41, SPAN_RESULT): each request,
 * {@link SpanProtocol#readSettings} to {@link SpanProtocol#sync}, ends with exactly one, in the order
 * the requests were made.
 */
public final class SpanResult {

	/** What was asked, by the C ABI's fixed codes (SHIMMER_NEUROLYNQ_SPAN_REQUEST_), in their order. */
	public enum Request {
		READ_SETTINGS, WRITE_SETTINGS, SPECTRUM_SCAN,
		/** {@link SpanProtocol#send}: any radio payload. */
		SEND,
		REQUEST_DATA, REQUEST_STATUS, START_RECORDING, STOP_RECORDING, STOP_ALL, TEST_COMMAND, SYNC
	}

	/** How it ended, by the C ABI's fixed codes (SHIMMER_NEUROLYNQ_SPAN_), in their order; 0 to 7 are a {@link com.shimmerresearch.hostcore.logandstream.DockResult}'s. */
	public enum Outcome {
		COMPLETE,
		/** The Span answered BAD_CMD to the last try. */
		BAD_COMMAND,
		/** The Span answered BAD_ARG to the last try. */
		BAD_ARGUMENT,
		/** The Span answered BAD_CRC to the last try. */
		BAD_CRC,
		/** No reply to the last try within 2000 ms, or no answer from the node within 2000 ms. */
		UNANSWERED,
		/** Not used: a damaged frame ends no request. */
		DAMAGED_REPLY,
		/** A reply that does not hold what its property holds. */
		MALFORMED_REPLY,
		/** The link was lost, or the protocol failed, first. */
		UNFINISHED,
		/** Called before READY, or with an argument the Span or the nodes do not take: nothing was sent. */
		NOT_SENT,
		/** A settings write the Span acknowledged and read back otherwise. */
		NOT_APPLIED
	}

	public final Request request;
	public final Outcome outcome;
	/** What was done, or why not. */
	public final String message;

	/** A SPAN_RESULT's result; null for any other event. */
	public static SpanResult of(Event event) {
		return event.type == Event.Type.SPAN_RESULT ? new SpanResult(event.values, event.message) : null;
	}

	SpanResult(double[] values, String message) {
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
