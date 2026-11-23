package com.shimmerresearch.logandstream.capture;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.Executors;
import java.util.concurrent.RejectedExecutionException;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.TimeUnit;

/**
 * A Shimmer that answers from conformance traces (conformance/traces), for trying the app with no
 * hardware on the desk: the recorded sensor of bindings/CAPTURE.md.
 * <p>
 * A trace records a real device's side of a session: after each write the protocol made, the bytes
 * the device sent back, with their times. When the host writes, the sensor finds that write in the
 * traces and sends back what the device sent after it, at the pace it was sent. A write made more
 * than once is answered as the first trace that recorded it answered it each time, in turn, the last
 * answer again after that. A write it has no record of goes unanswered, as a real device would leave
 * a command it did not understand; one with the time in it (SET_RWC) is matched by its opcode.
 * <p>
 * Given the dock's trace, it is a sensor on a USB port answering the dock protocol the same way: a
 * frame recorded with another clock or configuration is answered as the recorded one of its command,
 * length, component and property (its first five bytes).
 * <p>
 * It is not a simulation: it answers what was recorded. A STOP it has no record of is answered with
 * the ACK a Shimmer3R sends under the 1-byte link CRC the recorded handshake asks for, and a stream
 * is sent cut to whole packets, so that a STOP after all of it is acknowledged too. Its replies come
 * in order, on one thread of its own.
 */
final class RecordedSensor implements Link {

	/**
	 * The traces bindings/CAPTURE.md has the recorded sensor answer from, in order: a Shimmer3R
	 * (GSR+, recorded on LogAndStream v1.01.016 and answering as v1.01.026, 51.2 Hz). The event
	 * markers and audio view's trace is first: its handshake makes the sensor that release, and it
	 * answers that view. It records the configuration read twice, as the handshake read it and as
	 * its own write left it, so from the first configuration write on, the sensor reads back
	 * configuration bytes 232 and 233 as that view set them.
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

	/** A dock frame's first byte, '$'. */
	private static final int DOCK_FRAME = 0x24;

	private static final int START_STREAMING = 0x07;
	private static final int STOP_STREAMING = 0x20;
	private static final byte ACK = (byte) 0xFF;
	private static final byte DATA_PACKET = 0x00;
	/** ACK, then the low byte of its CRC-16: the Shimmer3R's reply to a STOP under a 1-byte link CRC. */
	private static final byte[] STOP_REPLY = { ACK, (byte) 0xF4 };
	/** The least time before a reply, so that none arrives inside the write that asked for it. */
	private static final long MIN_REPLY_MS = 2;

	private static final class Reply {
		final byte[] bytes;
		/** After the write, on the trace's clock. */
		final long afterMs;

		Reply(byte[] bytes, long afterMs) {
			this.bytes = bytes;
			this.afterMs = afterMs;
		}
	}

	private static final class Exchange {
		final String write;
		final List<Reply> replies = new ArrayList<Reply>();

		Exchange(String write) {
			this.write = write;
		}
	}

	/** A start's stream, while its replies are being sent. */
	private static final class Stream {
		List<Reply> replies;
		int lead;
		int packetBytes;
		int next;
		long sent;
	}

	private final Map<String, List<Exchange>> byWrite = new HashMap<String, List<Exchange>>();
	/** By kind: a write's opcode, or a dock frame's first five bytes; see {@link #kindOf}. */
	private final Map<String, List<Exchange>> byKind = new HashMap<String, List<Exchange>>();
	private final Map<Object, Integer> answered = new HashMap<Object, Integer>();
	private final List<byte[]> writes = new ArrayList<byte[]>();
	private final ScheduledExecutorService replies;
	private Receiver receiver;
	private Stream stream;
	/** Bumped to drop every reply not yet sent. */
	private long generation;
	private boolean closed;
	private final String description;

