import java.io.OutputStream;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Random;

import com.shimmerresearch.driverUtilities.UtilShimmer;
import com.shimmerresearch.verisense.communication.AbstractByteCommunication;
import com.shimmerresearch.verisense.communication.ByteCommunicationListener;
import com.shimmerresearch.verisense.communication.VerisenseMessage;
import com.shimmerresearch.verisense.communication.VerisenseMessage.STREAMING_COMMAND;
import com.shimmerresearch.verisense.communication.VerisenseMessage.VERISENSE_COMMAND;
import com.shimmerresearch.verisense.communication.VerisenseMessage.VERISENSE_DEBUG_MODE;
import com.shimmerresearch.verisense.communication.VerisenseMessage.VERISENSE_PROPERTY;
import com.shimmerresearch.verisense.communication.VerisenseProtocolByteCommunication;
import com.shimmerresearch.verisense.communication.payloads.AbstractPayload;
import com.shimmerresearch.verisense.communication.payloads.EventLogPayload;
import com.shimmerresearch.verisense.communication.payloads.MemoryLookupTablePayload;
import com.shimmerresearch.verisense.communication.payloads.PendingEventsPayload;
import com.shimmerresearch.verisense.communication.payloads.ProductionConfigPayload;
import com.shimmerresearch.verisense.communication.payloads.RecordBufferDetailsPayload;
import com.shimmerresearch.verisense.communication.payloads.RwcSchedulePayload;
import com.shimmerresearch.verisense.communication.payloads.StatusPayload;
import com.shimmerresearch.verisense.communication.payloads.TimePayload;
import com.shimmerresearch.verisense.payloaddesign.CRC16CCITT;
import com.shimmerresearch.verisense.payloaddesign.VerisenseTimeDetails;

/**
 * The Verisense BLE messages and payloads as the Java driver handles them, as the reference for
 * shimmer-logandstream's verisense::message and verisense::payloads (DEV-1381). It prints:
 * <ul>
 * <li>COMMAND, PROPERTY, LOOKUPCOMMAND, LOOKUPPROPERTY, DEBUGMODE, STREAMINGCOMMAND: the header's
 * nibbles (VerisenseMessage.VERISENSE_COMMAND and VERISENSE_PROPERTY, their header bytes and
 * lookupByMask for every nibble), VERISENSE_DEBUG_MODE and STREAMING_COMMAND;</li>
 * <li>ENCODE, ENCODEHEAD: messages built to send (new VerisenseMessage(header, payload) and
 * generatePacket), whole or, for long payloads, the first three bytes and the length;</li>
 * <li>CRC: CRC16CCITT.computeCrc; CRCCHECK: VerisenseMessage.CRCCheck on a data payload;</li>
 * <li>PAYLOADINDEX: a data response built from its notifications (the receiving constructor, then
 * appendToDataChuck), and its payloadIndex; EXPIRED: VerisenseMessage.isExpired;</li>
 * <li>REQUEST: the bytes each VerisenseProtocolByteCommunication call writes, its replies answered
 * by a fake link;</li>
 * <li>STEP: notifications passed to VerisenseProtocolByteCommunication's own listener
 * (eventNewBytesReceived), the time between them simulated by moving the message in progress back
 * in time, and after each the message completed, the notification dropped (the listener threw) or
 * still incomplete, and the message in progress;</li>
 * <li>SETTIME: TimePayload.setTimeMs and the write-time message; TIME, STATUS, PRODCONFIG,
 * PRODNEW, PENDING, RECORDBUF, RWC, EVENTLOG, LOOKUP, CRCERRORS: each payload parsed (or
 * generated) and every field the driver takes from it, or the exception it throws.</li>
 * </ul>
 *
 * <pre>
 * java -cp &lt;the driver's classpath&gt;;. VerisenseMessageReference tests/data/verisense_event_log_message.txt tests/data/verisense_memory_lookup_table_message.txt
 * </pre>
 *
 * Hex is lowercase ("-" for no bytes); bytes the driver keeps as Java bytes are printed unsigned;
 * doubles are Double.toString's.
 */
public class VerisenseMessageReference {

	static PrintStream out;

	static final Random RNG = new Random(1381);

	public static void main(String[] args) throws Exception {
		out = System.out;
		// The driver prints as it goes; only the reference goes to stdout.
		PrintStream quiet = new PrintStream(OutputStream.nullOutputStream());
		System.setOut(quiet);
		System.setErr(quiet);

		byte[] eventLogMessage = readMessage(args[0]);
		byte[] lookupTableMessage = readMessage(args[1]);

		header();
		encode();
		crc();
		payloadIndex();
		requests();
		assemble(eventLogMessage);
		time();
		status();
		productionConfig();
		pending();
		recordBuffer();
		rwc();
		eventLog(eventLogMessage);
		lookupTable(lookupTableMessage);
		crcErrors();
		out.flush();
		System.exit(0);
	}

	// ---------------------------------------------------------------------------------------------
	// Helpers

	static byte[] readMessage(String file) throws Exception {
		StringBuilder sb = new StringBuilder();
		for (String line : Files.readAllLines(Paths.get(file), StandardCharsets.UTF_8)) {
			if (!line.startsWith("#")) {
				sb.append(line.trim());
			}
		}
		return UtilShimmer.hexStringToByteArray(sb.toString());
	}

	static String hex(byte[] b) {
		if (b == null || b.length == 0) {
			return "-";
		}
		return UtilShimmer.bytesToHexString(b).toLowerCase();
	}

	static String hex(byte b) {
		return String.format("%02x", b & 0xFF);
	}

	static byte[] bytes(int... values) {
		byte[] b = new byte[values.length];
		for (int i = 0; i < values.length; i++) {
			b[i] = (byte) values[i];
		}
		return b;
	}

	static byte[] unhex(String s) {
		return s.isEmpty() ? new byte[0] : UtilShimmer.hexStringToByteArray(s);
	}

	static byte[] random(int length) {
		byte[] b = new byte[length];
		RNG.nextBytes(b);
		return b;
	}

	static byte[] concat(byte[]... parts) {
		int n = 0;
		for (byte[] p : parts) {
			n += p.length;
		}
		byte[] b = new byte[n];
		int at = 0;
		for (byte[] p : parts) {
			System.arraycopy(p, 0, b, at, p.length);
			at += p.length;
		}
		return b;
	}

	/** The payload of a whole message: everything after the header and length. */
	static byte[] payloadOf(byte[] message) {
		return Arrays.copyOfRange(message, 3, message.length);
	}

	static String error(Throwable t) {
		if (t instanceof InvocationTargetException) {
			t = ((InvocationTargetException) t).getCause();
		}
		return "ERROR " + t.getClass().getSimpleName();
	}

