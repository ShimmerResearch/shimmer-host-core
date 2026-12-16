package com.shimmerresearch.hostcore.neurolynq;

import com.shimmerresearch.hostcore.Event;

/**
 * A NeuroLynQ node's status (C ABI 41, NODE_STATUS, from an RSP_STATUS): its status bits, its
 * battery as the ADC reads it, its charger's byte, and the KiB its sessions hold, or null if it sent
 * none. The GQ fills the last four bytes from GetFreeKB (SR56_GQ_802154 main.c), which despite its
 * name returns the used space, as a Verisense NeuroLynQ node does; a node's oldest firmware sends no
 * such bytes.
 */
public final class NodeStatus {

	public final int status;
	public final int batteryAdc;
	public final int charger;
	/** The KiB the node's sessions hold; null if the node sent none. */
	public final Long usedKib;

	/** A NODE_STATUS's status; null for any other event. */
	public static NodeStatus of(Event event) {
		return event.type == Event.Type.NODE_STATUS ? new NodeStatus(event.values) : null;
	}

	/** From NODE_STATUS's values after the frame's seven: -1 for no used space. */
	NodeStatus(double[] values) {
		this.status = (int) values[7];
		this.batteryAdc = (int) values[8];
		this.charger = (int) values[9];
		this.usedKib = values[10] < 0 ? null : Long.valueOf((long) values[10]);
	}

	/** The four values as the C ABI gives them, as doubles; -1 for no used space. */
	public double[] values() {
		return new double[] { status, batteryAdc, charger, usedKib == null ? -1 : usedKib };
	}

	@Override
	public String toString() {
		return String.format("status 0x%02X, battery ADC %d, charger 0x%02X, ", status, batteryAdc, charger)
				+ (usedKib == null ? "no used space sent" : usedKib + " KiB used");
	}
}