	/**
	 * @param traces      the text of each trace, the first taking precedence where two record a write
	 * @param description the Link figure: {@code Recorded}, or {@code Recorded USB}
	 */
	RecordedSensor(List<String> traces, String description) {
		this.description = description;
		for (String trace : traces) {
			Map<String, List<Exchange>> own = new HashMap<String, List<Exchange>>();
			Map<String, List<Exchange>> ownByKind = new HashMap<String, List<Exchange>>();
			for (Exchange e : exchangesOf(trace)) {
				add(own, e.write, e);
				add(ownByKind, kindOf(unhex(e.write)), e);
			}
			for (Map.Entry<String, List<Exchange>> kv : own.entrySet()) {
				byWrite.putIfAbsent(kv.getKey(), kv.getValue());
			}
			for (Map.Entry<String, List<Exchange>> kv : ownByKind.entrySet()) {
				byKind.putIfAbsent(kv.getKey(), kv.getValue());
			}
		}
		if (!byKind.containsKey(kindOf(new byte[] { STOP_STREAMING }))) {
			Exchange stop = new Exchange("20");
			stop.replies.add(new Reply(STOP_REPLY, 10));
			byKind.put(kindOf(new byte[] { STOP_STREAMING }), new ArrayList<Exchange>(Collections.singletonList(stop)));
		}
		replies = Executors.newSingleThreadScheduledExecutor(r -> {
			Thread t = new Thread(r, "RecordedSensor");
			t.setDaemon(true);
			return t;
		});
	}

	/** The recorded sensor Shimmer Capture offers, from the traces in {@code tracesFolder}. */
	static RecordedSensor forCapture(File tracesFolder) throws IOException {
		return new RecordedSensor(read(tracesFolder, CAPTURE_TRACES), "Recorded");
	}

	/** The recorded sensor on USB, answering the dock protocol from {@link #USB_TRACES}. */
	static RecordedSensor forUsb(File tracesFolder) throws IOException {
		return new RecordedSensor(read(tracesFolder, USB_TRACES), "Recorded USB");
	}

	/** The text of each named trace in {@code folder}. */
	static List<String> read(File folder, List<String> names) throws IOException {
		List<String> traces = new ArrayList<String>();
		for (String name : names) {
			traces.add(new String(Files.readAllBytes(new File(folder, name + ".trace").toPath()), StandardCharsets.UTF_8));
		}
		return traces;
	}

	@Override
	public String description() {
		return description;
	}

	@Override
	public synchronized void open(Receiver receiver) throws IOException {
		if (closed) {
			throw new IOException("the recorded sensor is closed");
		}
		this.receiver = receiver;
	}

	@Override
	public synchronized void write(byte[] bytes) throws IOException {
		if (closed) {
			throw new IOException("the recorded sensor is closed");
		}
		writes.add(bytes.clone());
		String hex = hex(bytes);
		int opcode = bytes[0] & 0xFF;
		// A write with the time in it (SET_RWC) never matches a recording exactly: then its kind does.
		Exchange exchange = next(byWrite, hex, hex);
		if (exchange == null) {
			String kind = kindOf(bytes);
			exchange = next(byKind, kind, kind);
		}
		// A STOP ends the stream being sent, after the packet in flight, as the firmware does: a
		// packet cut short would swallow the STOP's ACK.
		byte[] tail = opcode == STOP_STREAMING ? endStream() : null;
		if (tail != null) {
			send(tail, 0, null, -1);
		}
		if (exchange == null) {
			return;
		}
		List<Reply> answer = exchange.replies;
		Stream started = null;
		if (opcode == START_STREAMING) {
			started = new Stream();
			started.lead = !answer.isEmpty() && answer.get(0).bytes.length > 0 && answer.get(0).bytes[0] == ACK ? 1 : 0;
			started.packetBytes = packetLength(answer, started.lead);
			started.replies = wholePackets(answer, started.lead, started.packetBytes);
			answer = started.replies;
			stream = started;
		}
		for (int i = 0; i < answer.size(); i++) {
			Reply reply = answer.get(i);
			send(reply.bytes, reply.afterMs + (tail != null ? 1 : 0), started, i);
		}
	}

	/** Every write the host made, in order. */
	synchronized List<byte[]> writes() {
		return new ArrayList<byte[]>(writes);
	}

	@Override
	public synchronized void close() {
		closed = true;
		generation++;
		replies.shutdownNow();
	}

	// --- Internals -----------------------------------------------------------------------------

	/** Sends {@code bytes} after {@code afterMs}; for a stream's reply, counts it as sent. */
	private void send(byte[] bytes, long afterMs, Stream of, int index) {
		final long sentIn = generation;
		try {
			replies.schedule(() -> {
				Receiver to;
				synchronized (this) {
					if (closed || generation != sentIn) {
						return;
					}
					if (of != null && stream == of) {
						of.next = index + 1;
						if (index >= of.lead) {
							of.sent += bytes.length;
						}
					}
					to = receiver;
				}
				if (to != null) {
					to.onBytes(bytes.clone());
				}
			}, Math.max(MIN_REPLY_MS, afterMs), TimeUnit.MILLISECONDS);
		} catch (RejectedExecutionException shut) {
			// Closed.
		}
	}

