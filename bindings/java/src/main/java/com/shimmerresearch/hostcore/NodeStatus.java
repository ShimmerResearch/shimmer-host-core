package com.shimmerresearch.hostcore;

/**
 * A NeuroLynQ node's status (C ABI 40, NODE_STATUS, from an RSP_STATUS): its status bits, its
 * battery as the ADC reads it, its charger's byte, and the free space on its card in kB, or null if
 * it sent none. The firmware fills the last four bytes with the card's free space (SR56_GQ_802154
 * main.c, GetFreeKB); a node's oldest firmware sends no such bytes.
 */
public final class NodeStatus {

	public final int status;
	public final int batteryAdc;
	public final int charger;
	/** The card's free space in kB; null if the node sent none. */
	public final Long freeKb;

	/** From NODE_STATUS's values after the frame's seven: -1 for no card space. */
	NodeStatus(double[] values) {
		this.status = (int) values[7];
		this.batteryAdc = (int) values[8];
		this.charger = (int) values[9];
		this.freeKb = values[10] < 0 ? null : Long.valueOf((long) values[10]);
	}

	/** The four values as the C ABI gives them, as doubles; -1 for no card space. */
	public double[] values() {
		return new double[] { status, batteryAdc, charger, freeKb == null ? -1 : freeKb };
	}

	@Override
	public String toString() {
		return String.format("status 0x%02X, battery ADC %d, charger 0x%02X, ", status, batteryAdc, charger)
				+ (freeKb == null ? "no card space sent" : freeKb + " kB free");
	}
}