	static Object field(Object o, String name) throws Exception {
		Class<?> c = o.getClass();
		while (c != null) {
			try {
				Field f = c.getDeclaredField(name);
				f.setAccessible(true);
				return f.get(o);
			} catch (NoSuchFieldException e) {
				c = c.getSuperclass();
			}
		}
		throw new NoSuchFieldException(name);
	}

	static int b(boolean v) {
		return v ? 1 : 0;
	}

	static String text(String s) {
		if (s == null) {
			return "null";
		}
		return s.isEmpty() ? "-" : s.replace(' ', '_');
	}

	/** A message as the device sends it: header, length, payload. */
	static byte[] message(int header, byte[] payload) {
		return new VerisenseMessage((byte) header, payload).generatePacket();
	}

	/** A payload with its CRC (CRC16CCITT, LSB first) after it, as data and stream payloads end. */
	static byte[] withCrc(byte[] data) {
		return concat(data, new CRC16CCITT().computeCrc(data, data.length, java.nio.ByteOrder.LITTLE_ENDIAN));
	}

	// ---------------------------------------------------------------------------------------------
	// The header

	static void header() throws Exception {
		for (VERISENSE_COMMAND c : VERISENSE_COMMAND.values()) {
			out.println("COMMAND " + c.name() + " " + hex(c.getCommandMask()));
		}
		for (VERISENSE_PROPERTY p : VERISENSE_PROPERTY.values()) {
			out.println("PROPERTY " + p.name() + " " + hex(p.getPropertyMask()) + " read=" + hex(p.readByte())
					+ " write=" + hex(p.writeByte()) + " response=" + hex(p.responseByte()) + " ack=" + hex(p.ackByte())
					+ " nack=" + hex(p.nackByte()) + " acknextstage=" + hex(p.ackNextStageByte()));
		}
		for (int nibble = 0; nibble < 16; nibble++) {
			VERISENSE_COMMAND c = VERISENSE_COMMAND.lookupByMask((byte) (nibble << 4));
			VERISENSE_PROPERTY p = VERISENSE_PROPERTY.lookupByMask((byte) nibble);
			out.println("LOOKUPCOMMAND " + hex((byte) (nibble << 4)) + " " + (c == null ? "-" : c.name()));
			out.println("LOOKUPPROPERTY " + hex((byte) nibble) + " " + (p == null ? "-" : p.name()));
		}
		for (Field f : VERISENSE_DEBUG_MODE.class.getDeclaredFields()) {
			if (f.getType() == byte.class) {
				out.println("DEBUGMODE " + f.getName() + " " + hex(f.getByte(null)));
			}
		}
		for (Field f : STREAMING_COMMAND.class.getDeclaredFields()) {
			if (f.getType() == byte.class) {
				out.println("STREAMINGCOMMAND " + f.getName() + " " + hex(f.getByte(null)));
			}
		}
	}

	static void encode() {
		int[][] small = { { 0x11 }, { 0x12 }, { 0x29, 0x09 }, { 0x2a, 0x01 }, { 0x2a, 0x02 }, { 0x82 }, { 0x72 },
				{ 0x25, 0x02, 0x00, 0x00, 0x00, 0x3d, 0xd5, 0x15 }, { 0x00 }, { 0xff, 0xff } };
		for (int[] m : small) {
			byte[] payload = bytes(Arrays.copyOfRange(m, 1, m.length));
			out.println("ENCODE " + hex((byte) m[0]) + " " + hex(payload) + " " + hex(message(m[0], payload)));
		}
		for (int n : new int[] { 255, 256 }) {
			byte[] payload = random(n);
			out.println("ENCODE 23 " + hex(payload) + " " + hex(message(0x23, payload)));
		}
		// Long payloads: the length is 16 bits, so it wraps.
		for (int n : new int[] { 32767, 32768, 65535, 65536, 65537, 70000 }) {
			byte[] payload = new byte[n];
			for (int i = 0; i < n; i++) {
				payload[i] = (byte) (i * 7);
			}
			byte[] m = message(0x24, payload);
			out.println("ENCODEHEAD 24 " + n + " " + hex(Arrays.copyOf(m, 3)) + " " + m.length);
		}
	}

	// ---------------------------------------------------------------------------------------------
	// The checksum

	static void crc() throws Exception {
		List<byte[]> inputs = new ArrayList<>();
		inputs.add("123456789".getBytes(StandardCharsets.US_ASCII));
		inputs.add(new byte[0]);
		inputs.add(bytes(0x00, 0x01, 0x02));
		inputs.add(bytes(0x00, 0x01, 0x03));
		inputs.add(bytes(0xde, 0xad, 0xbe, 0xef, 0x00, 0x01));
		inputs.add(bytes(0x01, 0x02, 0x03, 0x04));
		inputs.add(bytes(0x00));
		inputs.add(bytes(0xff));
		inputs.add(bytes(0x80));
		inputs.add(bytes(0xff, 0xff));
		for (int n = 1; n <= 40; n++) {
			inputs.add(random(n));
		}
		inputs.add(random(1791));
		inputs.add(new byte[800]);
		for (byte[] in : inputs) {
			out.println("CRC " + hex(in) + " " + String.format("%04x", new CRC16CCITT().computeCrc(in)));
		}

		Method check = VerisenseMessage.class.getDeclaredMethod("CRCCheck");
		check.setAccessible(true);
		List<byte[]> payloads = new ArrayList<>();
		payloads.add(new byte[0]);
		payloads.add(bytes(0x00));
		payloads.add(bytes(0xff, 0xff));
		payloads.add(bytes(0x00, 0x00));
		payloads.add(withCrc(bytes(0xde, 0xad, 0xbe, 0xef, 0x00, 0x01)));
		byte[] corrupt = withCrc(bytes(0x01, 0x02, 0x03, 0x04));
		payloads.add(corrupt.clone());
		corrupt[1] ^= (byte) 0xff;
		payloads.add(corrupt);
		byte[] swapped = withCrc(bytes(0x34, 0x12, 0x05, 0x06, 0x07));
		byte t = swapped[5];
		swapped[5] = swapped[6];
		swapped[6] = t;
		payloads.add(swapped);
		for (int n = 0; n <= 30; n += 3) {
			byte[] good = withCrc(random(n));
			payloads.add(good);
			byte[] bad = good.clone();
			bad[RNG.nextInt(bad.length)] ^= (byte) (1 << RNG.nextInt(8));
			payloads.add(bad);
		}
		payloads.add(withCrc(random(1791)));
		for (byte[] p : payloads) {
			VerisenseMessage m = new VerisenseMessage(VERISENSE_PROPERTY.DATA.responseByte(), p);
			String result;
			try {
				result = check.invoke(m).toString();
			} catch (InvocationTargetException e) {
				result = error(e);
			}
			out.println("CRCCHECK " + hex(p) + " " + result);
		}
	}

