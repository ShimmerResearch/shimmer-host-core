import java.nio.file.Files;
import java.nio.file.Paths;

import com.shimmerresearch.driverUtilities.ExpansionBoardDetails;
import com.shimmerresearch.driverUtilities.ShimmerVerDetails.FW_ID;
import com.shimmerresearch.driverUtilities.ShimmerVerObject;
import com.shimmerresearch.pcDriver.ShimmerPC;

/**
 * The configuration bytes the Java driver generates to write to a device, as the reference for
 * shimmer-logandstream's configuration writes (DEV-1256).
 *
 * For each device configuration in the input file, and each sampling rate, it builds the driver's
 * model as connecting would (the hardware and firmware version, the expansion board, then
 * configBytesParse of the bytes the device holds), changes the sampling rate as
 * writeShimmerAndSensorsSamplingRate does (setShimmerAndSensorsSamplingRate), and prints what
 * configBytesGenerate(true) makes of it: the bytes writeConfigBytes sends.
 *
 * <pre>
 * java -cp &lt;the driver's classpath&gt;;. ConfigWriteReference tests/data/config_write_devices.txt
 * </pre>
 *
 * Each output line: "REF", the device's name, the rate asked for, the rate the driver set, and the
 * 384 bytes in hex. The driver prints its own messages too; take the REF lines.
 */
public class ConfigWriteReference {

	static final double[] RATES = { 1, 1.5, 3, 7.5, 10, 12.5, 13.1072, 15, 20, 25, 25.6, 30, 50, 51.2, 60, 75,
			100, 102.4, 120, 128, 200, 204.8, 240, 256, 400, 480, 500, 512, 800, 960, 1000, 1024, 1600, 1920, 2048,
			4000 };

	public static void main(String[] args) throws Exception {
		for (String line : Files.readAllLines(Paths.get(args[0]))) {
			if (line.trim().isEmpty() || line.startsWith("#")) {
				continue;
			}
			String[] f = line.trim().split("\\s+");
			for (double rate : RATES) {
				ShimmerPC shimmer = device(f);
				shimmer.setShimmerAndSensorsSamplingRate(rate);
				byte[] bytes = shimmer.configBytesGenerate(true);
				System.out.println("REF " + f[0] + " " + rate + " " + shimmer.getSamplingRateShimmer() + " " + hex(bytes));
			}
		}
	}

	/** name hardware major minor internal boardId boardRev boardSpecial configHex */
	static ShimmerPC device(String[] f) {
		ShimmerPC shimmer = new ShimmerPC();
		shimmer.setShimmerVersionObjectAndCreateSensorMap(new ShimmerVerObject(Integer.parseInt(f[1]), FW_ID.LOGANDSTREAM,
				Integer.parseInt(f[2]), Integer.parseInt(f[3]), Integer.parseInt(f[4])));
		shimmer.setExpansionBoardDetailsAndCreateSensorMap(
				new ExpansionBoardDetails(Integer.parseInt(f[5]), Integer.parseInt(f[6]), Integer.parseInt(f[7])));
		shimmer.configBytesParse(unhex(f[8]));
		return shimmer;
	}

	static byte[] unhex(String s) {
		byte[] b = new byte[s.length() / 2];
		for (int i = 0; i < b.length; i++) {
			b[i] = (byte) Integer.parseInt(s.substring(2 * i, 2 * i + 2), 16);
		}
		return b;
	}

	static String hex(byte[] b) {
		StringBuilder sb = new StringBuilder();
		for (byte x : b) {
			sb.append(String.format("%02x", x & 0xFF));
		}
		return sb.toString();
	}
}
