import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.util.ArrayDeque;
import java.util.Arrays;
import java.util.List;
import java.util.TimerTask;

import com.shimmerresearch.bluetooth.ShimmerBluetooth;
import com.shimmerresearch.driverUtilities.ExpansionBoardDetails;
import com.shimmerresearch.driverUtilities.ShimmerVerDetails.FW_ID;
import com.shimmerresearch.driverUtilities.ShimmerVerObject;
import com.shimmerresearch.pcDriver.ShimmerPC;

/**
 * The Bluetooth module's version, the MAC address and the red LED as the Java driver has them, as
 * the reference for shimmer-logandstream's read_bluetooth_module_version, mac_address and
 * toggle_led.
 *
 * For each device (hardware and firmware: the recorded units' and the oldest each platform
 * supports), on a fresh ShimmerPC each time, it prints:
 * <ul>
 * <li>VERSION_QUEUE device instructions: what readBtFwVersion queues ("-" for nothing);</li>
 * <li>VERSION device reply text: a reply to GET_BT_FW_VERSION_STR_COMMAND, the bytes after its
 * opcode ([length][text]), read as the driver's IO thread reads it (processResponseCommand with
 * BT_FW_VERSION_STR_RESPONSE), and the text the driver keeps (getBtModuleVersionReceived) as the
 * hex of its UTF-8 bytes;</li>
 * <li>MAC configuration first mac result: a configuration from config_write_devices.txt (each
 * recorded unit's own, and the variants on other boards), with bytes 0-5 (first) and 224-229 (mac)
 * as given (hex), parsed as connecting parses it (configBytesParse), and the MAC the driver takes
 * from it (getMacIdFromInfoMem; "-" for none: the driver parses nothing of a configuration whose
 * bytes 0-5 are all 0xFF);</li>
 * <li>LED_QUEUE device instructions: what toggleLed queues;</li>
 * <li>LED_STATUS device byte supported on: status byte 0 parsed (parseStatusByte), whether the
 * driver reads the red LED from it (isSupportedRedLedStateInStatus), and whether it then takes the
 * LED to be on (mIsRedLedOn);</li>
 * <li>TIMEOUT device command streaming lost left: the command sent by an initialised driver,
 * streaming (1) or not (0), and its ACK timer fired (checkForAckOrRespTask) as when no reply
 * comes; whether the driver then lost the connection (1) or kept it (0), and the instructions
 * left. UPD_SDLOG_CFG_COMMAND (0x9C), which the driver never sends itself, is queued by hand.</li>
 * </ul>
 *
 * <pre>
 * java -cp &lt;the driver's classpath&gt;;. BtVersionMacLedReference tests/data/config_write_devices.txt
 * </pre>
 *
 * Hex is lowercase; the MAC is printed as the driver gives it.
 */
public class BtVersionMacLedReference {

	static final byte BT_FW_VERSION_STR_RESPONSE = (byte) 0xA2;

	/** name hardware major minor internal */
	static final String[][] DEVICES = {
			{ "shimmer3_v1.01.003", "3", "1", "1", "3" },
			{ "shimmer3_v1.01.009", "3", "1", "1", "9" },
			{ "shimmer3r_v0.00.001", "10", "0", "0", "1" },
			{ "shimmer3r_v1.01.016", "10", "1", "1", "16" },
	};