	// ---------------------------------------------------------------------------------------------
	// The data response's payload index, and a message's expiry

	static void payloadIndex() {
		String[][] cases = {
				{ "32", "320600341205060708" },
				{ "32", "32060034", "1205060708" },
				{ "32", "320600", "34", "12", "05060708" },
				{ "32", "320100", "34" },
				{ "32", "320000" },
				{ "32", "320200ffff" },
				{ "3a", "3a0600341205060708" },
				{ "12", "120200" + "3412" },
				{ "42", "420200" + "3412" },
		};
		for (String[] c : cases) {
			VerisenseMessage m = new VerisenseMessage(unhex(c[1]), 1000);
			StringBuilder notifications = new StringBuilder(c[1]);
			for (int i = 2; i < c.length; i++) {
				m.appendToDataChuck(unhex(c[i]), 1000);
				notifications.append(",").append(c[i]);
			}
			out.println("PAYLOADINDEX " + notifications + " " + m.payloadIndex);
		}

		VerisenseMessage m = new VerisenseMessage(bytes(0x31, 0x04, 0x00, 0x01), 1000);
		for (long now : new long[] { 0, 1000, 2999, 3000, 3001, 5000 }) {
			out.println("EXPIRED 1000 " + now + " " + m.isExpired(now));
		}
		m.appendToDataChuck(bytes(0x02), 2500);
		for (long now : new long[] { 3001, 4500, 4501 }) {
			out.println("EXPIRED 2500 " + now + " " + m.isExpired(now));
		}
	}

	// ---------------------------------------------------------------------------------------------
	// The requests a host writes

	/**
	 * A link that records what is written and, when asked to, answers each request a moment later
	 * with an empty reply of the kind its caller waits for (a response to a read, an ACK to a write),
	 * so that the calls return without waiting out their timeouts.
	 */
	static class FakeLink extends AbstractByteCommunication {
		final List<byte[]> writes = new ArrayList<>();
		boolean answer = true;

		@Override
		public void connect() {
		}

		@Override
		public void disconnect() {
		}

		@Override
		public void stop() {
		}

		@Override
		public String getUuid() {
			return "00000000-0000-0000-0000-000000000000";
		}

		ByteCommunicationListener listener() {
			return mByteCommunicationListener;
		}

		@Override
		public void writeBytes(byte[] bytes) {
			writes.add(bytes.clone());
			if (!answer) {
				return;
			}
			int command = bytes[0] & 0xF0;
			int property = bytes[0] & 0x0F;
			boolean read = command == (VERISENSE_COMMAND.READ.getCommandMask() & 0xFF);
			boolean debugRead = property == VERISENSE_PROPERTY.FW_DEBUG.getPropertyMask() && bytes.length > 3
					&& (bytes[3] == VERISENSE_DEBUG_MODE.FLASH_LOOKUP_TABLE_READ
							|| bytes[3] == VERISENSE_DEBUG_MODE.RWC_SCHEDULE_READ
							|| bytes[3] == VERISENSE_DEBUG_MODE.EVENT_LOG
							|| bytes[3] == VERISENSE_DEBUG_MODE.RECORD_BUFFER_DETAILS);
			int replyCommand = (read || debugRead) ? VERISENSE_COMMAND.RESPONSE.getCommandMask()
					: VERISENSE_COMMAND.ACK.getCommandMask();
			byte[] reply = bytes(replyCommand | property, 0, 0);
			new Thread(() -> {
				try {
					Thread.sleep(150);
				} catch (InterruptedException e) {
				}
				mByteCommunicationListener.eventNewBytesReceived(reply);
			}).start();
		}
	}

	interface Call {
		void run(VerisenseProtocolByteCommunication p) throws Exception;
	}

	static void request(String name, Call call) throws Exception {
		request(name, true, call);
	}

	/** answer: whether the call waits for a reply (those that do not are left unanswered). */
	static void request(String name, boolean answer, Call call) throws Exception {
		FakeLink link = new FakeLink();
		link.answer = answer;
		VerisenseProtocolByteCommunication p = new VerisenseProtocolByteCommunication(link);
		call.run(p);
		for (byte[] w : link.writes) {
			out.println("REQUEST " + name + " " + hex(w));
		}
	}

	static void requests() throws Exception {
		byte[] productionConfig = payloadOf(unhex("330D005A985801260918400101025B00"));
		byte[] operationalConfig = payloadOf(unhex(
				"3448005A970002003020007F00000000000000800000000000000000000000000003F4183C000A0F00183C000A0F00183C000A0F0017FFFFFFFF3C000E00006328CCCC1E000A0000000001"));
		request("readStatus", p -> p.readStatus());
		request("readTime", p -> p.readTime());
		request("readLoggedData", false, p -> p.readLoggedData());
		request("writeLoggedDataAck", false, p -> p.writeLoggedDataAck());
		request("writeLoggedDataNack", false, p -> p.writeLoggedDataNack());
		request("writeProductionConfig", p -> p.writeProductionConfig(productionConfig));
		request("readProductionConfig", p -> p.readProductionConfig());
		request("readOperationalConfig", p -> p.readOperationalConfig());
		request("writeOperationalConfig", p -> p.writeOperationalConfig(operationalConfig));
		request("writeDisconnectDeviceSide", p -> p.writeDisconnectDeviceSide());
		request("readRwcSchedule", p -> p.readRwcSchedule());
		request("readFlashLookupTable", p -> p.readFlashLookupTable());
		request("readSensorEventLog", p -> p.readSensorEventLog());
		request("writeEraseProductionConfiguration", p -> p.writeEraseProductionConfiguration());
		request("writeEraseOperationalConfiguration", p -> p.writeEraseOperationalConfiguration());
		request("writeClearPendingEvents", p -> p.writeClearPendingEvents());
		request("eraseDataTask", p -> p.eraseDataTask().waitForCompletion());
		request("writeEraseLoggedData", p -> p.writeEraseLoggedData());
		request("readRecordBufferDetails", p -> p.readRecordBufferDetails());
		// Streaming is started, then stopped: stopStreaming refuses unless the start was ACKed.
		request("startStreaming stopStreaming", p -> {
			p.startStreaming();
			p.stopStreaming();
		});
		// The clock is the PC's now; the time bytes are TimePayload.setTimeMs's (SETTIME).
		FakeLink link = new FakeLink();
		new VerisenseProtocolByteCommunication(link).writeTime();
		out.println("REQUESTHEAD writeTime " + hex(Arrays.copyOf(link.writes.get(0), 3)) + " " + link.writes.get(0).length);
	}

	// ---------------------------------------------------------------------------------------------
	// Messages received: VerisenseProtocolByteCommunication's listener

