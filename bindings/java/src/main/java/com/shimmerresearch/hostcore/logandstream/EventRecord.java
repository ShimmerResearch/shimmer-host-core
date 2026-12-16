package com.shimmerresearch.hostcore.logandstream;

import com.shimmerresearch.hostcore.Event;

/**
 * One record of the event channel (C ABI 22): the user button's or the TTL input's edge, with its own
 * RTC time, as the device sends it to a link that has opted in
 * ({@link LogAndStreamProtocol#setEventStream}). In every {@link Event.Type#EVENT_RECORD} event. A
 * record can come after packets sampled later than its edge: order by {@link #ticks}.
 */
public final class EventRecord {

	/** {@link #kind}: an input changed. */
	public static final int EDGE = 1;
	/** Each input's state at the opt-in. */
	public static final int INITIAL_STATE = 2;
	/** Nothing was recorded for 60 s. */
	public static final int HEARTBEAT = 3;
	/** Edges were lost just before this point. */
	public static final int OVERFLOW = 4;

	/** {@link #flags}: the time was latched by hardware (TTL edges). */
	public static final int FLAG_HW_CAPTURE = 0x01;
	/** An edge the debounce first took for bounce, put back at its own time. */
	public static final int FLAG_SYNTHESIZED = 0x02;
	/** A TTL capture read late. */
	public static final int FLAG_LATE = 0x04;
	/** The last record of a file. */
	public static final int FLAG_FINAL = 0x80;

	/** {@link #channel}: the user button. */
	public static final int CHANNEL_BUTTON = 0;
	/** The TTL input. */
	public static final int CHANNEL_TTL = 1;
	/** A record that describes no one input: an initial state, a heartbeat. */
	public static final int CHANNEL_NONE = 255;

	/** {@link #state}'s bits: the button is held. */
	public static final int INPUT_BUTTON = 0x01;
	/** The TTL input is high. */
	public static final int INPUT_TTL = 0x02;

	/** The record's type: {@link #EDGE} and the others. */
	public final int kind;
	/** {@link #FLAG_HW_CAPTURE} and the other bits. */
	public final int flags;
	/** Its sequence number, the link's own, from 0 at the opt-in: a gap is records the link lost. */
	public final int seq;
	/** Its RTC time, in ticks of 1/32768 s. */
	public final long ticks;
	/** {@link #CHANNEL_BUTTON}, {@link #CHANNEL_TTL} or {@link #CHANNEL_NONE}. */
	public final int channel;
	/** Every input's state after it: {@link #INPUT_BUTTON} and {@link #INPUT_TTL}. */
	public final int state;
	/** The edges dropped since the opt-in. */
	public final int dropped;
	/** What it says ("Button pressed", "TTL low", "Initial state"). */
	public final String message;

	/** An EVENT_RECORD's record; null for any other event. */
	public static EventRecord of(Event event) {
		return event.type == Event.Type.EVENT_RECORD ? new EventRecord(event.values, event.message) : null;
	}

	/** From EVENT_RECORD's seven values, in the C ABI's order, and its message. */
	EventRecord(double[] values, String message) {
		kind = (int) values[0];
		flags = (int) values[1];
		seq = (int) values[2];
		ticks = (long) values[3];
		channel = (int) values[4];
		state = (int) values[5];
		dropped = (int) values[6];
		this.message = message;
	}

	/** Its values, as the C ABI gives them. */
	public double[] values() {
		return new double[] { kind, flags, seq, ticks, channel, state, dropped };
	}

	@Override
	public String toString() {
		return message;
	}
}
