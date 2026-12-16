package com.shimmerresearch.hostcore.logandstream;

import com.shimmerresearch.hostcore.Event;

/**
 * The event channel's status (C ABI 22), from the reply to
 * {@link LogAndStreamProtocol#readEventChannelStatus}. In every
 * {@link Event.Type#EVENT_CHANNEL_STATUS} event.
 */
public final class EventChannelStatus {

	/** The inputs the configuration enables: {@link EventRecord#INPUT_BUTTON} and {@link EventRecord#INPUT_TTL}. */
	public final int inputsEnabled;
	/** The records are streamed to this link. */
	public final boolean streaming;
	/** An event file is open. */
	public final boolean fileOpen;
	/** The event file was stopped by an error. */
	public final boolean fileError;
	/** The TTL input is armed. */
	public final boolean ttlArmed;
	/** The TTL input is switched off after a flood. */
	public final boolean ttlThrottled;
	/** Each input's state now: {@link EventRecord#INPUT_BUTTON} and {@link EventRecord#INPUT_TTL}. */
	public final int state;
	/** The link's next sequence number. */
	public final int nextSeq;
	/** The edges dropped this session. */
	public final int sessionDropped;
	/** The records the link lost. */
	public final int linkLost;
	/** A summary. */
	public final String message;

	/** An EVENT_CHANNEL_STATUS's status; null for any other event. */
	public static EventChannelStatus of(Event event) {
		return event.type == Event.Type.EVENT_CHANNEL_STATUS ? new EventChannelStatus(event.values, event.message) : null;
	}

	/** From EVENT_CHANNEL_STATUS's ten values, in the C ABI's order, and its message. */
	EventChannelStatus(double[] values, String message) {
		inputsEnabled = (int) values[0];
		streaming = values[1] != 0;
		fileOpen = values[2] != 0;
		fileError = values[3] != 0;
		ttlArmed = values[4] != 0;
		ttlThrottled = values[5] != 0;
		state = (int) values[6];
		nextSeq = (int) values[7];
		sessionDropped = (int) values[8];
		linkLost = (int) values[9];
		this.message = message;
	}

	/** Its values, as the C ABI gives them. */
	public double[] values() {
		return new double[] { inputsEnabled, streaming ? 1 : 0, fileOpen ? 1 : 0, fileError ? 1 : 0, ttlArmed ? 1 : 0,
				ttlThrottled ? 1 : 0, state, nextSeq, sessionDropped, linkLost };
	}

	@Override
	public String toString() {
		return message;
	}
}