	static void scenario(String name, Object... gapsAndNotifications) throws Exception {
		FakeLink link = new FakeLink();
		link.answer = false;
		VerisenseProtocolByteCommunication p = new VerisenseProtocolByteCommunication(link);
		ByteCommunicationListener listener = link.listener();
		int step = 0;
		for (int i = 0; i < gapsAndNotifications.length; i += 2) {
			long gap = (Long) gapsAndNotifications[i];
			byte[] notification = (byte[]) gapsAndNotifications[i + 1];
			VerisenseMessage inProgress = p.rxVerisenseMessageInProgress;
			if (inProgress != null) {
				inProgress.lastTransactionMs -= gap;
				inProgress.startTimeMs -= gap;
			}
			p.rxVerisenseMessageBuffer.clear();
			String result;
			try {
				listener.eventNewBytesReceived(notification);
				if (!p.rxVerisenseMessageBuffer.isEmpty()) {
					VerisenseMessage done = (VerisenseMessage) p.rxVerisenseMessageBuffer.get();
					result = "COMPLETE " + hex(done.generatePacket()[0]) + " " + hex(done.payloadBytes);
				} else {
					result = "INCOMPLETE";
				}
			} catch (Exception e) {
				result = "DROPPED";
			}
			VerisenseMessage now = p.rxVerisenseMessageInProgress;
			String state = now == null ? "-"
					: hex(now.generatePacket()[0]) + "/" + now.mExpectedLengthBytes + "/" + now.mCurrentLengthBytes;
			out.println("STEP " + name + " " + step + " " + gap + " " + hex(notification) + " " + result + " " + state);
			step++;
		}
	}

	static void assemble(byte[] eventLogMessage) throws Exception {
		long none = 0;
		scenario("one_notification", none, bytes(0x31, 0x02, 0x00, 0xaa, 0xbb));
		scenario("ack_without_payload", none, bytes(0x4a, 0x00, 0x00));
		scenario("header_then_payload", none, bytes(0x35, 0x04, 0x00), none, bytes(0xde, 0xad, 0xbe, 0xef));
		scenario("three_notifications", none, bytes(0x39, 0x08, 0x00, 0x01, 0x02), none, bytes(0x03, 0x04, 0x05),
				none, bytes(0x06, 0x07, 0x08));
		scenario("length_more_than_received", none, bytes(0x39, 0x02, 0x00, 0xaa));
		scenario("notification_past_the_length", none, bytes(0x35, 0x04, 0x00, 0x01, 0x02), none,
				bytes(0x03, 0x04, 0x05), none, bytes(0x03, 0x04));
		// The notification dropped still renews the message's time (appendToDataChuck takes it first).
		scenario("notification_past_the_length_keeps_the_message_alive", none, bytes(0x35, 0x04, 0x00, 0x01, 0x02),
				1500L, bytes(0x03, 0x04, 0x05), 1500L, bytes(0x03, 0x04));
		scenario("first_notification_past_the_length", none, bytes(0x31, 0x01, 0x00, 0xaa, 0xbb), none,
				bytes(0x4a, 0x00, 0x00));
		scenario("notifications_shorter_than_a_header", none, bytes(0x3a, 0x06), none, new byte[0], none,
				bytes(0x3a), none, bytes(0x4a, 0x00, 0x00));
		scenario("empty_notification_inside_a_message", none, bytes(0x35, 0x02, 0x00, 0x01), none, new byte[0],
				none, bytes(0x02));
		scenario("gap_inside_the_limit", none, bytes(0x35, 0x04, 0x00, 0x01, 0x02), 1900L, bytes(0x03, 0x04));
		scenario("gap_past_the_limit_then_a_header", none, bytes(0x35, 0x04, 0x00, 0x01, 0x02), 2100L,
				bytes(0x31, 0x01, 0x00, 0x7f));
		scenario("gap_past_the_limit_then_a_fragment", none, bytes(0x35, 0x04, 0x00, 0x01, 0x02), 2100L,
				bytes(0x03, 0x04), none, bytes(0x05, 0x06, 0x07), none, bytes(0x4a, 0x00, 0x00));
		scenario("gaps_that_add_up_past_the_limit", none, bytes(0x39, 0x06, 0x00, 0x01), 1500L, bytes(0x02, 0x03),
				1500L, bytes(0x04, 0x05, 0x06));

		// Stream messages (STREAMING's response, 0x3A): a sensor ID, a 3-byte tick and samples, then a CRC.
		byte[] frame = message(0x3a, withCrc(bytes(0x06, 0x10, 0x20, 0x30, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06)));
		byte[] second = message(0x3a, withCrc(bytes(0x01, 0x04, 0x05, 0x06, 0xcc)));
		scenario("stream_frame", none, frame);
		scenario("stream_frame_less_its_last_three_bytes", none, Arrays.copyOf(frame, frame.length - 3), none,
				Arrays.copyOfRange(frame, frame.length - 3, frame.length));
		scenario("stream_frame_less_its_last_byte", none, Arrays.copyOf(frame, frame.length - 1));
		scenario("stream_frames_back_to_back_in_one_notification", none, concat(frame, second));
		scenario("stream_frames_back_to_back", none, frame, none, second);
		byte[] ackHeader = frame.clone();
		ackHeader[0] = 0x40;
		scenario("frame_with_an_ack_header", none, ackHeader);
		byte[] corrupt = frame.clone();
		corrupt[4] ^= (byte) 0xff;
		scenario("stream_frame_corrupted", none, corrupt);
		scenario("stream_frame_of_header_bytes", none,
				message(0x3a, withCrc(bytes(0x06, 0x3a, 0x3a, 0x3a, 0x3a, 0x3a))));
		scenario("leading_bytes_before_a_frame", none,
				concat(bytes(0x00, 0x00, 0x00), message(0x31, bytes(0xaa, 0xbb))));
		scenario("garbage_then_a_frame", none, concat(bytes(0xaa, 0xbb, 0x3a, 0xff, 0xff), frame));
		scenario("short_length_stream_header", none, bytes(0x3a, 0x02, 0x00));
		byte[] large = new byte[1791];
		large[0] = 0x06;
		for (int i = 1; i < large.length; i++) {
			large[i] = (byte) (i * 7);
		}
		byte[] largeFrame = message(0x3a, withCrc(large));
		Object[] chunks = new Object[2 * ((largeFrame.length + 243) / 244)];
		for (int i = 0, at = 0; at < largeFrame.length; i += 2, at += 244) {
			chunks[i] = none;
			chunks[i + 1] = Arrays.copyOfRange(largeFrame, at, Math.min(at + 244, largeFrame.length));
		}
		scenario("large_stream_frame_in_244_byte_notifications", chunks);

		// A stream message in 5-byte notifications.
		byte[] raw = unhex("3ac60002b4001690ff60ff10f0a0ff60ffe0efb0ff90ffe0efb0ff80ff00f0d0ff70ff00f0d0ff80fff0efb0ffb0ff10f080ff80ffe0efb0ff70fff0efa0ff80ff00f0d0ff60fff0efa0ff60ff20f090ff60fff0efe0ff60ff10f0a0ff90ff10f0c0ff90ff00f0c0ff90ff10f0b0ff60ff00f0a0ff70fff0efe0ff70ff10f0a0ff60ff00f0b0ffa0ffd0efb0ff70ff00f0b0ff80ff20f0d0ff70ffd0efa0ff70fff0efa0ff70ff20f0a0ff70ff00f090ff70fff0efd0ffa0ff00f0a0ff50ff10f0b0ff90ff20f05cf1");
		Object[] mtu = new Object[2 * ((raw.length + 4) / 5)];
		for (int i = 0, at = 0; at < raw.length; i += 2, at += 5) {
			mtu[i] = none;
			mtu[i + 1] = Arrays.copyOfRange(raw, at, Math.min(at + 5, raw.length));
		}
		scenario("stream_message_in_5_byte_notifications", mtu);

		// An event log as the device sends it: the header alone, then 244-byte notifications.
		Object[] log = new Object[2 + 2 * ((eventLogMessage.length - 3 + 243) / 244)];
		log[0] = none;
		log[1] = Arrays.copyOf(eventLogMessage, 3);
		for (int i = 2, at = 3; at < eventLogMessage.length; i += 2, at += 244) {
			log[i] = none;
			log[i + 1] = Arrays.copyOfRange(eventLogMessage, at, Math.min(at + 244, eventLogMessage.length));
		}
		scenario("event_log_header_then_244_byte_notifications", log);
	}

