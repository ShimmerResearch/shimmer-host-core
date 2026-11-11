package com.shimmerresearch.logandstream.capture;

import java.io.IOException;

import com.shimmerresearch.logandstream.serial.SerialLink;

/**
 * A serial port as a {@link Link}: the port the operating system makes for a paired Shimmer over
 * Bluetooth Classic, or a USB serial port (a Shimmer3R's USB-C port, a Shimmer3's dock), through the
 * {@link SerialLink} the HIL uses, with a thread of its own that reads it every {@value #POLL_MS} ms.
 */
final class SerialPortLink implements Link {

	private static final long POLL_MS = 5;

	private final String port;
	private final boolean usb;
	private volatile SerialLink link;
	private Thread reader;

	/** A port: a paired Shimmer's over Bluetooth Classic, or with {@code usb} one that speaks the dock protocol. */
	SerialPortLink(String port, boolean usb) {
		this.port = port;
		this.usb = usb;
	}

	@Override
	public String description() {
		return (usb ? "USB, " : "Classic, ") + port;
	}

	@Override
	public void open(final Receiver receiver) throws IOException {
		final SerialLink opened = usb ? SerialLink.openUsb(port) : SerialLink.open(port);
		link = opened;
		reader = new Thread(() -> {
			try {
				while (link == opened) {
					byte[] bytes = opened.read();
					if (bytes.length > 0) {
						receiver.onBytes(bytes);
					} else {
						Thread.sleep(POLL_MS);
					}
				}
			} catch (IOException e) {
				// Closed by the app (link no longer this one) is not a loss.
				if (link == opened) {
					receiver.onLost(e.getMessage());
				}
			} catch (InterruptedException e) {
				// Closed by the app.
			}
		}, "SerialPortLink-" + port);
		reader.setDaemon(true);
		reader.start();
	}

	@Override
	public void write(byte[] bytes) throws IOException {
		SerialLink l = link;
		if (l == null) {
			throw new IOException(port + " is closed");
		}
		l.write(bytes);
	}

	@Override
	public void close() {
		SerialLink l = link;
		link = null;
		if (l == null) {
			return;
		}
		try {
			l.close();
		} catch (IOException e) {
			// Closing: nothing more to do with it.
		}
		if (reader != null) {
			reader.interrupt();
		}
	}
}
