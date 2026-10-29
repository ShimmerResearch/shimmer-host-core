import java.nio.file.Files;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;

import com.shimmerresearch.driver.calibration.CalibDetails;
import com.shimmerresearch.driver.calibration.CalibDetails.CALIB_READ_SOURCE;
import com.shimmerresearch.driver.calibration.CalibDetailsKinematic;
import com.shimmerresearch.driverUtilities.ExpansionBoardDetails;
import com.shimmerresearch.driverUtilities.ShimmerVerDetails.FW_ID;
import com.shimmerresearch.driverUtilities.ShimmerVerObject;
import com.shimmerresearch.driverUtilities.UtilShimmer;
import com.shimmerresearch.pcDriver.ShimmerPC;

/**
 * The calibrations the Java driver writes, as the reference for shimmer-logandstream's calibration
 * writes (DEV-1256): the calibration dump (ShimmerDevice.calibByteDumpGenerate), the calibration
 * blocks of the configuration bytes (configBytesGenerate), and the real-time clock's encoding.
 *
 * For each device configuration in the input files it builds the driver's model as connecting
 * would (the hardware and firmware version, the expansion board, configBytesParse of the bytes the
 * device holds, then calibByteDumpParse of a calibration dump crafted for it), and prints:
 * <ul>
 * <li>DUMPIN: the crafted dump: a dated record for two of every three sensors and ranges (one with
 * the extremes an i16 and an i8 hold, one with a negative sensitivity, one undated), an all-0xFF
 * record, and one for a sensor the device does not have;</li>
 * <li>BASE: what calibByteDumpGenerate makes of the model then, and the configuration bytes 34-174
 * (its calibration blocks) that configBytesGenerate(true) makes;</li>
 * <li>SET: for each sensor and range in turn, on a fresh model, the calibration set with
 * CalibDetailsKinematic.setCurrentValues (nudged), and the dump and configuration bytes 34-174 the
 * driver then makes; the values cycle through four sets: plain, halves and ties, out of range, and
 * negative;</li>
 * <li>OFFSET: for every other sensor and range, on a fresh model, the offset replaced as the gyro's
 * on-the-fly calibration replaces it (updateCurrentOffsetVector, not nudged), and the dump;</li>
 * <li>RTC: milliseconds to the clock's ticks (convertMilliSecondsToShimmerRtcDataBytesLSB) and
 * back (convertShimmerRtcDataBytesToMilliSecondsLSB); RWC: ticks as GET_RWC's reply carries them,
 * to milliseconds as ShimmerBluetooth takes RWC_RESPONSE.</li>
 * </ul>
 *
 * <pre>
 * java -cp &lt;the driver's classpath&gt;;. CalibWriteReference tests/data/config_write_devices.txt tests/data/calib_write_devices.txt
 * </pre>
 *
 * Only the first device of each board and set of ranges is used (the _all and _none variants
 * differ in their enabled sensors alone). Hex is lowercase; doubles are Double.toString's.
 */
public class CalibWriteReference {

	static final String[] SKIP = { "_all", "_none" };

	public static void main(String[] args) throws Exception {
		for (String file : args) {
			for (String line : Files.readAllLines(Paths.get(file))) {
				if (line.trim().isEmpty() || line.startsWith("#")) {
					continue;
				}
				String[] f = line.trim().split("\\s+");
				if (f[0].endsWith(SKIP[0]) || f[0].endsWith(SKIP[1])) {
					continue;
				}
				device(f);
			}
		}
		rtc();
	}

	static void device(String[] f) {
		byte[] dump = craftedDump(model(f, null));
		String name = f[0];
		System.out.println("DUMPIN " + name + " " + hex(dump));
		ShimmerPC base = model(f, dump);
		System.out.println("BASE " + name + " " + hex(base.calibByteDumpGenerate()) + " " + blocks(base));

		List<int[]> keys = keys(base);
		for (int j = 0; j < keys.size(); j++) {
			int sensor = keys.get(j)[0], range = keys.get(j)[1];
			ShimmerPC s = model(f, dump);
			CalibDetailsKinematic c = calibration(s, sensor, range);
			double[] v = values(j % 4, c);
			c.setCurrentValues(new double[][] { { v[0] }, { v[1] }, { v[2] } },
					new double[][] { { v[3], 0, 0 }, { 0, v[4], 0 }, { 0, 0, v[5] } },
					new double[][] { { v[6], v[7], v[8] }, { v[9], v[10], v[11] }, { v[12], v[13], v[14] } }, true);
			StringBuilder sb = new StringBuilder("SET " + name + " " + sensor + " " + range);
			for (double x : v) {
				sb.append(" ").append(Double.toString(x));
			}
			System.out.println(sb + " " + hex(s.calibByteDumpGenerate()) + " " + blocks(s));
		}

		for (int j = 0; j < keys.size(); j += 2) {
			int sensor = keys.get(j)[0], range = keys.get(j)[1];
			ShimmerPC s = model(f, dump);
			double[] v = (j / 2) % 2 == 0 ? new double[] { 12.7, -34.5, 0.99 } : new double[] { -12.7, 34.999, -0.5 };
			calibration(s, sensor, range).updateCurrentOffsetVector(v[0], v[1], v[2]);
			System.out.println("OFFSET " + name + " " + sensor + " " + range + " " + v[0] + " " + v[1] + " " + v[2] + " "
					+ hex(s.calibByteDumpGenerate()));
		}
	}

