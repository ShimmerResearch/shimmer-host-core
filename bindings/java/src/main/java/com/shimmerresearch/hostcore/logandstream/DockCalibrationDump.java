package com.shimmerresearch.hostcore.logandstream;

import com.shimmerresearch.hostcore.Event;

/**
 * The docked calibration (C ABI 48), from {@link DockProtocol#readCalibrationFlags} and
 * {@link DockProtocol#readCalibrationDump}: the flags, the change count and, for a dump, the image in
 * RAM. In every {@link Event.Type#CALIBRATION_DUMP} event, just before its {@link DockResult}.
 * <p>
 * While a unit is docked the card is the host's, so a calibration written over Bluetooth stays in
 * RAM, and the unit sets the flag; undocking then writes the image in RAM over the card's calibration
 * file.
 */
public final class DockCalibrationDump {

	/** The flags: bit 0 is {@link DockProtocol#CALIBRATION_RAM_NEWER}. */
	public final int flags;
	/** The count of changes to the image since the unit booted, 8 bits and wrapping. */
	public final int count;
	/**
	 * The image in RAM, a calibration dump as the card's file holds one: its two length bytes and as
	 * many as they say. Empty for the flags alone.
	 */
	public final byte[] image;
	/** The flags' bit 0: undocking will write the image in RAM over the card's calibration file. */
	public final boolean ramNewer;

	/** A CALIBRATION_DUMP's flags, count and image; null for any other event. */
	public static DockCalibrationDump of(Event event) {
		return event.type == Event.Type.CALIBRATION_DUMP ? new DockCalibrationDump(event.values, event.packet) : null;
	}

	/** From CALIBRATION_DUMP's two values and its bytes. */
	DockCalibrationDump(double[] values, byte[] image) {
		flags = (int) values[0];
		count = (int) values[1];
		this.image = image == null ? new byte[0] : image;
		ramNewer = (flags & DockProtocol.CALIBRATION_RAM_NEWER) != 0;
	}

	/** The flags and the count as the C ABI gives them. */
	public double[] values() {
		return new double[] { flags, count };
	}

	@Override
	public String toString() {
		return (ramNewer ? "the flag is set" : "the flag is clear") + " (change count " + count + ")"
				+ (image.length == 0 ? "" : ", " + image.length + " byte(s) of the image");
	}
}
