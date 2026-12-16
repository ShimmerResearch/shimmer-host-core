package com.shimmerresearch.hostcore.neurolynq;

import com.shimmerresearch.hostcore.Event;

/**
 * A NeuroLynQ node's reading (C ABI 41, NODE_DATA, from an RSP_DATA): its GSR range (0 to 3) and
 * ADC value, and its heart rate in beats a minute, or null if it has none. The node sends the GSR
 * word little-endian, its top two bits the range, then the heart rate, 0xFF for none (SR56_GQ_802154
 * main.c).
 */
public final class NodeData {

	public final int gsrRange;
	public final int gsrAdc;
	/** Beats a minute; null if the node has none. */
	public final Integer heartRate;

	/** A NODE_DATA's reading; null for any other event. */
	public static NodeData of(Event event) {
		return event.type == Event.Type.NODE_DATA ? new NodeData(event.values) : null;
	}

	/** From NODE_DATA's values after the frame's seven: -1 for no heart rate. */
	NodeData(double[] values) {
		this.gsrRange = (int) values[7];
		this.gsrAdc = (int) values[8];
		this.heartRate = values[9] < 0 ? null : Integer.valueOf((int) values[9]);
	}

	/** The three values as the C ABI gives them, as doubles; -1 for no heart rate. */
	public double[] values() {
		return new double[] { gsrRange, gsrAdc, heartRate == null ? -1 : heartRate };
	}

	@Override
	public String toString() {
		return "GSR range " + gsrRange + ", ADC " + gsrAdc + (heartRate == null ? ", no heart rate" : ", heart rate " + heartRate);
	}
}