	// ---------------------------------------------------------------------------------------------
	// The clock

	static void time() {
		double[] times = { 0, 1, 999.9, 59999.99, 60000, 0.030517578125, 0.0305175781, 30.517578125,
				1716800000000.0, 1716800000250.0, 1790960000000.0, 1790960012345.0, 1790960059999.0,
				1790960059999.999, -1, -60000.5, 1e15, 4294967295.0 * 60000 + 59999, 4294967296.0 * 60000,
				Double.NaN, Double.POSITIVE_INFINITY, Double.MAX_VALUE };
		List<Double> all = new ArrayList<>();
		for (double t : times) {
			all.add(t);
		}
		for (int i = 0; i < 30; i++) {
			all.add(1.6e12 + RNG.nextDouble() * 2e11);
			all.add((double) (1600000000000L + (RNG.nextLong() & 0xFFFFFFFFFFL)));
		}
		for (double t : all) {
			TimePayload p = new TimePayload();
			p.setTimeMs(t);
			byte[] payload = p.getPayloadContents();
			byte[] m = message(VERISENSE_PROPERTY.TIME.writeByte(), payload);
			out.println("SETTIME " + t + " minutes=" + p.getTimeMinutes() + " ticks=" + p.getTimeTicks() + " payload="
					+ hex(payload) + " message=" + hex(m) + " same=" + hex(VerisenseTimeDetails.generateMinutesAndTicksByteArray(t)));
		}

		List<byte[]> payloads = new ArrayList<>();
		payloads.add(payloadOf(bytes(0x35, 0x07, 0x00, 0x02, 0x00, 0x00, 0x00, 0x3D, 0xD5, 0x15)));
		payloads.add(bytes(194, 232, 157, 1, 254, 36, 20));
		payloads.add(bytes(0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff));
		payloads.add(new byte[7]);
		payloads.add(new byte[6]);
		payloads.add(new byte[0]);
		payloads.add(bytes(1, 2, 3, 4, 5, 6, 7, 8));
		for (int i = 0; i < 20; i++) {
			payloads.add(random(7));
		}
		for (byte[] payload : payloads) {
			TimePayload p = new TimePayload();
			String result;
			try {
				p.parsePayloadContents(payload);
				result = "OK minutes=" + p.getTimeMinutes() + " ticks=" + p.getTimeTicks() + " ms=" + p.getTimeMs();
			} catch (Exception e) {
				result = error(e);
			}
			out.println("TIME " + hex(payload) + " " + result);
		}
	}

	// ---------------------------------------------------------------------------------------------
	// The status

	static void status(String name, String hw, byte[] payload) {
		StatusPayload s = new StatusPayload();
		if (!hw.equals("-")) {
			String[] v = hw.split("\\.");
			s.setShimmerHwVer(Integer.parseInt(v[0]), Integer.parseInt(v[1]), 0);
		}
		String result;
		try {
			s.parsePayloadContents(payload);
			Object charger = s.batteryChargerStatus;
			result = "OK id=" + s.verisenseId + " ts=" + s.verisenseStatusTimestampMs + " mv=" + s.batteryLevelMillivolts
					+ " pct=" + s.batteryPercentage + " ok=" + s.lastTransferSuccessTimestampMs + " fail="
					+ s.lastTransferFailTimestampMs + " next=" + s.nextSyncAttemptTimestampMs + " nextmin="
					+ s.timestampNextSyncAttempt + " fall=" + s.batteryVoltageFallCounter + " flags=" + s.statusFlags
					+ " flagsreversed=" + s.statusFlagsReversed + " usb=" + b(s.usbPowered) + " paused="
					+ b(s.recordingPaused) + " full=" + b(s.flashIsFull) + " good=" + b(s.powerIsGood) + " adaptive="
					+ b(s.adaptiveSchedulerEnabled) + " dfu=" + b(s.dfuServiceOn) + " firstboot="
					+ b(s.statusFlagFirstBoot) + " secondary=" + b(s.secondaryStatusMsg) + " shorttry="
					+ s.flashWriteRetryCounterShortTry + " longtry=" + s.flashWriteRetryCounterLongTry + " writefail="
					+ s.flashWriteFailCounter + " blefail=" + s.failedBleConnectionAttemptCount + " freekb="
					+ s.storageFreekB + " fullkb=" + s.storageFullkB + " todelkb=" + s.storageToDelkB + " badkb="
					+ s.storageBadkB + " otherkb=" + s.storageOtherkB + " capacitykb=" + s.storageCapacitykB
					+ " charger=" + b(s.isChargerChipPresent) + " chargervalue=" + s.batteryChargerStatusValue
					+ " chargerstatus=" + (charger == null ? "-" : ((Enum<?>) charger).name());
		} catch (Exception e) {
			result = error(e);
		}
		out.println("STATUS " + name + " " + hw + " " + hex(payload) + " " + result);
	}

	static byte[] set(byte[] base, int index, int... values) {
		byte[] b = base.clone();
		for (int i = 0; i < values.length; i++) {
			b[index + i] = (byte) values[i];
		}
		return b;
	}

