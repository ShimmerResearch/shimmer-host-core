package com.shimmerresearch.hostcore.capture;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;

import com.shimmerresearch.hostcore.RecordedDevice;

/**
 * A Shimmer that answers from conformance traces (conformance/traces), for trying the app with no
 * hardware on the desk: the recorded sensor of bindings/CAPTURE.md, which is the library's
 * ({@link RecordedDevice}, C ABI 25). This is one connection to it, as the app's {@link Link}.
 * <p>
 * What it answers, and how, is the library's: each write as the first trace that recorded it
 * answered it, in turn, the last answer again after that, else as the first recorded write of its
 * kind (its opcode; a dock frame's command, length, component and property), else not at all; a
 * stream cut to whole packets, so that a STOP after all of it is acknowledged. It keeps what a device
 * keeps (bindings/HOST.md): the link's checksum mode, its memory read back as written, its clock and
 * its red LED. The app keeps one device across its connections, so what was written to it stays.
 * Its replies come in order, on one thread of the device's own.
 */
final class RecordedSensor implements Link {

	/**
	 * The traces bindings/CAPTURE.md has the recorded sensor answer from, in order: a Shimmer3R
	 * (GSR+, recorded on LogAndStream v1.01.016 and answering as v1.01.026, 51.2 Hz). The event
	 * markers and audio view's trace is first: its handshake makes the sensor that release, and it
	 * answers that view.
	 */
	static final List<String> CAPTURE_TRACES = Collections.unmodifiableList(Arrays.asList("events_and_audio_view",
			"if820_shimmer3r_v1_01_022", "shimmer3r_session", "status_read_on_demand_while_ready", "config_sampling_rate_written", "data_rate_test",
			"factory_test_leds", "factory_test_chips_pass", "factory_test_everything_fail", "clock_read_and_set",
			"bt_version_read", "red_led_toggled", "logging_started", "logging_stopped", "sd_log_config_updated",
			"calibration_written", "sd_card_browsed", "sd_card_companions", "names_view"));

	/** The trace bindings/CAPTURE.md has the recorded sensor on USB answer from. */
	static final List<String> USB_TRACES = Collections.singletonList("dock_capture_view");

	/** The names the app lists it by. */
	static final String NAME = "Shimmer3R-2F31 (recorded)";
	static final String USB_NAME = "Shimmer3R-2F31 (recorded, USB)";

	private final RecordedDevice device;
	private final RecordedDevice.Link link;
	/** The device is this link's alone, and closes with it. */
	private final boolean ownsDevice;
	private final String description;

	/**
	 * A device of its own, answering from {@code traces}, and this one connection to it.
	 *
	 * @param traces      the text of each trace, the first taking precedence where two record a write
	 * @param description the Link figure: {@code Recorded}, or {@code Recorded USB}
	 */
	RecordedSensor(List<String> traces, String description) {
		this(new RecordedDevice(traces), description, true);
	}

	/** A connection to {@code device}, which the app keeps across its connections; closing this leaves it open. */
	RecordedSensor(RecordedDevice device, String description) {
		this(device, description, false);
	}

	private RecordedSensor(RecordedDevice device, String description, boolean ownsDevice) {
		this.device = device;
		this.link = device.link();
		this.ownsDevice = ownsDevice;
		this.description = description;
	}

	/** The recorded sensor Shimmer Capture offers, from the traces in {@code tracesFolder}. */
	static RecordedSensor forCapture(File tracesFolder) throws IOException {
		return new RecordedSensor(read(tracesFolder, CAPTURE_TRACES), "Recorded");
	}

	/** The recorded sensor on USB, answering the dock protocol from {@link #USB_TRACES}. */
	static RecordedSensor forUsb(File tracesFolder) throws IOException {
		return new RecordedSensor(read(tracesFolder, USB_TRACES), "Recorded USB");
	}

	/** The device behind {@link #forCapture} ({@code usb} false) or {@link #forUsb}, for the app to keep across its connections. */
	static RecordedDevice device(File tracesFolder, boolean usb) throws IOException {
		return new RecordedDevice(read(tracesFolder, usb ? USB_TRACES : CAPTURE_TRACES));
	}

	/** The text of each named trace in {@code folder}, the conformance traces' folder. */
	static List<String> read(File folder, List<String> names) throws IOException {
		List<String> traces = new ArrayList<String>();
		for (String name : names) {
			traces.add(new String(Files.readAllBytes(find(folder, name).toPath()), StandardCharsets.UTF_8));
		}
		return traces;
	}

	/** A trace by its name, in whichever family's folder of {@code folder} holds it. */
	static File find(File folder, String name) {
		File[] families = folder.listFiles(File::isDirectory);
		for (File family : families == null ? new File[0] : families) {
			File f = new File(family, name + ".trace");
			if (f.isFile()) {
				return f;
			}
		}
		return new File(folder, name + ".trace");
	}

	/** The device this is a connection to: its test hooks, and its state. */
	RecordedDevice device() {
		return device;
	}

	@Override
	public String description() {
		return description;
	}

	@Override
	public void open(Receiver receiver) throws IOException {
		link.open(new RecordedDevice.Receiver() {
			@Override
			public void onBytes(byte[] bytes) {
				receiver.onBytes(bytes);
			}

			@Override
			public void onLost(String reason) {
				receiver.onLost(reason);
			}
		});
	}

	@Override
	public void write(byte[] bytes) throws IOException {
		link.write(bytes);
	}

	/** Every write the host made on this connection, in order. */
	List<byte[]> writes() {
		return link.writes();
	}

	@Override
	public void close() {
		link.close();
		if (ownsDevice) {
			device.close();
		}
	}

	static String hex(byte[] bytes) {
		StringBuilder s = new StringBuilder();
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
}