	/** The four sets of values, against the calibration's defaults. */
	static double[] values(int set, CalibDetailsKinematic c) {
		double[][] s = c.getDefaultSensitivityMatrix();
		double[][] a = c.getDefaultAlignmentMatrix();
		switch (set) {
		case 0: // plain: whole offsets, sensitivities a little off, alignment a little skewed
			return new double[] { 12, -34, 56, s[0][0] * 1.01, s[1][1] * 0.99, s[2][2] * 1.005,
					a[0][0] * 0.98, a[0][1] + 0.013, a[0][2] - 0.021,
					a[1][0] + 0.004, a[1][1] * 0.97, a[1][2] + 0.1,
					a[2][0] - 0.05, a[2][1] + 0.333, a[2][2] * 0.991 };
		case 1: // halves and ties, which BigDecimal rounds half up from the exact double
			return new double[] { 12.7, -34.5, 0.5, s[0][0] + 0.5, s[1][1] + 0.005, s[2][2] + 0.125,
					0.995, -0.005, 0.125, -0.125, 0.135, 0.145, 2.675, -1.005, 0.0 };
		case 2: // beyond what the record holds
			return new double[] { 40000, -40000, 32767.6, 1e6, -1e6, 32767.5,
					1.5, -2, 1.27, -1.28, 1.275, -1.285, Double.POSITIVE_INFINITY, Double.NEGATIVE_INFINITY, 0 };
		default: // negative, and negative zero
			return new double[] { -0.4, -0.6, -0.0, -s[0][0], s[1][1], -0.0,
					-a[0][0], -a[0][1], -a[0][2], -a[1][0], -a[1][1], -a[1][2], -a[2][0], -a[2][1], -a[2][2] };
		}
	}

	/**
	 * A dump for this device's model: for two of every three of its sensors and ranges a record with
	 * values of its own, dated; then an all-0xFF record for the first, and one for sensor 99.
	 */
	static byte[] craftedDump(ShimmerPC s) {
		List<Byte> d = new ArrayList<Byte>();
		for (byte b : s.getShimmerVerObject().generateVersionByteArrayNew()) {
			d.add(b);
		}
		long t0 = 1790960000000L * 32768 / 1000;
		List<int[]> keys = keys(s);
		for (int k = 0; k < keys.size(); k++) {
			if (k % 3 == 2) {
				continue;
			}
			CalibDetailsKinematic c = calibration(s, keys.get(k)[0], keys.get(k)[1]);
			double scale = c.getSensitivityScaleFactor();
			double[][] ds = c.getDefaultSensitivityMatrix();
			double[][] da = c.getDefaultAlignmentMatrix();
			int[] offset = k == 0 ? new int[] { -32768, 32767, 0 } : new int[] { 37 * k - 500, 300 - 11 * k, 2047 + 3 * k };
			byte[] r = new byte[21];
			for (int i = 0; i < 3; i++) {
				int sens = (int) Math.round(ds[i][i] * scale) + k;
				if (k == 1) {
					sens = -sens;
				}
				r[2 * i] = (byte) (offset[i] >> 8);
				r[2 * i + 1] = (byte) offset[i];
				r[6 + 2 * i] = (byte) (sens >> 8);
				r[7 + 2 * i] = (byte) sens;
				for (int j = 0; j < 3; j++) {
					int v = (int) Math.round(da[i][j] * 100) + ((3 * i + j + k) % 5) - 2;
					r[12 + 3 * i + j] = (byte) Math.max(-128, Math.min(127, v));
				}
			}
			if (k == 0) {
				r[12] = (byte) -128;
				r[16] = (byte) 127;
			}
			long ticks = k == 3 ? 0 : t0 + 1000003L * k;
			addRecord(d, keys.get(k)[0], keys.get(k)[1], ticks, r);
		}
		byte[] blank = new byte[21];
		Arrays.fill(blank, (byte) 0xFF);
		addRecord(d, keys.get(0)[0], keys.get(0)[1], t0 + 77, blank);
		addRecord(d, 99, 0, t0 + 78, new byte[21]);
		byte[] out = new byte[d.size() + 2];
		out[0] = (byte) d.size();
		out[1] = (byte) (d.size() >> 8);
		for (int i = 0; i < d.size(); i++) {
			out[i + 2] = d.get(i);
		}
		return out;
	}

