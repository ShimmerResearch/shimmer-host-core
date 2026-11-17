package com.shimmerresearch.logandstream.capture;

import java.io.IOException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.RejectedExecutionException;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.ScheduledThreadPoolExecutor;
import java.util.concurrent.TimeUnit;
import java.util.function.Consumer;
import java.util.function.IntConsumer;

import com.shimmerresearch.logandstream.LogAndStreamSession;

/**
 * A Shimmer that answers from conformance traces (conformance/traces), for trying the app with no
 * hardware on the desk: bindings/CAPTURE.md's recorded sensor, as every Capture app has it.
 * <p>
 * A trace records a real device's side of a session: after each write the protocol made, the bytes
 * the device sent back, with their times. When the session writes, the sensor finds that write in
 * the traces and sends back what the device sent after it, at the pace it was sent. A write made
 * more than once is answered as the first trace that recorded it answered it each time, in turn, the
 * last answer again after that. A write it has no record of goes unanswered, as a real device would
 * leave a command it did not understand; one with the time in it (SET_RWC) is matched by its opcode.
 * <p>
 * It is not a simulation: it answers what was recorded. A STOP it has no record of is answered with
 * the ACK a Shimmer3R sends under the 1-byte link CRC the recorded handshake asks for, and a stream
 * is sent cut to whole packets, so that a STOP after all of it is acknowledged too. Its replies come
 * in order, on one thread of its own. Its update channel answers as a healthy IF820.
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

	private static final int START_STREAMING = 0x07;
	private static final int STOP_STREAMING = 0x20;
	private static final byte ACK = (byte) 0xFF;
	private static final byte DATA_PACKET = 0x00;
	/** ACK, then the low byte of its CRC-16: the Shimmer3R's reply to a STOP under a 1-byte link CRC. */
	private static final byte[] STOP_REPLY = { ACK, (byte) 0xF4 };
	/** The least time before a reply, so that none arrives inside the write that asked for it. */
	private static final long MIN_REPLY_MS = 2;

	static final class Reply {
		final byte[] bytes;
		/** After the write, on the trace's clock. */
		final long afterMs;

		Reply(byte[] bytes, long afterMs) {
			this.bytes = bytes;
			this.afterMs = afterMs;
		}
	}

	static final class Exchange {
		final List<Reply> replies = new ArrayList<Reply>();
	}

	/** A start's stream, while its replies are being sent. */
	private static final class Stream {
		List<Reply> replies;
		int lead;
		int packetBytes;
		int next;
		long sent;
	}

	private final Map<String, List<Exchange>> mByWrite = new HashMap<String, List<Exchange>>();
	private final Map<Integer, List<Exchange>> mByOpcode = new HashMap<Integer, List<Exchange>>();
	private final Map<Object, Integer> mAnswered = new HashMap<Object, Integer>();
	private final List<byte[]> mWrites = new ArrayList<byte[]>();
	private final ScheduledExecutorService mReplies;
	private volatile Consumer<byte[]> mOnBytes;
	private volatile Consumer<String> mOnLost;
	private Stream mStream;
	/** Bumped to drop every reply not yet sent: a STOP's, a drop's. */
	private long mGeneration;
	private boolean mClosed;

	/** @param traces the text of each trace, the first taking precedence where two record a write */
	RecordedSensor(List<String> traces) {
		for (String trace : traces) {
			Map<String, List<Exchange>> own = new HashMap<String, List<Exchange>>();
			Map<Integer, List<Exchange>> ownByOpcode = new HashMap<Integer, List<Exchange>>();
			for (Map.Entry<String, Exchange> e : exchangesOf(trace)) {
				add(own, e.getKey(), e.getValue());
				add(ownByOpcode, Integer.parseInt(e.getKey().substring(0, 2), 16), e.getValue());
			}
			for (Map.Entry<String, List<Exchange>> kv : own.entrySet()) {
				if (!mByWrite.containsKey(kv.getKey())) {
					mByWrite.put(kv.getKey(), kv.getValue());
				}
			}
			for (Map.Entry<Integer, List<Exchange>> kv : ownByOpcode.entrySet()) {
				if (!mByOpcode.containsKey(kv.getKey())) {
					mByOpcode.put(kv.getKey(), kv.getValue());
				}
			}
		}
		if (!mByOpcode.containsKey(STOP_STREAMING)) {
			Exchange stop = new Exchange();
			stop.replies.add(new Reply(STOP_REPLY, 10));
			mByOpcode.put(STOP_STREAMING, new ArrayList<Exchange>(Collections.singletonList(stop)));
		}
		// Due replies run in the order they fall due, and for the same time in the order scheduled.
		ScheduledThreadPoolExecutor replies = new ScheduledThreadPoolExecutor(1, r -> {
			Thread t = new Thread(r, "RecordedSensor");
			t.setDaemon(true);
			return t;
		});
		replies.setExecuteExistingDelayedTasksAfterShutdownPolicy(false);
		mReplies = replies;
	}

	@Override
	public void attach(LogAndStreamSession session) {
		attach(session::onBytes, session::onLinkLost);
	}

	/** Where its replies go, and its loss: a session's, or a test's. */
	void attach(Consumer<byte[]> onBytes, Consumer<String> onLost) {
		mOnBytes = onBytes;
		mOnLost = onLost;
	}

	@Override
	public String describe() {
		return "Recorded";
	}

	/** Every write the session made, in order. */
	synchronized List<byte[]> writes() {
		return new ArrayList<byte[]>(mWrites);
	}

	@Override
	public synchronized void write(byte[] bytes) throws IOException {
		if (mClosed) {
			throw new IOException("the link is closed");
		}
		mWrites.add(bytes.clone());
		String hex = hex(bytes);
		int opcode = bytes[0] & 0xFF;
		// A write with the time in it (SET_RWC) never matches a recording exactly: then its opcode does.
		Exchange exchange = next(mByWrite, hex, hex);
		if (exchange == null) {
			exchange = next(mByOpcode, opcode, opcode);
		}
		// A STOP ends the stream being sent, after the packet in flight, as the firmware does: a
		// packet cut short would swallow the STOP's ACK.
		byte[] tail = opcode == STOP_STREAMING ? endStream() : null;
		if (tail != null) {
			send(tail, 0, null);
		}
		if (exchange == null) {
			return;
		}
		List<Reply> replies = exchange.replies;
		Stream stream = null;
		if (opcode == START_STREAMING) {
			int lead = !replies.isEmpty() && replies.get(0).bytes.length > 0 && replies.get(0).bytes[0] == ACK ? 1 : 0;
			int packetBytes = packetLength(replies, lead);
			replies = wholePackets(replies, lead, packetBytes);
			stream = new Stream();
			stream.replies = replies;
			stream.lead = lead;
			stream.packetBytes = packetBytes;
			mStream = stream;
		}
		for (int i = 0; i < replies.size(); i++) {
			final int index = i;
			final Reply reply = replies.get(i);
			final Stream s = stream;
			send(reply.bytes, reply.afterMs + (tail != null ? 1 : 0), s == null ? null : () -> {
				if (mStream == s) {
					s.next = index + 1;
					if (index >= s.lead) {
						s.sent += reply.bytes.length;
					}
				}
			});
		}
	}

	@Override
	public void close() {
		synchronized (this) {
			mClosed = true;
			mGeneration++;
		}
		mOnBytes = null;
		mOnLost = null;
		mReplies.shutdownNow();
	}

	@Override
	public UpdateChannel moduleUpdate() {
		return new RecordedUpdateChannel();
	}

	/** The link drops, as a device going out of range would: the session hears it once. */
	void drop(String reason) {
		Consumer<String> onLost;
		synchronized (this) {
			if (mClosed) {
				return;
			}
			mClosed = true;
			mGeneration++;
			onLost = mOnLost;
		}
		if (onLost != null) {
			run(0, () -> onLost.accept(reason));
		}
	}

	// --- Internals -------------------------------------------------------------------------------

	/** Sends bytes after a delay, unless a STOP or a drop comes first; {@code then} runs just before. */
	private void send(byte[] bytes, long afterMs, Runnable then) {
		final long generation = mGeneration;
		run(Math.max(MIN_REPLY_MS, afterMs), () -> {
			Consumer<byte[]> onBytes;
			synchronized (this) {
				if (mClosed || generation != mGeneration) {
					return;
				}
				if (then != null) {
					then.run();
				}
				onBytes = mOnBytes;
			}
			if (onBytes != null) {
				onBytes.accept(bytes.clone());
			}
		});
	}

	private void run(long afterMs, Runnable task) {
		try {
			mReplies.schedule(task, afterMs, TimeUnit.MILLISECONDS);
		} catch (RejectedExecutionException closed) {
			// close() came first.
		}
	}

	/** The next of a write's recorded answers, in turn, the last again after that. */
	private <K> Exchange next(Map<K, List<Exchange>> map, K key, Object counter) {
		List<Exchange> answers = map.get(key);
		if (answers == null || answers.isEmpty()) {
			return null;
		}
		Integer n = mAnswered.get(counter);
		int count = n == null ? 0 : n;
		mAnswered.put(counter, count + 1);
		return answers.get(Math.min(count, answers.size() - 1));
	}

	/** Stops the stream being sent; what is left of the packet in flight, or null. */
	private byte[] endStream() {
		Stream s = mStream;
		mStream = null;
		mGeneration++;
		if (s == null || s.packetBytes <= 0) {
			return null;
		}
		int p = s.packetBytes;
		int remaining = (int) ((p - s.sent % p) % p);
		java.io.ByteArrayOutputStream tail = new java.io.ByteArrayOutputStream();
		for (int i = s.next; i < s.replies.size() && remaining > 0; i++) {
			byte[] b = s.replies.get(i).bytes;
			int n = Math.min(remaining, b.length);
			tail.write(b, 0, n);
			remaining -= n;
		}
		return tail.size() > 0 ? tail.toByteArray() : null;
	}

	/** Every write in a trace, with what the device sent after it until the next write. */
	static List<Map.Entry<String, Exchange>> exchangesOf(String trace) {
		List<Map.Entry<String, Exchange>> exchanges = new ArrayList<Map.Entry<String, Exchange>>();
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
						// Kept as it was.
					}
				}
				if (fields[1].equals("receive") && current != null && fields.length > 4 && !fields[4].isEmpty()) {
					current.replies.add(new Reply(unhex(fields[4]), callMs - atMs));
				}
			} else if (fields[0].equals("write") && fields.length > 1 && !fields[1].isEmpty()) {
				current = new Exchange();
				atMs = callMs;
				exchanges.add(new java.util.AbstractMap.SimpleEntry<String, Exchange>(fields[1], current));
			}
		}
		return exchanges;
	}

	/** The length on the wire of the data packets after a start: the period at which they begin with DATA_PACKET; 0 if none. */
	private static int packetLength(List<Reply> replies, int lead) {
		java.io.ByteArrayOutputStream all = new java.io.ByteArrayOutputStream();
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

	/** The recorded sensor's update channel: a healthy module, answering after a few milliseconds. */
	private final class RecordedUpdateChannel implements UpdateChannel {
		private static final int DOWNLOAD = 2;
		private static final int VERIFY = 3;
		private static final int ABORT = 7;

		private final java.io.ByteArrayOutputStream mReceived = new java.io.ByteArrayOutputStream();
		private volatile IntConsumer mOnStatus;
		private long mSize;
		private volatile boolean mChannelClosed;

		@Override
		public void open(IntConsumer onStatus, Runnable onLost, Opened then) {
			mOnStatus = onStatus;
			run(30, () -> then.opened(false));
		}

		@Override
		public void reconnect(Opened then) {
			run(30, () -> then.opened(false));
		}

		@Override
		public void write(boolean toData, byte[] bytes, Consumer<Boolean> then) {
			if (toData) {
				synchronized (mReceived) {
					mReceived.write(bytes, 0, bytes.length);
				}
				run(5, () -> then.accept(true));
				return;
			}
			int command = bytes[0] & 0xFF;
			Integer status = 0;
			synchronized (mReceived) {
				if (command == DOWNLOAD) {
					mSize = le32(bytes, 1);
					mReceived.reset();
				} else if (command == VERIFY) {
					byte[] image = mReceived.toByteArray();
					status = image.length == mSize && crc32(image) == le32(bytes, 1) ? 0 : 3;
				} else if (command == ABORT) {
					status = null;
				}
			}
			final Integer answer = status;
			run(5, () -> {
				then.accept(true);
				if (answer == null) {
					return;
				}
				run(10, () -> {
					IntConsumer onStatus = mOnStatus;
					if ((mChannelClosed && command != VERIFY) || onStatus == null) {
						return;
					}
					onStatus.accept(answer);
					// The module restarts on its new image, dropping the link.
					if (command == VERIFY && answer == 0) {
						run(50, () -> RecordedSensor.this.drop("the Bluetooth module restarted on its new firmware"));
					}
				});
			});
		}

		@Override
		public void drop() {
			RecordedSensor.this.drop("the link was dropped for the Bluetooth module's update");
		}

		@Override
		public void close() {
			mChannelClosed = true;
		}

		private long le32(byte[] b, int at) {
			return (b[at] & 0xFFL) | (b[at + 1] & 0xFFL) << 8 | (b[at + 2] & 0xFFL) << 16 | (b[at + 3] & 0xFFL) << 24;
		}

		/** CRC-32/IEEE, which VERIFY carries. */
		private long crc32(byte[] bytes) {
			java.util.zip.CRC32 crc = new java.util.zip.CRC32();
			crc.update(bytes);
			return crc.getValue();
		}
	}
}