	/**
	 * The replies' text: the two recorded units' (an RN4678's banner ending in CR LF, and a
	 * Shimmer3R's), each module's banner as the Java table has it (an RN41's and RN42's with their
	 * line break, an RN4678's with trailing spaces), a Shimmer3R's, nothing, spaces, a NUL
	 * inside and at the end, text the table does not know, and bytes that are not ASCII: valid
	 * UTF-8, then sequences UTF-8 does not allow (a lone continuation byte, one cut short, an
	 * overlong NUL, a surrogate whole and cut short, past U+10FFFF, 0xFF), and every byte from 0x80
	 * to 0xFF.
	 */
	static final String[] REPLIES = {
			hex("RN4678 V1.00.5 11/15/2016 (c)Microchip Technology Inc\r\n"),
			hex("CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1"),
			hex("Ver 4.77 05/12/09 \r\n(c) Roving Networks"),
			hex("Ver 4.77 RN-42 01/05/10 \r\n(c) Roving Networks"),
			hex("Ver 6.15 04/26/2013\r\n(c) Roving Networks"),
			hex("RN4678 V1.22 12/08/2020 (c)Microchip Technology Inc   "),
			hex("RN4678 V1.23 06/30/2021 (c)Microchip Technology Inc"),
			hex("CYW20820 app=v01.04.18.18, stack=0x00000000, protocol=0x0000, hardware=0x00"),
			hex("CYW20820 app=v01.04.16.16"),
			"",
			hex("   "),
			hex("RN4678 V1.23") + "00" + hex(" 06/30/2021"),
			hex("RN4678 V1.23") + "0000000000",
			hex("RN9999 V9.9 (c)Someone"),
			"c3a9" + hex("t") + "e282ac" + "f09f9880",
			"80" + hex("a") + "bf",
			hex("x") + "e282" + hex("y") + "c3",
			"c080" + "eda080" + "f4908080" + "ff" + "fe",
			"e0" + "80af" + "f0" + "808080",
			"eda080" + hex("a") + "eda0" + hex("b") + "edbfbf" + "ed9fbf" + "eda0",
			"f09f98" + hex("c") + "f09f" + hex("d") + "e282",
			allHighBytes(),
	};

	/** Bytes 224-229: the configuration's own (null), another, unprovisioned (0xFF), zero, and mixed. */
	static final String[] MACS = { null, "2601140185b8", "ffffffffffff", "000000000000", "abcdef012345",
			"ffffffffff00", "00ffffffffff" };

	static final int[] STATUS = { 0x00, 0x80, 0x7f, 0xff, 0x24, 0xa4 };

	/** TOGGLE_LED_COMMAND, GET_BT_FW_VERSION_STR_COMMAND and UPD_SDLOG_CFG_COMMAND. */
	static final byte[] COMMANDS = { 0x06, (byte) 0xA1, (byte) 0x9C };

	/** A ShimmerPC whose protected parts the reference reaches. */
	static class Probe extends ShimmerPC {
		/** The bytes the driver reads next (readBytes), in place of the port. */
		final ArrayDeque<Byte> port = new ArrayDeque<>();
		boolean lost;

		Probe(String[] d) {
			setShimmerVersionObjectAndCreateSensorMap(new ShimmerVerObject(Integer.parseInt(d[1]), FW_ID.LOGANDSTREAM,
					Integer.parseInt(d[2]), Integer.parseInt(d[3]), Integer.parseInt(d[4])));
		}

		List<byte[]> instructions() {
			return getListofInstructions();
		}

		@Override
		protected void connectionLost() {
			lost = true;
		}

		@Override
		protected void clearSerialBuffer() {
		}

		/** The IO thread sending the first instruction (processNextInstruction), without the port. */
		void send() {
			mCurrentCommand = getListofInstructions().get(0)[0];
			mWaitForAck = true;
			mWaitForResponse = false;
		}

		/** The ACK timer firing (checkForAckOrRespTask.run), as it does when no reply comes. */
		void timeout() throws Exception {
			Class<?> task = Class.forName("com.shimmerresearch.bluetooth.ShimmerBluetooth$checkForAckOrRespTask");
			Constructor<?> make = task.getDeclaredConstructor(ShimmerBluetooth.class);
			make.setAccessible(true);
			((TimerTask) make.newInstance(this)).run();
		}

		@Override
		protected byte[] readBytes(int n) {
			if (port.size() < n) {
				return null;
			}
			byte[] b = new byte[n];
			for (int i = 0; i < n; i++) {
				b[i] = port.poll();
			}
			return b;
		}

		/** A reply whose opcode the IO thread has read, handed on as it hands it on. */
		void reply(byte opcode, byte[] rest) throws Exception {
			for (byte b : rest) {
				port.add(b);
			}
			Method m = Class.forName("com.shimmerresearch.bluetooth.ShimmerBluetooth")
					.getDeclaredMethod("processResponseCommand", byte.class);
			m.setAccessible(true);
			m.invoke(this, opcode);
		}

		void status(int b) {
			parseStatusByte(new byte[] { (byte) b });
		}

		boolean redLedOn() {
			return mIsRedLedOn;
		}
	}

