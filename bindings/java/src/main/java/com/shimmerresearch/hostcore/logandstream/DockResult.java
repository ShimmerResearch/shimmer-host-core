package com.shimmerresearch.hostcore.logandstream;

import com.shimmerresearch.hostcore.Event;

/**
 * How a {@link DockProtocol} request ended (C ABI 17, DOCK_RESULT): every call but
 * {@link DockProtocol#connect} and {@link DockProtocol#startFactoryTest} ends with exactly one, in
 * the order the calls were made.
 */
public final class DockResult {

	/** What was asked, by the C ABI's fixed codes (SHIMMER_DOCK_REQUEST_), in their order. */
	public enum Request {
		READ_BATTERY, READ_REAL_TIME_CLOCK, SET_REAL_TIME_CLOCK, READ_CONFIGURATION, WRITE_CONFIGURATION,
		READ_EXPANSION_BOARD_MEMORY, WRITE_EXPANSION_BOARD_MEMORY, READ_BLUETOOTH_MODULE_VERSION,
		/** C ABI 21. */
		READ_CLOCK_SET_TIME, WRITE_EXPANSION_BOARD_ID, ENTER_BOOTLOADER,
		/** C ABI 48: the docked calibration. */
		READ_CALIBRATION_FLAGS, READ_CALIBRATION_DUMP, CLEAR_CALIBRATION_FLAG
	}

	/** How it ended, by the C ABI's fixed codes (SHIMMER_DOCK_), in their order. */
	public enum Outcome {
		COMPLETE,
		/** BAD_CMD: the device does not take that component and property. */
		BAD_COMMAND,
		/** BAD_ARG: it takes that property with another length or argument. */
		BAD_ARGUMENT,
		/** BAD_CRC: it received the request damaged; asking again may work. */
		BAD_CRC,
		/** No reply within 500 ms. */
		UNANSWERED,
		/** The reply's own CRC failed. */
		DAMAGED_REPLY,
		/** The reply does not hold what its property holds. */
		MALFORMED_REPLY,
		/** The link was lost, or the protocol failed, first. */
		UNFINISHED,
		/**
		 * C ABI 48: the calibration image in RAM changed during each of three reads (its change count
		 * moved between its pages).
		 */
		CHANGED_DURING_READ
	}

	public final Request request;
	public final Outcome outcome;
	/**
	 * What was done, or why not; for a complete {@link Request#READ_BLUETOOTH_MODULE_VERSION}, the
	 * module's own text (empty if the firmware has none).
	 */
	public final String message;

	/** A DOCK_RESULT's result; null for any other event. */
	public static DockResult of(Event event) {
		return event.type == Event.Type.DOCK_RESULT ? new DockResult(event.values, event.message) : null;
	}

	DockResult(double[] values, String message) {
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
