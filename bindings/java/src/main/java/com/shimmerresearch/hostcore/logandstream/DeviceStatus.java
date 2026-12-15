package com.shimmerresearch.hostcore.logandstream;

import com.shimmerresearch.hostcore.Event;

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
	/**
	 * The audio recorder is recording (C ABI 22). Null when the firmware does not send the status byte
	 * that holds it, as {@link #usbPluggedIn}. Firmware that does not record audio says false, so
	 * false is the device's word only where {@link LogAndStreamProtocol#getAudio()} is true.
	 */
	public final Boolean audioRecording;
	/**
	 * The audio recorder has had a fault (C ABI 22); it stays set after logging stops, until the next
	 * session starts. Null and false as {@link #audioRecording}.
	 */
	public final Boolean audioFault;

	/** A STATUS event's status; null for any other event. */
	public static DeviceStatus of(Event event) {
		return event.type == Event.Type.STATUS ? new DeviceStatus(event.values) : null;
	}

	/** From the event's eleven values, in the C ABI's order. */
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
		audioRecording = values[9] < 0 ? null : values[9] != 0;
		audioFault = values[10] < 0 ? null : values[10] != 0;
	}
}
