package com.shimmerresearch.hostcore.capture;

import com.shimmerresearch.hostcore.logandstream.LogAndStreamSession;

/**
 * A link the app connects a device over: the session's transport, and what the app shows of it.
 * {@link GattLink} is Android's BLE, {@link RecordedSensor} the recorded sensor. Nothing here knows
 * the protocol.
 */
interface CaptureLink extends LogAndStreamSession.Transport {

	/** Gives the session every byte the device sends from now on, and the link's loss. */
	void attach(LogAndStreamSession session);

	/** The link as bindings/CAPTURE.md's Link figure shows it: "BLE, MTU 247, ..." or "Recorded". */
	String describe();

	/** Ends the link; the session hears nothing more from it. */
	void close();

	/** The Bluetooth module's update channel (bindings/HOST.md); null where the link has none. */
	UpdateChannel moduleUpdate();
}
