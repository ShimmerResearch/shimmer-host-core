import java.lang.reflect.Constructor;
import java.util.ArrayDeque;
import java.util.List;
import java.util.TimerTask;

import com.shimmerresearch.bluetooth.ShimmerBluetooth;
import com.shimmerresearch.driverUtilities.ShimmerVerDetails.FW_ID;
import com.shimmerresearch.driverUtilities.ShimmerVerObject;
import com.shimmerresearch.pcDriver.ShimmerPC;

/**
 * SD logging started and stopped as the Java driver does it, as the reference for
 * shimmer-logandstream's start_logging and stop_logging (DEV-1339): ShimmerBluetooth.startSDLogging
 * and stopSDLogging, what the driver takes the device's logging state to be after each reply
 * (processAckFromSetCommand) and after no reply (checkForAckOrRespTask), and after a status
 * (parseStatusByte); and whether the handshake's status sets the device's clock
 * (processInstreamResponse).
 *
 * For each device (the recorded Shimmer3 and Shimmer3R's hardware and firmware), on a fresh
 * ShimmerPC each time, it prints:
 * <ul>
 * <li>QUEUE device call logging instructions: the instructions startSDLogging or stopSDLogging
 * queues, with the driver taking the device to be logging (1) or not (0) beforehand; SET_RWC's
 * clock bytes are zero until it is sent;</li>
 * <li>ACK device call logging after: each instruction answered by its ACK, in turn, and whether the
 * driver then takes the device to be logging;</li>
 * <li>TIMEOUT device call logging after lost left: SET_RWC answered and the logging command
 * unanswered, its ACK timer fired; whether the driver then takes the device to be logging, whether
 * it lost the connection (1) or kept it (0), and the instructions left;</li>
 * <li>STATUS device byte after instructions: status byte 0 parsed (as a GET_STATUS reply or a
 * push), whether the driver then takes the device to be logging, and what startSDLogging then
 * queues;</li>
 * <li>CONNECT device byte logging instructions: the reply to the handshake's GET_STATUS, status
 * byte 0 (and a zero USB byte where the firmware sends two), on a driver not yet initialised;
 * whether it then takes the device to be logging, and what it queues ("-" for nothing).</li>
 * </ul>
 *
 * <pre>
 * java -cp &lt;the driver's classpath&gt;;. SdLoggingReference
 * </pre>
 *
 * Hex is lowercase.
 */
public class SdLoggingReference {

	static final byte START_LOGGING_ONLY_COMMAND = (byte) 0x92;
	static final byte STOP_LOGGING_ONLY_COMMAND = (byte) 0x93;

	/** name hardware major minor internal */
	static final String[][] DEVICES = {
			{ "shimmer3_v1.01.003", "3", "1", "1", "3" },
			{ "shimmer3r_v1.01.016", "10", "1", "1", "16" },
	};

	/** Status byte 0: none, sensing, logging and sensing, an SD card and logging, streaming alone, all bits. */
	static final int[] STATUS = { 0x00, 0x02, 0x0a, 0x2e, 0x16, 0x1e, 0xff };

	/**
	 * The handshake's status: none, the clock set, docked with the clock set and an SD card, sensing,
	 * logging without the clock set and with it, logging and sensing, all bits.
	 */
	static final int[] CONNECT_STATUS = { 0x00, 0x04, 0x25, 0x02, 0x08, 0x0c, 0x2e, 0xff };

	/** A ShimmerPC whose protected parts the reference reaches, recording a lost connection. */
	static class Probe extends ShimmerPC {
		boolean lost;
		/** The bytes the driver reads next (readBytes), in place of the port. */
		final ArrayDeque<Byte> port = new ArrayDeque<>();

		Probe(String[] d) {
			setShimmerVersionObjectAndCreateSensorMap(new ShimmerVerObject(Integer.parseInt(d[1]), FW_ID.LOGANDSTREAM,
					Integer.parseInt(d[2]), Integer.parseInt(d[3]), Integer.parseInt(d[4])));
		}

		@Override
		protected void connectionLost() {
			lost = true;
		}

		List<byte[]> instructions() {
			return getListofInstructions();
		}

		/** The IO thread sending the first instruction (processNextInstruction), without the port. */
		void send() {
			mCurrentCommand = getListofInstructions().get(0)[0];
			mWaitForAck = true;
			mWaitForResponse = false;
		}

