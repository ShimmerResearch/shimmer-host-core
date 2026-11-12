package com.shimmerresearch.logandstream.capture;

import java.io.IOException;

/**
 * A link to one device that moves bytes and nothing else: a serial port, or the recorded sensor.
 * The device's protocol is the library's, run by the binding's LogAndStreamSession.
 */
interface Link {

	/** What the link hands on: the bytes received, in order, and its loss. */
	interface Receiver {
		void onBytes(byte[] bytes);

		/** The link was lost (not closed by the app); called once. */
		void onLost(String reason);
	}

	/** The Link figure: {@code Classic, COM7} or {@code Recorded}. */
	String description();

	/** Opens the link; from then on, what arrives goes to {@code receiver}. */
	void open(Receiver receiver) throws IOException;

	/** Sends one write, without waiting for a response. */
	void write(byte[] bytes) throws IOException;

	/** Closes the link; nothing reaches the receiver afterwards. Closing again does nothing. */
	void close();
}