	static void addRecord(List<Byte> d, int sensor, int range, long ticks, byte[] record) {
		d.add((byte) sensor);
		d.add((byte) (sensor >> 8));
		d.add((byte) range);
		d.add((byte) record.length);
		for (int i = 0; i < 8; i++) {
			d.add((byte) (ticks >> (8 * i)));
		}
		for (byte b : record) {
			d.add(b);
		}
	}

	static void rtc() {
		long[] ms = { 0, 1, 31, 124, 125, 999, 1000, 1754820000123L, 1790960000000L, 1790960000001L, 1790960000999L,
				4102444800000L, -1, -1000 };
		for (long m : ms) {
			byte[] ticks = UtilShimmer.convertMilliSecondsToShimmerRtcDataBytesLSB(m);
			System.out.println("RTC " + m + " " + hex(ticks) + " " + UtilShimmer.convertShimmerRtcDataBytesToMilliSecondsLSB(ticks));
		}
		long[] ticks = { 0, 1, 32, 33, 32767, 32768, 0x0102030405060708L, 1790960000000L * 32768 / 1000,
				1790960000000L * 32768 / 1000 + 1, Long.MAX_VALUE, -1 };
		for (long t : ticks) {
			byte[] le = new byte[8];
			for (int i = 0; i < 8; i++) {
				le[i] = (byte) (t >> (8 * i));
			}
			// ShimmerBluetooth.processResponseCommand, RWC_RESPONSE
			byte[] responseData = Arrays.copyOf(le, 8);
			org.apache.commons.lang3.ArrayUtils.reverse(responseData);
			long responseTime = (long) (((double) (java.nio.ByteBuffer.wrap(responseData).getLong()) / 32.768));
			System.out.println("RWC " + hex(le) + " " + responseTime);
		}
	}

	/** name hardware major minor internal boardId boardRev boardSpecial configHex, then a dump if any. */
	static ShimmerPC model(String[] f, byte[] dump) {
		ShimmerPC shimmer = new ShimmerPC();
		shimmer.setShimmerVersionObjectAndCreateSensorMap(new ShimmerVerObject(Integer.parseInt(f[1]), FW_ID.LOGANDSTREAM,
				Integer.parseInt(f[2]), Integer.parseInt(f[3]), Integer.parseInt(f[4])));
		shimmer.setExpansionBoardDetailsAndCreateSensorMap(
				new ExpansionBoardDetails(Integer.parseInt(f[5]), Integer.parseInt(f[6]), Integer.parseInt(f[7])));
		shimmer.configBytesParse(unhex(f[8]));
		if (dump != null) {
			shimmer.calibByteDumpParse(dump, CALIB_READ_SOURCE.RADIO_DUMP);
		}
		return shimmer;
	}

	/** Every (sensor ID, range) the model has a calibration for, in the dump's order. */
	static List<int[]> keys(ShimmerPC s) {
		List<int[]> keys = new ArrayList<int[]>();
		TreeMap<Integer, TreeMap<Integer, CalibDetails>> all = s.getMapOfSensorCalibrationAll();
		for (Map.Entry<Integer, TreeMap<Integer, CalibDetails>> e : all.entrySet()) {
			for (Integer range : e.getValue().keySet()) {
				keys.add(new int[] { e.getKey(), range });
			}
		}
		return keys;
	}

	static CalibDetailsKinematic calibration(ShimmerPC s, int sensor, int range) {
		return (CalibDetailsKinematic) s.getMapOfSensorCalibrationAll().get(sensor).get(range);
	}

	/** Configuration bytes 34-174, the calibration blocks, as configBytesGenerate(true) makes them. */
	static String blocks(ShimmerPC s) {
		return hex(Arrays.copyOfRange(s.configBytesGenerate(true), 34, 175));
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