	public static void main(String[] args) throws Exception {
		for (String[] d : DEVICES) {
			Probe p = new Probe(d);
			p.readBtFwVersion();
			System.out.println("VERSION_QUEUE " + d[0] + " " + instructions(p));
		}
		for (String[] d : DEVICES) {
			for (String text : REPLIES) {
				byte[] t = unhex(text);
				byte[] reply = new byte[1 + t.length];
				reply[0] = (byte) t.length;
				System.arraycopy(t, 0, reply, 1, t.length);
				Probe p = new Probe(d);
				p.reply(BT_FW_VERSION_STR_RESPONSE, reply);
				String received = p.getBtFwVerDetails().getBtModuleVersionReceived();
				System.out.println("VERSION " + d[0] + " " + hex(reply) + " "
						+ hex(received.getBytes(StandardCharsets.UTF_8)));
			}
		}
		for (String line : Files.readAllLines(Paths.get(args[0]))) {
			if (line.trim().isEmpty() || line.startsWith("#")) {
				continue;
			}
			String[] f = line.trim().split("\\s+");
			if (f[0].endsWith("_all") || f[0].endsWith("_none")) {
				continue;
			}
			String[] d = { f[0] + "_v" + f[2] + "." + f[3] + "." + f[4], f[1], f[2], f[3], f[4] };
			for (boolean blank : new boolean[] { false, true }) {
				for (String mac : MACS) {
					byte[] config = unhex(f[8]);
					if (mac != null) {
						System.arraycopy(unhex(mac), 0, config, 224, 6);
					}
					if (blank) {
						Arrays.fill(config, 0, 6, (byte) 0xFF);
					}
					ShimmerPC shimmer = new Probe(d);
					shimmer.setExpansionBoardDetailsAndCreateSensorMap(new ExpansionBoardDetails(Integer.parseInt(f[5]),
							Integer.parseInt(f[6]), Integer.parseInt(f[7])));
					shimmer.configBytesParse(config);
					String result = shimmer.getMacIdFromInfoMem();
					System.out.println("MAC " + f[0] + " " + hex(Arrays.copyOfRange(config, 0, 6)) + " "
							+ hex(Arrays.copyOfRange(config, 224, 230)) + " " + (result.isEmpty() ? "-" : result));
				}
			}
		}
		for (String[] d : DEVICES) {
			Probe p = new Probe(d);
			p.toggleLed();
			System.out.println("LED_QUEUE " + d[0] + " " + instructions(p));
			for (int b : STATUS) {
				Probe s = new Probe(d);
				s.status(b);
				System.out.println("LED_STATUS " + d[0] + " " + String.format("%02x", b) + " "
						+ bit(s.isSupportedRedLedStateInStatus()) + " " + bit(s.redLedOn()));
			}
		}
		for (String[] d : DEVICES) {
			for (byte command : COMMANDS) {
				for (boolean streaming : new boolean[] { false, true }) {
					Probe p = new Probe(d);
					p.setIsInitialised(true);
					p.setIsStreaming(streaming);
					p.instructions().add(new byte[] { command });
					p.send();
					p.timeout();
					p.stopAllTimers();
					System.out.println("TIMEOUT " + d[0] + " " + String.format("%02x", command) + " " + bit(streaming) + " "
							+ bit(p.lost) + " " + p.instructions().size());
				}
			}
		}
		System.exit(0);
	}

	static String allHighBytes() {
		StringBuilder sb = new StringBuilder();
		for (int b = 0x80; b <= 0xFF; b++) {
			sb.append(String.format("%02x", b));
		}
		return sb.toString();
	}

	static String instructions(Probe p) {
		StringBuilder sb = new StringBuilder();
		for (byte[] i : p.instructions()) {
			if (sb.length() > 0) {
				sb.append(' ');
			}
			sb.append(hex(i));
		}
		return sb.length() == 0 ? "-" : sb.toString();
	}

	static String bit(boolean b) {
		return b ? "1" : "0";
	}

	static String hex(String s) {
		return hex(s.getBytes(StandardCharsets.ISO_8859_1));
	}

	static String hex(byte[] b) {
		StringBuilder sb = new StringBuilder();
		for (byte x : b) {
			sb.append(String.format("%02x", x & 0xFF));
		}
		return sb.toString();
	}

	static byte[] unhex(String s) {
		byte[] b = new byte[s.length() / 2];
		for (int i = 0; i < b.length; i++) {
			b[i] = (byte) Integer.parseInt(s.substring(2 * i, 2 * i + 2), 16);
		}
		return b;
	}
}
