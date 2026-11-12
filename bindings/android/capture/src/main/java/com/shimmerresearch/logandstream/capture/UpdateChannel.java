package com.shimmerresearch.logandstream.capture;

import java.util.function.Consumer;
import java.util.function.IntConsumer;

/**
 * A Shimmer3R's Bluetooth module update channel over a BLE link (bindings/HOST.md, the update
 * channel): Infineon's OTA firmware upgrade service on the same connection as the serial service.
 * It only reaches the service; the library's {@code If820Update} decides what is written when.
 * <p>
 * Every operation answers through its callback, on a thread of the link's: statuses in order,
 * writes one at a time.
 */
interface UpdateChannel {

	/** How opening the channel ended. */
	interface Opened {
		/** Open, on the service for plain images, or ({@code secure}) the one for signed images. */
		void opened(boolean secure);

		/** Not open: {@code transient_} for the link's trouble, worth another try; not for a device with no such service. */
		void failed(String why, boolean transient_);
	}

	/** Finds either service, its control point and data characteristic, and subscribes to the control point. */
	void open(IntConsumer onStatus, Runnable onLost, Opened then);

	/** Writes with response to the data characteristic, or else the control point: {@code then} hears whether the module took it. */
	void write(boolean toData, byte[] bytes, Consumer<Boolean> then);

	/** Disconnects the device: the link is lost at the update's asking. */
	void drop();

	/** Connects to the same device again and opens the channel as {@link #open} did. */
	void reconnect(Opened then);

	/** Unsubscribes, and leaves the connection as it is. */
	void close();
}
