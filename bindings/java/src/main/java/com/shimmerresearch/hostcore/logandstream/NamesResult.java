package com.shimmerresearch.hostcore.logandstream;

import com.shimmerresearch.hostcore.Event;

/**
 * How a names read or write ended (C ABI 15): {@link LogAndStreamProtocol#readNames},
 * {@link LogAndStreamProtocol#writeNames} or {@link LogAndStreamProtocol#restoreStockNames}. In every
 * {@link Event.Type#NAMES_RESULT} event.
 */
public final class NamesResult {

	/** 0x69 for a read, 0x67 for a write. */
	public final int command;
	/** A read answered; a write read back as written. */
	public final boolean complete;
	/** Whether the record read (or read back) is one the firmware takes; null if none was read. */
	public final Boolean valid;
	public final String message;

	/** A NAMES_RESULT's result; null for any other event. */
	public static NamesResult of(Event event) {
		return event.type == Event.Type.NAMES_RESULT ? new NamesResult(event.values, event.message) : null;
	}

	/** From NAMES_RESULT's values and message. */
	NamesResult(double[] values, String message) {
		complete = values[0] != 0;
		command = (int) values[1];
		valid = values[2] < 0 ? null : Boolean.valueOf(values[2] == 1);
		this.message = message;
	}

	/** Its values, as the C ABI gives them. */
	public double[] values() {
		return new double[] { complete ? 1 : 0, command, valid == null ? -1 : valid ? 1 : 0 };
	}

	@Override
	public String toString() {
		return message;
	}
}
