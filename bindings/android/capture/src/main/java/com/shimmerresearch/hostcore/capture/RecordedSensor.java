package com.shimmerresearch.hostcore.capture;

import java.io.IOException;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.function.Consumer;
import java.util.function.IntConsumer;

import com.shimmerresearch.hostcore.RecordedDevice;
import com.shimmerresearch.hostcore.logandstream.LogAndStreamSession;

/**
 * A Shimmer that answers from conformance traces (conformance/traces), for trying the app with no
 * hardware on the desk: bindings/CAPTURE.md's recorded sensor, which is the library's
 * ({@link RecordedDevice}, C ABI 25). This is one connection to it, as the app's link.
 * <p>
 * What it answers, and how, is the library's: each write as the first trace that recorded it
 * answered it, in turn, the last answer again after that, else as the first recorded write of its
 * opcode, else not at all; a stream cut to whole packets, so that a STOP after all of it is
 * acknowledged. It keeps what a device keeps (bindings/HOST.md): the link's checksum mode, its
 * memory read back as written, its clock and its red LED. The app keeps one device across its
 * connections, so what was written to it stays. Its replies come in order, on one thread of the
 * device's own. Its update channel answers as a healthy IF820.
 */
final class RecordedSensor implements CaptureLink {

	/**
	 * The traces bindings/CAPTURE.md has the recorded sensor answer from, in order: a Shimmer3R (GSR+,
	 * 51.2 Hz). The event markers and audio view's trace is first, so it answers the handshake as
	 * LogAndStream v1.01.026, the first release with them, and that view from what it recorded. The
	 * app carries them as assets, under traces/.
	 */
	static final List<String> CAPTURE_TRACES = Collections.unmodifiableList(Arrays.asList("events_and_audio_view",
			"if820_shimmer3r_v1_01_022", "shimmer3r_session", "status_read_on_demand_while_ready",
			"config_sampling_rate_written", "data_rate_test",
			"factory_test_leds", "factory_test_chips_pass", "factory_test_everything_fail", "clock_read_and_set",
			"bt_version_read", "red_led_toggled", "logging_started", "logging_stopped", "sd_log_config_updated",
			"calibration_written", "sd_card_browsed", "sd_card_companions", "names_view"));

	/** The name the device list shows it by. */
	static final String NAME = "Shimmer3R-2F31 (recorded)";

	private final RecordedDevice mDevice;
	private final RecordedDevice.Link mLink;
	/** The device is this link's alone, and closes with it. */
	private final boolean mOwnsDevice;
	private volatile Consumer<byte[]> mOnBytes;
	private volatile Consumer<String> mOnLost;
	/** The connection has been opened, by the first attach. */
	private boolean mAttached;

	/** A device of its own, answering from {@code traces}, the first taking precedence where two record a write, and this one connection to it. */
	RecordedSensor(List<String> traces) {
		this(new RecordedDevice(traces), true);
	}

	/** A connection to {@code device}, which the app keeps across its connections; closing this leaves it open. */
	RecordedSensor(RecordedDevice device) {
		this(device, false);
	}

	private RecordedSensor(RecordedDevice device, boolean ownsDevice) {
		mDevice = device;
		mLink = device.link();
		mOwnsDevice = ownsDevice;
	}

	@Override
	public void attach(LogAndStreamSession session) {
		attach(session::onBytes, session::onLinkLost);
	}

	/** Where its replies go, and its loss: a session's, or a test's. The first opens the connection. */
	synchronized void attach(Consumer<byte[]> onBytes, Consumer<String> onLost) {
		mOnBytes = onBytes;
		mOnLost = onLost;
		if (mAttached) {
			return;
		}
		mAttached = true;
		try {
			mLink.open(new RecordedDevice.Receiver() {
				@Override
				public void onBytes(byte[] bytes) {
					Consumer<byte[]> to = mOnBytes;
					if (to != null) {
						to.accept(bytes);
					}
				}

				@Override
				public void onLost(String reason) {
					Consumer<String> to = mOnLost;
					if (to != null) {
						to.accept(reason);
					}
				}
			});
		} catch (IOException e) {
			// Closed before it was attached: its writes say so.
		}
	}

	@Override
	public String describe() {
		return "Recorded";
	}

	/** The device this is a connection to: its test hooks, and its state. */
	RecordedDevice device() {
		return mDevice;
	}

	/** Every write the session made on this connection, in order. */
	List<byte[]> writes() {
		return mLink.writes();
	}

	@Override
	public void write(byte[] bytes) throws IOException {
		mLink.write(bytes);
	}

	@Override
	public void close() {
		mOnBytes = null;
		mOnLost = null;
		mLink.close();
		if (mOwnsDevice) {
			mDevice.close();
		}
	}

	@Override
	public UpdateChannel moduleUpdate() {
		return new RecordedUpdateChannel(mLink.moduleUpdate());
	}

	/** The link drops, as a device going out of range would: the session hears it once. */
	void drop(String reason) {
		mLink.drop(reason);
	}

	static String hex(byte[] bytes) {
		StringBuilder s = new StringBuilder(bytes.length * 2);
		for (byte b : bytes) {
			s.append(String.format("%02x", b & 0xFF));
		}
		return s.toString();
	}

	static byte[] unhex(String hex) {
		byte[] bytes = new byte[hex.length() / 2];
		for (int i = 0; i < bytes.length; i++) {
			bytes[i] = (byte) Integer.parseInt(hex.substring(2 * i, 2 * i + 2), 16);
		}
		return bytes;
	}

	/** The recorded update channel, as the app's: the library's healthy IF820. */
	private static final class RecordedUpdateChannel implements UpdateChannel {
		private final RecordedDevice.UpdateChannel mChannel;

		RecordedUpdateChannel(RecordedDevice.UpdateChannel channel) {
			mChannel = channel;
		}

		@Override
		public void open(IntConsumer onStatus, Runnable onLost, Opened then) {
			mChannel.open(onStatus, () -> then.opened(false));
		}

		@Override
		public void reconnect(Opened then) {
			mChannel.reconnect(() -> then.opened(false));
		}

		@Override
		public void write(boolean toData, byte[] bytes, Consumer<Boolean> then) {
			mChannel.write(toData, bytes, () -> then.accept(true));
		}

		@Override
		public void drop() {
			mChannel.drop();
		}

		@Override
		public void close() {
			mChannel.close();
		}
	}
}
