package com.shimmerresearch.hostcore.neurolynq;

import com.shimmerresearch.hostcore.Event;

/**
 * A radio frame addressed to a NeuroLynQ Span, as it received it (C ABI 41): NODE_DATA's,
 * NODE_STATUS's and RADIO_FRAME's first seven values and their bytes. The Span sends each as an
 * RX_DATA: the two addresses, the radio payload (its AM id first) and the RSSI byte (SR9_SPAN
 * main.c).
 */
public final class RadioFrame {

	public final int destination;
	public final int source;
	/** The radio payload's first byte: what it is (GET_DATA 0x9A to UART_COMMAND 0xA1). */
	public final int am;
	/** The received signal strength as the Span's radio gives it, signed. */
	public final int rssiRaw;
	/** The same in dBm: the raw value less 45, as the Java Span driver reads it. */
	public final int rssiDbm;
	/** When the read that ended the frame was passed in, on each clock. */
	public final long monotonicMs;
	public final long wallMs;
	/** The radio payload after its AM id; empty if the frame held only the AM id. */
	public final byte[] payload;

	/**
	 * The frame of a NODE_DATA, NODE_STATUS or RADIO_FRAME, as the Span received it; null for any
	 * other event.
	 */
	public static RadioFrame of(Event event) {
		boolean radio = event.type == Event.Type.NODE_DATA || event.type == Event.Type.NODE_STATUS
				|| event.type == Event.Type.RADIO_FRAME;
		return radio ? new RadioFrame(event.values, event.packet) : null;
	}

	/** From a radio event's first seven values and its bytes (neurolynq_span_event_bytes). */
	RadioFrame(double[] values, byte[] payload) {
		this.destination = (int) values[0];
		this.source = (int) values[1];
		this.am = (int) values[2];
		this.rssiRaw = (int) values[3];
		this.rssiDbm = (int) values[4];
		this.monotonicMs = (long) values[5];
		this.wallMs = (long) values[6];
		this.payload = payload;
	}

	/** The seven values as the C ABI gives them, as doubles. */
	public double[] values() {
		return new double[] { destination, source, am, rssiRaw, rssiDbm, monotonicMs, wallMs };
	}

	@Override
	public String toString() {
		return String.format("AM 0x%02X from 0x%04X to 0x%04X, %d dBm, %d byte(s)", am, source, destination, rssiDbm,
				payload.length);
	}
}
