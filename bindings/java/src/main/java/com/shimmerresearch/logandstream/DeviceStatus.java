package com.shimmerresearch.logandstream;

/**
 * The device's status bytes, as the Java driver's parseStatusByte reads them: in every
 * {@link Event.Type#STATUS} event. See {@link LogAndStreamProtocol#readStatus}.
 */
public final class DeviceStatus {

	public final boolean docked;
	public final boolean sensing;
	public final boolean rtcSet;
	public final boolean sdLogging;
	public final boolean streaming;
	public final boolean sdPresent;
	public final boolean sdError;
	public final boolean redLedOn;
	/** Null when the firmware does not say: only a Shimmer3R from LogAndStream v1.00.024 does. */
	public final Boolean usbPluggedIn;

	/** From the event's nine values, in the C ABI's order. */
	DeviceStatus(double[] values) {
		docked = values[0] != 0;
		sensing = values[1] != 0;
		rtcSet = values[2] != 0;
		sdLogging = values[3] != 0;
		streaming = values[4] != 0;
		sdPresent = values[5] != 0;
		sdError = values[6] != 0;
		redLedOn = values[7] != 0;
		usbPluggedIn = values[8] < 0 ? null : values[8] != 0;
	}
}
