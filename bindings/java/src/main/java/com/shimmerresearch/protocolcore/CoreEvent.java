package com.shimmerresearch.protocolcore;

/** Something the protocol reports. The same events as the Java driver's ProtocolEvent. */
public final class CoreEvent {

	public enum Type {
		/** The state changed; see {@link #state}. */
		STATE_CHANGED,
		/** The handshake finished: the device is configured and ready to stream; see {@link #message}. */
		INITIALISED,
		/** One decoded data packet; see {@link #values} and {@link #packet}. */
		SAMPLE,
		/** The protocol failed, for instance a command timed out; see {@link #message}. */
		ERROR,
		/** Bytes were dropped, or something was ignored, for information; see {@link #message}. */
		DISCARDED,
		/** The host reported that the link to the device was lost; see {@link #message} for why. */
		LINK_LOST
	}

	public final Type type;
	/** STATE_CHANGED's new state; null for other events. */
	public final LogAndStreamProtocolCore.State state;
	/** The text of INITIALISED, ERROR, DISCARDED and LINK_LOST; null for others. */
	public final String message;
	/**
	 * A SAMPLE's values, one per channel in the order of
	 * {@link LogAndStreamProtocolCore#getChannels()}; null for other events.
	 */
	public final double[] values;
	/** A SAMPLE's data packet as received, without its header and checksum; null for others. */
	public final byte[] packet;

	CoreEvent(Type type, LogAndStreamProtocolCore.State state, String message, double[] values, byte[] packet) {
		this.type = type;
		this.state = state;
		this.message = message;
		this.values = values;
		this.packet = packet;
	}

	@Override
	public String toString() {
		switch (type) {
		case STATE_CHANGED:
			return type + " " + state;
		case SAMPLE:
			return type + " (" + values.length + " values)";
		default:
			return type + " " + message;
		}
	}
}