	/** The next of a write's recorded answers, in turn, the last again after that. */
	private <K> Exchange next(Map<K, List<Exchange>> map, K key, Object counter) {
		List<Exchange> answers = map.get(key);
		if (answers == null || answers.isEmpty()) {
			return null;
		}
		int n = answered.containsKey(counter) ? answered.get(counter) : 0;
		answered.put(counter, n + 1);
		return answers.get(Math.min(n, answers.size() - 1));
	}

	/** Stops the stream being sent; returns what is left of the packet in flight, or null. */
	private byte[] endStream() {
		Stream s = stream;
		stream = null;
		generation++;
		if (s == null || s.packetBytes <= 0) {
			return null;
		}
		int p = s.packetBytes;
		int remaining = (int) ((p - s.sent % p) % p);
		ByteArrayOutputStream tail = new ByteArrayOutputStream();
		for (int i = s.next; i < s.replies.size() && remaining > 0; i++) {
			byte[] b = s.replies.get(i).bytes;
			int take = Math.min(remaining, b.length);
			tail.write(b, 0, take);
			remaining -= take;
		}
		return tail.size() > 0 ? tail.toByteArray() : null;
	}

	/** Every write in a trace, with what the device sent after it until the next write. */
	private static List<Exchange> exchangesOf(String trace) {
		List<Exchange> exchanges = new ArrayList<Exchange>();
		Exchange current = null;
		long atMs = 0;
		long callMs = 0;
		for (String raw : trace.split("\n")) {
			String[] fields = raw.replace("\r", "").split("\t", -1);
			if (fields[0].equals("call")) {
				if (fields.length > 2) {
					try {
						callMs = Long.parseLong(fields[2]);
					} catch (NumberFormatException notATime) {
						// Keep the time before.
					}
				}
				if (fields[1].equals("receive") && current != null && fields.length > 4 && !fields[4].isEmpty()) {
					current.replies.add(new Reply(unhex(fields[4]), callMs - atMs));
				}
			} else if (fields[0].equals("write") && fields.length > 1 && !fields[1].isEmpty()) {
				current = new Exchange(fields[1]);
				atMs = callMs;
				exchanges.add(current);
			}
		}
		return exchanges;
	}

	/** The length on the wire of the data packets after a start: the period at which they begin with DATA_PACKET; 0 if none fits. */
	private static int packetLength(List<Reply> replies, int lead) {
		ByteArrayOutputStream all = new ByteArrayOutputStream();
		for (int i = lead; i < replies.size(); i++) {
			all.write(replies.get(i).bytes, 0, replies.get(i).bytes.length);
		}
		byte[] data = all.toByteArray();
		for (int length = 4; length <= 256; length++) {
			int packets = data.length / length;
			if (packets < 20) {
				break;
			}
			boolean aligned = true;
			for (int k = 0; k < Math.min(packets, 200) && aligned; k++) {
				aligned = data[k * length] == DATA_PACKET;
			}
			if (aligned) {
				return length;
			}
		}
		return 0;
	}

	/** A stream's replies cut to a whole number of packets, so that a STOP after all of them has its ACK seen. */
	private static List<Reply> wholePackets(List<Reply> replies, int lead, int packetBytes) {
		if (packetBytes <= 0) {
			return replies;
		}
		long total = 0;
		for (int i = lead; i < replies.size(); i++) {
			total += replies.get(i).bytes.length;
		}
		int excess = (int) (total % packetBytes);
		List<Reply> output = new ArrayList<Reply>(replies);
		while (excess > 0 && output.size() > lead) {
			Reply last = output.remove(output.size() - 1);
			if (last.bytes.length > excess) {
				output.add(new Reply(Arrays.copyOf(last.bytes, last.bytes.length - excess), last.afterMs));
			}
			excess -= Math.min(excess, last.bytes.length);
		}
		return output;
	}

	private static <K> void add(Map<K, List<Exchange>> map, K key, Exchange e) {
		List<Exchange> list = map.get(key);
		if (list == null) {
			list = new ArrayList<Exchange>();
			map.put(key, list);
		}
		list.add(e);
	}

	/** What a write is answered by when no recording holds it exactly: its opcode, or a dock frame's first five bytes. */
	private static String kindOf(byte[] bytes) {
		return (bytes[0] & 0xFF) == DOCK_FRAME && bytes.length >= 5 ? "dock " + hex(Arrays.copyOf(bytes, 5))
				: String.format("%02x", bytes[0] & 0xFF);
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