	static void status() {
		String[] hws = { "-", "62.0", "68.8" };
		byte[] java = payloadOf(bytes(0x31, 0x38, 0x00, 0x98, 0x58, 0x01, 0x26, 0x09, 0x18, 0x01, 0x00, 0x00, 0x00,
				0x57, 0x05, 0x64, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x01, 0x07, 0x00, 0x00, 0x49,
				0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x65, 0x91, 0x18, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00,
				0x00, 0x00, 0x00, 0x00, 0xFC, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0x00));
		byte[] radio = payloadOf(bytes(49, 56, 0, 187, 162, 1, 37, 9, 25, 198, 229, 157, 1, 0, 0, 0, 255, 255, 255,
				255, 255, 255, 255, 255, 32, 222, 7, 7, 0, 9, 0, 0, 0, 0, 0, 0, 1, 250, 9, 42, 255, 255, 255, 255, 255,
				255, 43, 233, 157, 1, 192, 25, 0, 32, 5, 0, 0, 3, 0));
		byte[] statusTest = payloadOf(bytes(49, 65, 0, 69, 55, 1, 39, 8, 33, 0, 0, 0, 0, 1, 0, 0, 255, 255, 255, 255,
				255, 255, 255, 255, 0, 253, 7, 0, 0, 73, 0, 0, 0, 0, 0, 0, 0, 190, 6, 3, 255, 255, 255, 255, 255, 255,
				0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0));
		byte[] status1 = new byte[65];
		System.arraycopy(bytes(0x29, 0xef, 0x01, 0x14, 0x01, 0x26), 0, status1, 0, 6);
		status1 = set(status1, 6, 0x0a, 0x00, 0x00, 0x00);
		status1 = set(status1, 10, 0xe4, 0x0c, 95);
		status1 = set(status1, 13, 0x03, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00);
		status1 = set(status1, 21, 0x34, 0x12, 0x00, 0x02, 0x00, 0x2d);
		status1 = set(status1, 60, 0x00, 0x20, 0x00, 0x00, 0x09);

		for (String hw : hws) {
			status("java_test001", hw, java);
			status("fake_radio", hw, radio);
			status("status_65", hw, statusTest);
			status("status_65_full", hw, set(set(statusTest, 47, 0x12, 0x00, 0x00), 58, 0x11));
			status("status_65_todel", hw, set(set(statusTest, 50, 0x12, 0x00, 0x00), 59, 0x11));
			status("status_65_bad", hw, set(statusTest, 53, 0x12, 0x00, 0x00, 0x11));
			status("status_65_free", hw, set(set(statusTest, 21, 0x12, 0x00, 0x00), 57, 0x11));
			status("status_65_capacity", hw, set(statusTest, 60, 0x12, 0x00, 0x00, 0x11));
			status("status_65_charger", hw, status1);
			status("status_66", hw, set(Arrays.copyOf(status1, 66), 65, 0x01));
		}
		// The charger byte: present, and two (three, in later firmware) status bits.
		for (String hw : new String[] { "-", "62.0", "62.3", "61.1", "61.5", "64.1", "68.7", "68.8", "68.9" }) {
			for (int c = 0; c < 16; c++) {
				status("charger_" + c, hw, set(statusTest, 64, c));
			}
		}
		// Older firmware's lengths: the storage capacity then comes from the board.
		byte[] base = random(70);
		base[33] = 0x12;
		for (String hw : new String[] { "-", "62.0", "61.1", "64.1", "68.7", "68.8", "68.9" }) {
			for (int length : new int[] { 0, 5, 6, 10, 12, 13, 20, 21, 23, 24, 25, 26, 27, 33, 34, 35, 36, 37, 42, 43,
					46, 47, 48, 55, 56, 57, 63, 64, 65, 66, 70 }) {
				status("length_" + length, hw, Arrays.copyOf(base, length));
			}
		}
		// The status flags' last byte (the BLE sync fail counter), the timestamps' all-0xFF "never".
		for (int length : new int[] { 34, 47, 56, 65 }) {
			for (int v : new int[] { 0x00, 0x7f, 0x80, 0xff }) {
				status("flags_last_byte_" + Integer.toHexString(v), "-", set(Arrays.copyOf(base, length), 33, v));
			}
			byte[] ff = new byte[length];
			Arrays.fill(ff, (byte) 0xff);
			status("all_ff", "-", ff);
			status("all_ff_but_the_flags_last_byte", "-", set(ff, 33, 0x7f));
			status("all_zero", "-", new byte[length]);
		}
		for (int i = 0; i < 30; i++) {
			int length = new int[] { 24, 26, 34, 47, 56, 65, 66 }[i % 7];
			byte[] r = random(length);
			if (length > 33) {
				r[33] &= 0x7f;
			}
			status("random_" + i, hws[i % 3], r);
		}
	}

	// ---------------------------------------------------------------------------------------------
	// The production configuration

	static void productionConfig(String name, byte[] payload) {
		ProductionConfigPayload p = new ProductionConfigPayload();
		String result;
		try {
			boolean ok = p.parsePayloadContents(payload);
			if (ok) {
				result = "OK id=" + p.verisenseId + " mo=" + p.manufacturingOrderNumber + " mac=" + p.macIdShort + " hw="
						+ p.expansionBoardDetails.getExpansionBoardId() + "." + p.expansionBoardDetails.getExpansionBoardRev()
						+ "." + p.expansionBoardDetails.getExpansionBoardRevSpecial() + " fw="
						+ p.shimmerVerObject.getFirmwareVersionMajor() + "." + p.shimmerVerObject.getFirmwareVersionMinor()
						+ "." + p.shimmerVerObject.getFirmwareVersionInternal() + " generated="
						+ hex(p.generatePayloadContents());
			} else {
				result = "FALSE";
			}
		} catch (Exception e) {
			result = error(e);
		}
		out.println("PRODCONFIG " + name + " " + hex(payload) + " " + result);
	}

