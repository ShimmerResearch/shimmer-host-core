package com.shimmerresearch.hostcore;

/**
 * The battery, as the Java driver's ShimmerBattStatusDetails reads GET_VBATT's reply: in every
 * {@link Event.Type#BATTERY} event. See {@link com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol#readBattery}.
 */
public final class Battery {

	public final double volts;
	/** The charge in percent; -1 if the reading is not a battery's (above 4.5 V). */
	public final double percent;
	/** The charger's status byte: 0xC0 suspended, 0x40 fully charged, 0x80 charging, 0x00 bad battery. */
	public final int chargerStatus;

	/** From the event's three values, in the C ABI's order. */
	Battery(double[] values) {
		volts = values[0];
		percent = values[1];
		chargerStatus = (int) values[2];
	}

	@Override
	public String toString() {
		return String.format("%.2f V, %.1f %%, charger 0x%02X", volts, percent, chargerStatus);
	}
}