		/** The ACK to a SET command (processNotStreamingWaitForAck), which retires the instruction. */
		void ack() {
			mWaitForAck = false;
			processAckFromSetCommand(mCurrentCommand);
		}

		/** The ACK timer firing (checkForAckOrRespTask.run), as it does when no reply comes. */
		void timeout() throws Exception {
			Class<?> task = Class.forName("com.shimmerresearch.bluetooth.ShimmerBluetooth$checkForAckOrRespTask");
			Constructor<?> make = task.getDeclaredConstructor(ShimmerBluetooth.class);
			make.setAccessible(true);
			((TimerTask) make.newInstance(this)).run();
		}

		void status(int b) {
			parseStatusByte(new byte[] { (byte) b });
		}

		@Override
		protected byte[] readBytes(int n) {
			byte[] b = new byte[n];
			for (int i = 0; i < n; i++) {
				b[i] = port.poll();
			}
			return b;
		}

		/** A reply to GET_STATUS, its opcode read, as the IO thread hands it on (processInstreamResponse). */
		void statusReply(int b) {
			port.add((byte) b);
			if (isSupportedUSBPluggedInStatus()) {
				port.add((byte) 0);
			}
			processInstreamResponse(STATUS_RESPONSE, false);
		}
	}

	public static void main(String[] args) throws Exception {
		for (String[] d : DEVICES) {
			for (String call : new String[] { "start", "stop" }) {
				for (boolean logging : new boolean[] { false, true }) {
					queue(d, call, logging);
					ack(d, call, logging);
					timeout(d, call, logging);
				}
			}
			for (int b : STATUS) {
				status(d, b);
			}
			for (int b : CONNECT_STATUS) {
				connect(d, b);
			}
		}
		System.exit(0);
	}

	static Probe probe(String[] d, boolean logging) {
		Probe p = new Probe(d);
		p.setIsSDLogging(logging);
		return p;
	}

	static void call(Probe p, String call) {
		if (call.equals("start")) {
			p.startSDLogging();
		} else {
			p.stopSDLogging();
		}
	}

	static void queue(String[] d, String call, boolean logging) {
		Probe p = probe(d, logging);
		call(p, call);
		System.out.println("QUEUE " + d[0] + " " + call + " " + bit(logging) + " " + instructions(p));
	}

	static void ack(String[] d, String call, boolean logging) {
		Probe p = probe(d, logging);
		call(p, call);
		while (!p.instructions().isEmpty()) {
			p.send();
			p.ack();
		}
		System.out.println("ACK " + d[0] + " " + call + " " + bit(logging) + " " + bit(p.isSDLogging()));
	}

	static void timeout(String[] d, String call, boolean logging) throws Exception {
		Probe p = probe(d, logging);
		call(p, call);
		while (!p.instructions().isEmpty()) {
			p.send();
			byte command = p.instructions().get(0)[0];
			if (command == START_LOGGING_ONLY_COMMAND || command == STOP_LOGGING_ONLY_COMMAND) {
				p.timeout();
				break;
			}
			p.ack();
		}
		p.stopAllTimers();
		System.out.println("TIMEOUT " + d[0] + " " + call + " " + bit(logging) + " " + bit(p.isSDLogging()) + " "
				+ bit(p.lost) + " " + p.instructions().size());
	}

	static void status(String[] d, int b) {
		Probe p = probe(d, false);
		p.status(b);
		boolean after = p.isSDLogging();
		p.startSDLogging();
		System.out.println("STATUS " + d[0] + " " + String.format("%02x", b) + " " + bit(after) + " " + instructions(p));
	}

	static void connect(String[] d, int b) {
		Probe p = new Probe(d);
		p.statusReply(b);
		String queued = instructions(p);
		System.out.println("CONNECT " + d[0] + " " + String.format("%02x", b) + " " + bit(p.isSDLogging()) + " "
				+ (queued.isEmpty() ? "-" : queued));
	}

	static String instructions(Probe p) {
		StringBuilder sb = new StringBuilder();
		for (byte[] i : p.instructions()) {
			if (sb.length() > 0) {
				sb.append(' ');
			}
			sb.append(hex(i));
		}
		return sb.toString();
	}

	static String bit(boolean b) {
		return b ? "1" : "0";
	}

	static String hex(byte[] b) {
		StringBuilder sb = new StringBuilder();
		for (byte x : b) {
			sb.append(String.format("%02x", x & 0xFF));
		}
		return sb.toString();
	}
}