	static void productionConfig() {
		byte[] java = payloadOf(unhex("330D005A985801260918400101025B00"));
		productionConfig("java_resource", java);
		productionConfig("fake_radio", payloadOf(bytes(51, 13, 0, 90, 215, 74, 1, 2, 4, 25, 1, 0, 1, 2, 87, 0)));
		productionConfig("with_passkey_area", payloadOf(bytes(0x33, 0x37, 0x00, 0x5A, 0xBB, 0xA2, 0x01, 0x25, 0x09,
				0x19, 0x01, 0x00, 0x01, 0x02, 0x63, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
				0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
				0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF)));
		for (int hw : new int[] { 0, 1, 2, 61, 62, 63, 64, 68, 0x7f, 0x80, 0xff }) {
			productionConfig("hardware_" + hw, set(java, 7, hw, RNG.nextInt(16)));
		}
		for (int[] fw : new int[][] { { 0, 0 }, { 1, 2 }, { 1, 4 }, { 2, 1 }, { 0x7f, 0x80 }, { 0xff, 0xff } }) {
			productionConfig("firmware_" + fw[0] + "_" + fw[1], set(java, 9, fw[0], fw[1], RNG.nextInt(256), RNG.nextInt(256)));
		}
		for (int length = 0; length <= 14; length++) {
			productionConfig("length_" + length, Arrays.copyOf(java, length));
		}
		productionConfig("length_55", concat(java, new byte[42]));
		productionConfig("not_valid", set(java, 0, 0x5b));
		byte[] erased = new byte[13];
		Arrays.fill(erased, (byte) 0xff);
		productionConfig("erased", erased);
		for (int i = 0; i < 10; i++) {
			productionConfig("random_" + i, set(random(13), 0, 0x5a));
		}

		String[][] made = { { "5898", "18092601", "64", "1", "1", "2", "91" }, { "ef29", "26011401", "61", "5", "0", "19", "2" },
				{ "B10F", "25112101", "68", "9", "2", "1", "3" }, { "0000", "00000000", "0", "0", "0", "0", "0" },
				{ "FFFF", "FFFFFFFF", "255", "255", "255", "255", "65535" } };
		for (String[] m : made) {
			ProductionConfigPayload p = new ProductionConfigPayload(m[0], m[1], Integer.parseInt(m[2]),
					Integer.parseInt(m[3]), Integer.parseInt(m[4]), Integer.parseInt(m[5]), Integer.parseInt(m[6]));
			out.println("PRODNEW " + String.join(" ", m) + " " + hex(p.generatePayloadContents()));
		}
	}

	// ---------------------------------------------------------------------------------------------
	// Pending events

	static void pending() {
		int[][] cases = { { 0x01, 0x05, 0x02 }, { 0x02 }, {}, { 0x03, 0x04, 0x06, 0x07, 0x08 }, { 0x81, 0x01 },
				{ 0x05, 0x05 }, { 0x00, 0x01, 0x02, 0x05, 0x0a, 0x0f }, { 0xff }, { 0x11, 0x12, 0x15 }, { 0x05 },
				{ 0x01 } };
		for (int[] c : cases) {
			PendingEventsPayload p = new PendingEventsPayload();
			p.parsePayloadContents(bytes(c));
			out.println("PENDING " + hex(bytes(c)) + " status=" + b(p.pendingEventStatus) + " data="
					+ b(p.pendingEventData) + " time=" + b(p.pendingEventTimeSync));
		}
	}

	// ---------------------------------------------------------------------------------------------
	// The debug reads

	static void recordBuffer(String name, byte[] payload) {
		RecordBufferDetailsPayload p = new RecordBufferDetailsPayload();
		String result;
		try {
			p.parsePayloadContents(payload);
			StringBuilder sb = new StringBuilder("OK " + p.getListOfRecordBufferDetails().size());
			for (RecordBufferDetailsPayload.RecordBufferDetails d : p.getListOfRecordBufferDetails()) {
				sb.append(" ").append(d.bufferIndex & 0xFF).append(",").append(d.bufferState & 0xFF).append(",")
						.append(d.packagedPayloadIndex).append(",").append(d.currentByteIndexForSensorData).append(",")
						.append(d.usedBufferLength).append(",").append(d.fifoTicks).append(",").append(d.dataTsRwcMinutes)
						.append(",").append(d.dataTsRwcTicks).append(",").append(d.temperatureData).append(",")
						.append(d.dataTsUcClockMinutes).append(",").append(d.dataTsUcClockTicks);
			}
			result = sb.toString();
		} catch (Throwable e) {
			result = error(e);
		}
		out.println("RECORDBUF " + name + " " + hex(payload) + " " + result);
	}

	static void recordBuffer() {
		recordBuffer("java_test007", payloadOf(bytes(0x39, 0x34, 0x00, 0x00, 0x01, 0xFF, 0xFF, 0x5C, 0x61, 0x00, 0x00,
				0x7E, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
				0x00, 0x01, 0x00, 0xFF, 0xFF, 0x20, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
				0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00)));
		byte[] row = bytes(1, 2, 0x34, 0x12, 0x78, 0x56, 0x9a, 0xbc, 0x11, 0x22, 0x01, 0x00, 0x00, 0x00, 0x03, 0x02,
				0x01, 0x10, 0x00, 0x04, 0x00, 0x00, 0x00, 0x06, 0x05, 0x04);
		recordBuffer("one_26_byte_buffer", row);
		recordBuffer("two_26_byte_buffers", concat(row, set(row, 0, 0x02)));
		for (int length : new int[] { 0, 1, 2, 3, 36, 37, 38, 39, 40, 48, 49, 50, 51, 52, 53, 54, 60 }) {
			recordBuffer("length_" + length, random(length));
		}
		for (int i = 0; i < 6; i++) {
			recordBuffer("random_" + i, random(52));
		}
	}

	static void rwc(String name, byte[] payload) {
		RwcSchedulePayload p = new RwcSchedulePayload();
		String result;
		try {
			p.parsePayloadContents(payload);
			result = "OK now=" + p.currentTimeMs + " counter=" + text(p.bleControlCounter) + " datatransfer="
					+ p.bleNextAlarmTimeMinutesDataTransfer + " status=" + p.bleNextAlarmTimeMinutesStatus + " rtcsync="
					+ p.bleNextAlarmTimeMinutesRtcSync + " retry=" + p.bleNextAlarmTimeMinutesRetry + " retrycount="
					+ (p.retryCount & 0xFF) + " retryoperation=" + text(p.retryOperation) + " adaptive="
					+ p.bleNextAlarmTimeMinutesAdaptiveSch + " adaptivescheduler=" + text(p.adaptiveScheduler)
					+ " syncfail=" + (p.syncFailCounter & 0xFF) + " flashwriteretry="
					+ p.bleNextAlarmTimeMinutesFlashWriteRetry + " operation=" + text(p.currentOperation)
					+ " failshort=" + (p.failCounterShort & 0xFF) + " faillong=" + (p.failCounterLong & 0xFF);
		} catch (Exception e) {
			result = error(e);
		}
		out.println("RWC " + name + " " + hex(payload) + " " + result);
	}

	static byte[] minutesBlock(long minutes) {
		byte[] b = new byte[8];
		for (int i = 0; i < 4; i++) {
			b[i] = (byte) (minutes >> (8 * i));
		}
		return b;
	}

	static void rwc() {
		rwc("java_test006", payloadOf(bytes(0x39, 0x3F, 0x00, 0x0D, 0xA2, 0x9E, 0x01, 0xEF, 0x8B, 0x12, 0x00, 0x9C,
				0xA5, 0x9E, 0x01, 0x00, 0x00, 0x00, 0x00, 0x9C, 0xA5, 0x9E, 0x01, 0x00, 0x00, 0x00, 0x00, 0x9C, 0xA5,
				0x9E, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00,
				0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
				0x00, 0x00, 0x00)));
		byte[] scheduler = concat(VerisenseTimeDetails.generateMinutesAndTicksByteArray(1716800000.0 * 1000),
				bytes(0x01), minutesBlock(10), minutesBlock(11), minutesBlock(12), minutesBlock(13), bytes(3, 1),
				minutesBlock(14), bytes(1, 5), minutesBlock(15), bytes(2, 6, 7));
		rwc("scheduler", scheduler);
		rwc("minute_counter", concat(new byte[8], minutesBlock(12345), new byte[26]));
		byte[] base = random(66);
		for (int length : new int[] { 0, 7, 8, 36, 41, 42, 43, 51, 52, 53, 61, 62, 63, 64, 66 }) {
			rwc("length_" + length, Arrays.copyOf(base, length));
		}
		for (int v : new int[] { 0, 1, 2, 3, 0x7f, 0x80, 0xfe, 0xff }) {
			byte[] p = base.clone();
			p[7] = (byte) v;
			p[41] = (byte) v;
			p[51] = (byte) v;
			p[60] = (byte) v;
			rwc("bytes_" + v, Arrays.copyOf(p, 63));
		}
		for (int v = 0; v <= 6; v++) {
			rwc("operation_" + v, set(Arrays.copyOf(base, 63), 60, v));
		}
		for (int i = 0; i < 6; i++) {
			rwc("random_" + i, random(63));
		}
	}

	static void eventLog(String name, String shown, byte[] payload) throws Exception {
		EventLogPayload p = new EventLogPayload();
		String result;
		try {
			boolean returned = p.parsePayloadContents(payload);
			@SuppressWarnings("unchecked")
			List<EventLogPayload.EventLogEntry> entries = (List<EventLogPayload.EventLogEntry>) field(p,
					"listOfEventLogEntries");
			StringBuilder sb = new StringBuilder("OK returned=" + returned + " success=" + p.isSuccess + " "
					+ entries.size());
			for (EventLogPayload.EventLogEntry e : entries) {
				sb.append(" ").append(e.event).append(",").append(e.timeMs).append(",").append(e.batteryVoltage)
						.append(",").append(e.getLogEventStr());
			}
			result = sb.toString();
		} catch (Exception e) {
			result = error(e);
		}
		out.println("EVENTLOG " + name + " " + shown + " " + result);
	}

	static void eventLog(byte[] eventLogMessage) throws Exception {
		eventLog("java_resource", "verisense_event_log_message.txt", payloadOf(eventLogMessage));
		byte[] radio = new byte[8000];
		System.arraycopy(bytes(128, 147, 167, 1, 1, 105, 27, 27, 128, 147, 167, 1, 3, 105, 27, 24, 128, 147, 167, 1,
				160, 61, 28, 26), 0, radio, 0, 24);
		eventLog("fake_radio", hex(Arrays.copyOf(radio, 24)) + "+7976zeros", radio);
		byte[] timeEntry = set(Arrays.copyOf(VerisenseTimeDetails.generateMinutesAndTicksByteArray(1716800000.0 * 1000), 8),
				7, 26);
		byte[] entries = concat(timeEntry, bytes(0xe4, 0x0c, 0x00, 0, 0, 0, 0, 20));
		eventLog("two_entries", hex(entries), entries);
		for (int length : new int[] { 0, 7, 8, 9, 15, 16, 17 }) {
			byte[] r = random(length);
			eventLog("length_" + length, hex(r), r);
		}
		byte[] all = new byte[8 * 50];
		for (int event = 0; event < 50; event++) {
			byte[] entry = random(8);
			entry[7] = (byte) (event < 47 ? event : new int[] { 0x7f, 0x80, 0xff }[event - 47]);
			System.arraycopy(entry, 0, all, 8 * event, 8);
		}
		eventLog("every_event", hex(all), all);
	}

	static void lookupTable(String name, String shown, byte[] payload) throws Exception {
		MemoryLookupTablePayload p = new MemoryLookupTablePayload();
		String result;
		try {
			p.parsePayloadContents(payload);
			List<?> banks = (List<?>) field(p, "listOfMemoryBankDetails");
			StringBuilder sb = new StringBuilder("OK headtail=" + b((Boolean) field(p, "headTailReceived")) + " tail="
					+ field(p, "tail") + " head=" + field(p, "head") + " " + banks.size() + " ");
			for (Object bank : banks) {
				byte status = (Byte) field(bank, "statusByte");
				long index = (Long) field(bank, "payloadIndex");
				sb.append(String.format("%02x%04x", status & 0xFF, index));
			}
			if (banks.isEmpty()) {
				sb.append("-");
			}
			result = sb.toString();
		} catch (Exception e) {
			result = error(e);
		}
		out.println("LOOKUP " + name + " " + shown + " " + result);
	}

	static void lookupTable(byte[] lookupTableMessage) throws Exception {
		byte[] java = payloadOf(lookupTableMessage);
		lookupTable("java_resource", "verisense_memory_lookup_table_message.txt", java);
		lookupTable("java_resource_with_a_byte_more", "verisense_memory_lookup_table_message.txt+00",
				Arrays.copyOf(java, java.length + 1));
		byte[] ten = bytes(0x34, 0x12, 0x78, 0x56, 0x81, 0x01, 0x00, 0x03, 0x2a, 0x00);
		lookupTable("ten_bytes", hex(ten), ten);
		for (int length = 0; length <= 10; length++) {
			byte[] r = random(length);
			lookupTable("length_" + length, hex(r), r);
		}
	}

	static void crcErrors() {
		int[][] cases = { { 0x01, 0x00, 0x34, 0x12 }, {}, { 0x01 }, { 0x01, 0x00, 0x02 }, { 0xff, 0xff },
				{ 0x00, 0x80, 0x7f, 0x00, 0x10, 0x27 } };
		for (int[] c : cases) {
			byte[] payload = bytes(c);
			String result;
			try {
				// VerisenseProtocolByteCommunication.handleResponse, CHECK_PAYLOADS_FOR_CRC_ERRORS
				List<Long> list = new ArrayList<Long>();
				for (int i = 0; i < payload.length; i += 2) {
					list.add(AbstractPayload.parseByteArrayAtIndex(payload, i,
							com.shimmerresearch.driverUtilities.ChannelDetails.CHANNEL_DATA_TYPE.UINT16));
				}
				StringBuilder sb = new StringBuilder("OK");
				for (long v : list) {
					sb.append(" ").append(v);
				}
				result = sb.toString();
			} catch (Exception e) {
				result = error(e);
			}
			out.println("CRCERRORS " + hex(payload) + " " + result);
		}
	}
}
