import java.io.FileDescriptor;
import java.io.FileOutputStream;
import java.io.OutputStream;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

import com.shimmerresearch.driver.Configuration.COMMUNICATION_TYPE;
import com.shimmerresearch.driver.FormatCluster;
import com.shimmerresearch.driver.ObjectCluster;
import com.shimmerresearch.driverUtilities.ExpansionBoardDetails;
import com.shimmerresearch.driverUtilities.ShimmerVerDetails.FW_ID;
import com.shimmerresearch.driverUtilities.ShimmerVerObject;
import com.shimmerresearch.sensors.AbstractSensor.SENSORS;
import com.shimmerresearch.verisense.VerisenseDevice;
import com.shimmerresearch.verisense.payloaddesign.CRC16CCITT;
import com.shimmerresearch.verisense.payloaddesign.DataBlockDetails;
import com.shimmerresearch.verisense.payloaddesign.DataBlockDetails.DATABLOCK_SENSOR_ID;
import com.shimmerresearch.verisense.payloaddesign.UtilCsvSplitting;
import com.shimmerresearch.verisense.sensors.SensorGSRVerisense;
import com.shimmerresearch.verisense.sensors.SensorGSRVerisense.GSR_RANGE;

/**
 * The Verisense data blocks as the Java driver decodes them while streaming, as the reference for
 * shimmer-logandstream's verisense::data_block (DEV-1381).
 *
 * <pre>
 * java -cp &lt;the driver's classpath&gt;;. VerisenseDataReference
 * </pre>
 *
 * Each case is a board, a firmware and an operational configuration, and the stream payloads a
 * device so configured sends (STREAMING responses: the data block, the 16 LED-current bytes a
 * first-generation PPG block carries, and the CRC). The driver's device is set up as connecting
 * sets it up (the production configuration's versions, sensorAndConfigMapsCreate, configBytesParse
 * of the operational configuration, BLUETOOTH), and each payload goes through what
 * eventNewPacket does: parseDataBlockMetaData(payload, time), which counts the minutes from the
 * ticks, then parseDataBlockData from byte 4. The driver reads some settings from the wrong bits of
 * the operational configuration, or not at all; there the case sets the driver's sensor to the
 * firmware's setting after the parse (a FIX line, with what the driver had read), so that what is
 * compared is its decoding. The second-generation sensors (the LSM6DSV and its mag, the ambient
 * light and the skin temperature) the driver configures only from a payload header: those cases set
 * the device up from a payload header holding the same settings, as the file parser does (SD).
 *
 * Output, tab-separated:
 * <ul>
 * <li>CASE name hardware revision major minor internal path config_hex [header_hex]</li>
 * <li>FIX name setting driver_value firmware_value</li>
 * <li>BLOCK name index payload_hex</li>
 * <li>ERROR name index exception: the driver's parse threw</li>
 * <li>END name index sample_count end_time_ms: the block's end time</li>
 * <li>COLUMNS name index channel|format|units...: the channels and formats of the samples after it,
 * in the order the driver added them (the timestamp, its plot and the DERIVED copies left out)</li>
 * <li>SAMPLE name index sample time_ms value...: each sample the driver made. Values are
 * Double.toString's, which parse back to the same double.</li>
 * <li>WINDOW name sensor_key min max: the sampling-rate limits UtilCsvSplitting holds for each
 * sensor (calculateSamplingRateLimits, or seedSlowSensorGapWindow for the slow sensors)</li>
 * <li>CONTINUOUS name index 0|1: whether isSamplingRateOutsideOfLimits judges the block continuous
 * with the sensor's block before it (the block's own, as isDataBlockContinuous calls it)</li>
 * </ul>
 */
public class VerisenseDataReference {

	static PrintStream out;
	static final COMMUNICATION_TYPE BT = COMMUNICATION_TYPE.BLUETOOTH;
	static final COMMUNICATION_TYPE SD = COMMUNICATION_TYPE.SD;
	static final int TICKS_PER_MINUTE = 60 * 32768;
	static long seed = 0x5EEDL;

	public static void main(String[] args) throws Exception {
		out = new PrintStream(new FileOutputStream(FileDescriptor.out), true, "UTF-8");
		// The driver prints its own messages; keep them out of the reference.
		System.setOut(new PrintStream(new OutputStream() {
			@Override
			public void write(int b) {
			}
		}));
		System.setErr(System.out);

		out.println("# The Verisense data blocks as the Java driver decodes them while streaming (DEV-1381): for each");
		out.println("# board, firmware and operational configuration, the stream payloads and the samples");
		out.println("# parseDataBlockMetaData and parseDataBlockData make of them, every channel and format, each value as");
		out.println("# its double's bits; the sampling-rate limits UtilCsvSplitting holds for each sensor, and whether it");
		out.println("# judges each block continuous with the one before. FIX lines set a sensor the driver misreads to the");
		out.println("# firmware's setting (the driver's value first).");
		out.println("# tools/java-reference/VerisenseDataReference.java, Shimmer-Java-Android-API master at ee43fbd9.");
		out.println("# Tab-separated.");
		out.println("# CASE name hardware revision major minor internal bt|sd config_hex [header_hex]");
		out.println("# FIX name setting driver firmware");
		out.println("# BLOCK name index payload_hex");
		out.println("# ERROR name index exception");
		out.println("# END name index samples end_ms");
		out.println("# COLUMNS name index channel|format|units... (before a block's first sample, and when they change)");
		out.println("# SAMPLE name index sample time_ms value...");
		out.println("# WINDOW name sensor_id sensor min_bits max_bits");
		out.println("# CONTINUOUS name index 0|1");

		lis2dw12();
		lsm6ds3();
		adc();
		ppg();
		lsm6dsv();
		light();
		skinTemperature();
		refused();
		hosts();
	}

	// --- The cases ---------------------------------------------------------------------------------

	/** The LIS2DW12 at each range, and at each rate code in each mode. */
	static void lis2dw12() throws Exception {
		for (int range = 0; range < 4; range++) {
			byte[] op = op(72);
			op[1] = (byte) 0x98; // accel1, Bluetooth, USB
			op[5] = (byte) ((5 << 4) | (1 << 2)); // 100 Hz, high-performance
			op[6] = (byte) (range << 4);
			lis2dw12Case("lis2dw12_range" + range, 61, 4, op, 100.0, 2, 1);
		}
		for (int mode = 0; mode < 2; mode++) {
			for (int code : new int[] { 0, 1, 2, 3, 9, 10 }) {
				byte[] op = op(72);
				op[1] = (byte) 0x98;
				op[5] = (byte) ((code << 4) | (mode << 2));
				op[6] = (byte) (1 << 4);
				double hz = mode == 1 ? new double[] { 0, 12.5, 12.5, 25, 50, 100, 200, 400, 800, 1600, 1600, 1600 }[code]
						: new double[] { 0, 1.6, 12.5, 25, 50, 100, 200, 200, 200, 200, 200, 200 }[code];
				lis2dw12Case("lis2dw12_" + (mode == 1 ? "hp" : "lp") + code, 62, 0, op, hz, 1, 0);
			}
		}
		// Single conversion (mode 2), which the driver takes as high-performance.
		byte[] op = op(72);
		op[1] = (byte) 0x98;
		op[5] = (byte) ((4 << 4) | (2 << 2));
		lis2dw12Case("lis2dw12_single_conversion", 64, 1, op, 50.0, 1, 0);
	}

	static void lis2dw12Case(String name, int hw, int rev, byte[] op, double hz, int blocks, int skip) throws Exception {
		List<byte[]> payloads = new ArrayList<byte[]>();
		long[] ticks = ticks(blocks, 32, hz, skip);
		for (int i = 0; i < blocks; i++) {
			payloads.add(payload(2, ticks[i], fields16(32 * 3), null));
		}
		run(name, hw, rev, 1, 2, 110, op, null, payloads, null);
	}

	/** The LSM6DS3: its accel and gyro at each range, each alone, at FIFO rates, on the boards and
	 * firmware that have it. */
	static void lsm6ds3() throws Exception {
		int[][] ranges = { { 0, 0 }, { 1, 1 }, { 2, 2 }, { 3, 3 } };
		for (int[] r : ranges) {
			byte[] op = lsm6ds3Op(true, true, 4, r[0], r[1], 36);
			lsm6ds3Case("lsm6ds3_range" + r[0] + "_" + r[1], 62, 0, 1, 2, 110, op, 104.0, 12, 36);
		}
		lsm6ds3Case("lsm6ds3_gyro", 61, 4, 1, 2, 110, lsm6ds3Op(false, true, 1, 0, 2, 30), 12.5, 6, 30);
		lsm6ds3Case("lsm6ds3_accel", 61, 4, 1, 2, 110, lsm6ds3Op(true, false, 8, 3, 0, 30), 1666.0, 6, 30);
		for (int fifoRate : new int[] { 0, 2, 3, 5, 6, 7, 9, 10, 15 }) {
			double hz = new double[] { 0, 12.5, 26, 52, 104, 208, 416, 833, 1666, 1666, 1666, 1666, 1666, 1666, 1666, 1666 }[fifoRate];
			lsm6ds3Case("lsm6ds3_fifo_rate" + fifoRate, 63, 1, 1, 2, 110, lsm6ds3Op(true, true, fifoRate, 1, 1, 24), hz, 12, 24);
		}
		// A first-generation board on second-generation firmware: the driver makes an LSM6DSV of it.
		lsm6ds3Case("lsm6ds3_gen2_firmware", 62, 0, 2, 1, 3, lsm6ds3Op(true, true, 4, 0, 1, 36), 104.0, 12, 36);
	}

	static byte[] lsm6ds3Op(boolean accel, boolean gyro, int fifoRate, int accelRange, int gyroRange, int fifoWords) {
		byte[] op = op(72);
		op[1] = (byte) ((accel ? 0x40 : 0) | (gyro ? 0x20 : 0) | 0x18);
		op[10] = (byte) (fifoWords & 0xFF);
		op[11] = (byte) ((fifoWords >> 8) & 0x0F);
		op[12] = (byte) 0x09; // no decimation, either sensor
		op[13] = (byte) ((fifoRate << 3) | 0x06); // continuous mode
		op[14] = (byte) ((4 << 4) | (accelRange << 2));
		op[15] = (byte) ((4 << 4) | (gyroRange << 2));
		return op;
	}

	static void lsm6ds3Case(String name, int hw, int rev, int major, int minor, int internal, byte[] op, double hz, int packet, int fifoWords)
			throws Exception {
		int bytes = fifoWords * 2;
		List<byte[]> payloads = new ArrayList<byte[]>();
		long[] ticks = ticks(2, bytes / packet, hz, 0);
		for (int i = 0; i < 2; i++) {
			payloads.add(payload(3, ticks[i], fields16(bytes / 2), null));
		}
		run(name, hw, rev, major, minor, internal, op, null, payloads, null);
	}

	/** The ADC block: the battery, the GSR at each range and the charging voltage, on each board. */
	static void adc() throws Exception {
		// The GSR+ (SR62): the Shimmer3's front end; the battery behind a divider and the charger's
		// status in its word.
		for (int range = 0; range <= 4; range++) {
			adcCase("gsr_sr62_range" + range, 62, 0, 1, 2, 110, true, range, false, 19, gsrWords(range, 683, true));
		}
		// The Pulse+ (SR68) from revision 5, and the second-generation boards: the other front end.
		for (int range = 0; range <= 4; range++) {
			adcCase("gsr_sr68_range" + range, 68, 5, 1, 2, 110, true, range, false, 23, gsrWords(range, 1138, true));
		}
		adcCase("gsr_sr61_5_auto", 61, 5, 2, 0, 4, true, 4, false, 23, gsrWords(4, 1138, true));
		adcCase("gsr_sr68_9_auto", 68, 9, 2, 1, 3, true, 4, false, 16, gsrWords(4, 1138, true));
		adcCase("gsr_sr68_9_range3", 68, 9, 2, 1, 3, true, 3, false, 16, gsrWords(3, 1138, true));
		// The GSR alone.
		adcCase("gsr_only_sr62", 62, 0, 1, 2, 110, false, 4, false, 23, gsrWords(4, 683, false));
		// The battery alone on each kind of board, at ADC rates from the fastest to the slowest.
		adcCase("battery_sr61_4", 61, 4, 1, 2, 110, true, -1, false, 1, batteryWords(96));
		adcCase("battery_sr64_1", 64, 1, 1, 2, 110, true, -1, false, 42, batteryWords(96));
		adcCase("battery_sr68_8", 68, 8, 1, 2, 110, true, -1, false, 28, batteryWords(96));
		adcCase("battery_sr61_5", 61, 5, 2, 0, 4, true, -1, false, 33, batteryWords(96));
		adcCase("battery_sr68_10", 68, 10, 2, 1, 3, true, -1, false, 10, batteryWords(96));
		adcCase("battery_sr62", 62, 0, 1, 2, 110, true, -1, false, 40, batteryWords(96));
		// The ADC's rate off.
		adcCase("battery_rate_off", 61, 4, 1, 2, 110, true, -1, false, 0, batteryWords(96));
		// An ADC rate code past the table, which the driver holds to its slowest.
		adcCase("battery_rate_past", 61, 4, 1, 2, 110, true, -1, false, 63, batteryWords(96));
		// The charging voltage on a Pulse+ SR68-8 from v1.02.119: a third word, which the driver
		// does not know.
		int[] words = new int[96];
		for (int i = 0; i < 32; i++) {
			words[3 * i] = batteryWords(96)[i];
			words[3 * i + 1] = gsrWords(4, 1138, false)[i];
			words[3 * i + 2] = (int) (random() & 0x0FFF);
		}
		adcCase("vprog_sr68_8", 68, 8, 1, 2, 119, true, 4, true, 19, words);
	}

	/** The battery's words: the voltage in bits 11-0, with the USB, charger and charger-pin bits
	 * above it in every combination. */
	static int[] batteryWords(int n) {
		int[] adc = { 0, 1, 2048, 2730, 3000, 4095, 1365, 2500 };
		int[] w = new int[n];
		for (int i = 0; i < n; i++) {
			int v = i < adc.length ? adc[i] : (int) (random() & 0x0FFF);
			w[i] = v | ((i % 16) << 12);
		}
		return w;
	}

	/** GSR words: the ADC code in bits 11-0 and, in auto-range, the range in bits 15-14; the codes
	 * around the front end's open-circuit limit on each range, then pseudo-random. Interleaved
	 * with the battery's words when it is on. */
	static int[] gsrWords(int range, int limit, boolean withBattery) {
		int[] codes = { 0, 1, limit - 4, limit - 1, limit, limit + 1, 1000, 1500, 2000, 3000, 4095, 2047 };
		int sets = withBattery ? 48 : 96;
		int[] battery = batteryWords(sets);
		int[] w = new int[96];
		for (int i = 0; i < sets; i++) {
			int code = i < codes.length * 4 ? codes[i % codes.length] : (int) (random() & 0x0FFF);
			int r = range == 4 ? (i / codes.length) % 4 : (int) (random() & 0x03);
			int word = code | (r << 14);
			if (withBattery) {
				w[2 * i] = battery[i];
				w[2 * i + 1] = word;
			} else {
				w[i] = word;
			}
		}
		return w;
	}

	static void adcCase(String name, int hw, int rev, int major, int minor, int internal, boolean battery, int gsrRange,
			boolean vprog, int rate, int[] words) throws Exception {
		byte[] op = op(72);
		op[1] = (byte) 0x18;
		op[2] = (byte) (gsrRange >= 0 ? 0x80 : 0);
		op[3] = (byte) ((battery ? 0x02 : 0) | (vprog ? 0x04 : 0));
		op[50] = (byte) rate;
		// The oversampling 64x in bits 7-4, where the driver reads the GSR range from bits 7-5.
		op[51] = (byte) ((6 << 4) | (gsrRange >= 0 ? gsrRange : 0));
		int channels = (battery ? 1 : 0) + (gsrRange >= 0 ? 1 : 0) + (vprog ? 1 : 0);
		double hz = rate == 0 ? 0 : 32768.0 / new int[] { 0, 1, 2, 4, 5, 8, 10, 16, 20, 25, 32, 40, 50, 64, 80, 100, 128, 160,
				200, 256, 320, 400, 512, 640, 800, 1024, 1280, 1600, 2048, 2560, 3200, 4096, 5120, 6400, 8192, 10240, 12800,
				16384, 20480, 25600, 32768, 40960, 51200 }[Math.min(rate, 42)];
		List<byte[]> payloads = new ArrayList<byte[]>();
		int blocks = gsrRange >= 3 || name.equals("battery_sr61_4") ? 2 : 1;
		long[] ticks = ticks(blocks, 96 / channels, hz == 0 ? 1 : hz, 1);
		for (int i = 0; i < blocks; i++) {
			byte[] data = new byte[192];
			for (int k = 0; k < 96; k++) {
				int word = i == 0 ? words[k] : (k % channels == 0 && battery ? batteryWords(1)[0] | (int) (random() & 0xFFFF) : (int) (random() & 0xFFFF));
				data[2 * k] = (byte) word;
				data[2 * k + 1] = (byte) (word >> 8);
			}
			payloads.add(payload(1, ticks[i], data, null));
		}
		final int firmwareRange = gsrRange;
		run(name, hw, rev, major, minor, internal, op, null, payloads, d -> {
			SensorGSRVerisense gsr = d.getSensorGsr();
			if (gsr != null && firmwareRange >= 0) {
				out.println("FIX\t" + name + "\tgsr_range\t" + gsr.getGsrRange().ordinal() + "\t" + firmwareRange);
				gsr.setGsrRange(GSR_RANGE.getForConfigValue(firmwareRange));
			}
		});
	}

	/** The MAX86916: its channels in each combination the firmware streams, at each ADC range,
	 * rate and averaging; and on a second-generation Pulse+, the MAX86176's block. */
	static void ppg() throws Exception {
		int[][] channelSets = { { 1, 0, 0, 0 }, { 1, 1, 0, 0 }, { 1, 1, 1, 0 }, { 1, 1, 1, 1 }, { 0, 1, 0, 0 }, { 0, 0, 1, 1 } };
		for (int c = 0; c < channelSets.length; c++) {
			ppgCase("ppg_channels" + c, 63, 1, 1, 2, 110, channelSets[c], c % 4, c % 8, 0);
		}
		for (int range = 0; range < 4; range++) {
			ppgCase("ppg_adc_range" + range, 64, 1, 1, 2, 110, channelSets[1], range, 1, 0);
		}
		for (int rate = 0; rate < 8; rate++) {
			ppgCase("ppg_rate" + rate, 68, 4, 1, 2, 110, channelSets[2], 2, rate, 0);
		}
		for (int average = 1; average < 8; average++) {
			ppgCase("ppg_average" + average, 68, 8, 1, 2, 110, channelSets[1], 3, 2, average);
		}
		// The second-generation Pulse+: green, IR and red from the algorithm hub, 24-bit LSB first.
		ppgCase("ppg_hub_sr68_9", 68, 9, 2, 1, 3, new int[] { 1, 1, 1, 0 }, 1, 1, 0);
	}

	static void ppgCase(String name, int hw, int rev, int major, int minor, int internal, int[] channels, int range, int rate,
			int average) throws Exception {
		byte[] op = op(major >= 2 ? 92 : 72);
		op[1] = (byte) 0x18;
		op[2] = (byte) ((channels[0] == 1 ? 0x20 : 0) | (channels[1] == 1 ? 0x10 : 0) | (channels[2] == 1 ? 0x40 : 0)
				| (channels[3] == 1 ? 0x04 : 0));
		op[59] = (byte) (average << 5);
		op[60] = (byte) ((range << 5) | (rate << 2) | 0x01);
		boolean hub = (hw == 68 && rev >= 9) || (hw == 61 && rev >= 5);
		int n = hub ? 3 : channels[0] + channels[1] + channels[2] + channels[3];
		int samples = 17;
		double hz = new double[] { 50, 100, 200, 400, 800, 1000, 1600, 3200 }[rate];
		List<byte[]> payloads = new ArrayList<byte[]>();
		long[] ticks = ticks(2, samples, hz, 0);
		for (int i = 0; i < 2; i++) {
			byte[] data = new byte[samples * n * 3];
			int[] values = { 0x000000, 0x07FFFF, 0xFFFFFF, 0x040000, 0x012345, 0x000001, 0x080000, 0x7FFFFF };
			for (int k = 0; k < samples * n; k++) {
				int v = k < values.length && i == 0 ? values[k] : (int) (random() & 0xFFFFFF);
				data[3 * k] = (byte) (v >> 16);
				data[3 * k + 1] = (byte) (v >> 8);
				data[3 * k + 2] = (byte) v;
			}
			byte[] led = null;
			if (!hub) {
				led = new byte[16];
				for (int k = 0; k < 16; k++) {
					led[k] = (byte) random();
				}
			}
			payloads.add(payload(4, ticks[i], data, led));
		}
		run(name, hw, rev, major, minor, internal, op, null, payloads, null);
	}

	/** The LSM6DSV's tagged FIFO: accel, gyro and mag together and alone, at each range, at one
	 * rate and at two; set up from a payload header, as the driver has no other way. */
	static void lsm6dsv() throws Exception {
		// accel rate code, accel range, gyro rate code, gyro range, mag on, mag rate code
		int[][] configs = { { 5, 1, 5, 2, 1, 1 }, { 4, 0, 4, 0, 0, 0 }, { 6, 2, 6, 1, 1, 3 }, { 7, 3, 7, 3, 1, 2 },
				{ 3, 1, 3, 4, 0, 0 }, { 0, 0, 5, 2, 0, 0 }, { 5, 1, 0, 0, 0, 0 }, { 0, 0, 0, 0, 1, 1 },
				{ 4, 1, 6, 2, 1, 1 }, { 9, 2, 9, 4, 1, 3 } };
		for (int c = 0; c < configs.length; c++) {
			int[] f = configs[c];
			boolean accel = f[0] != 0, gyro = f[2] != 0, mag = f[4] == 1;
			byte[] op = op(92);
			op[1] = (byte) ((accel ? 0x40 : 0) | (gyro ? 0x20 : 0) | 0x18);
			op[4] = (byte) (mag ? 0x04 : 0);
			op[18] = (byte) (f[0] | (f[1] << 4));
			op[19] = (byte) (f[2] | (f[3] << 4));
			op[20] = (byte) f[5];
			byte[] header = header(c % 2 == 0 ? 68 : 61, c % 2 == 0 ? 9 : 5, 2, 1, 3);
			header[0] |= (byte) ((accel ? 0x40 : 0) | (gyro ? 0x20 : 0));
			header[14] = op[18];
			header[15] = op[19];
			header[16] = op[20];
			header[25] = (byte) (0x02 | (mag ? 0x04 : 0));
			double accelHz = rate6dsv(f[0]), gyroHz = rate6dsv(f[2]);
			double referenceHz = accel ? accelHz : gyro ? gyroHz : new double[] { 15, 30, 60, 120 }[f[5]];
			List<byte[]> payloads = new ArrayList<byte[]>();
			int perBlock = 12;
			long[] ticks = ticks(3, perBlock, referenceHz, 0);
			for (int i = 0; i < 3; i++) {
				payloads.add(payload(6, ticks[i], fifo(accel, gyro, mag, accelHz, gyroHz, perBlock, i == 1), null));
			}
			run("lsm6dsv_" + c, c % 2 == 0 ? 68 : 61, c % 2 == 0 ? 9 : 5, 2, 1, 3, op, header, payloads, null);
		}
	}

	static double rate6dsv(int code) {
		return new double[] { 0, 1.875, 7.5, 15, 30, 60, 120, 240, 480, 960, 1920, 3840, 7680, 7680, 7680, 7680 }[code];
	}

	/** A tagged FIFO: the reference stream's `samples` entries, the other stream interleaved at its
	 * rate, a mag entry every few, timestamp and temperature entries mixed in. */
	static byte[] fifo(boolean accel, boolean gyro, boolean mag, double accelHz, double gyroHz, int samples, boolean extraTags) {
		List<byte[]> entries = new ArrayList<byte[]>();
		int[] xyz = { 1000, -1000, 32767, -32768, 0, -1, 1, 16384 };
		int k = 0;
		double ratio = accel && gyro ? gyroHz / accelHz : 1;
		int reference = accel || gyro ? samples : 0;
		for (int i = 0; i < reference; i++) {
			if (extraTags && i % 5 == 0) {
				entries.add(entry(0x04, 0, 0, 0));
				entries.add(entry(0x03, 25, 0, 0));
			}
			int gyros = accel && gyro ? (int) Math.round(ratio * (i + 1)) - (int) Math.round(ratio * i) : (gyro ? 1 : 0);
			for (int g = 0; g < gyros; g++) {
				entries.add(entry(0x01, v16(xyz, k++), v16(xyz, k++), v16(xyz, k++)));
			}
			if (accel) {
				entries.add(entry(0x02, v16(xyz, k++), v16(xyz, k++), v16(xyz, k++)));
			}
			if (mag && i % 3 == 1) {
				entries.add(entry(0x0E, v16(xyz, k++), v16(xyz, k++), v16(xyz, k++)));
			}
		}
		if (reference == 0 && mag) {
			for (int i = 0; i < samples; i++) {
				entries.add(entry(0x0E, v16(xyz, k++), v16(xyz, k++), v16(xyz, k++)));
			}
		}
		byte[] data = new byte[2 + 7 * entries.size()];
		data[0] = (byte) entries.size();
		data[1] = (byte) (entries.size() >> 8);
		for (int i = 0; i < entries.size(); i++) {
			System.arraycopy(entries.get(i), 0, data, 2 + 7 * i, 7);
		}
		return data;
	}

	static int v16(int[] pattern, int k) {
		return k < pattern.length ? pattern[k] : (short) random();
	}

	static byte[] entry(int tag, int x, int y, int z) {
		return new byte[] { (byte) ((tag & 0x1F) << 3 | 0x02), (byte) x, (byte) (x >> 8), (byte) y, (byte) (y >> 8), (byte) z, (byte) (z >> 8) };
	}

	/** The VD6283: each gain, exposure and rate index, the dark channel on and off. */
	static void light() throws Exception {
		for (int c = 0; c < 10; c++) {
			int gain = c % 8, exposure = (c * 3) % 8, configured = new int[] { 0, 1, 2, 3, 4, 5, 6, 7, 9, 2 }[c];
			boolean dark = c % 3 == 0;
			int effective = configured >= 1 && configured <= 6 ? configured : 2;
			byte[] op = op(92);
			op[1] = (byte) 0x18;
			op[4] = (byte) 0x08;
			op[72] = (byte) gain;
			op[73] = (byte) exposure;
			op[74] = (byte) (dark ? 0x02 : 0);
			op[75] = (byte) configured;
			byte[] header = header(68, 9, 2, 2, 0);
			header[25] = (byte) 0x0A;
			header[26] = (byte) (gain | (effective << 3) | (dark ? 0x80 : 0));
			header[27] = (byte) exposure;
			double hz = Math.min(new double[] { 0, 0.5, 1, 2, 5, 10, 20 }[effective],
					Math.min(20.0, 1e6 / new int[] { 100000, 1600, 6400, 12800, 25600, 51200, 102400, 204800 }[exposure]));
			List<byte[]> payloads = new ArrayList<byte[]>();
			long[] ticks = ticks(2, 10, hz, c % 4 == 0 ? 1 : 0);
			for (int i = 0; i < 2; i++) {
				byte[] data = new byte[10 * 18];
				int[] counts = { 0, 1, 0xFFFFFF, 0x800000, 1000, 50000, 256, 100 };
				for (int k = 0; k < 60; k++) {
					int v = i == 0 && k < counts.length ? counts[k] : (int) (random() & (k % 2 == 0 ? 0xFFFF : 0xFFFFFF));
					data[3 * k] = (byte) v;
					data[3 * k + 1] = (byte) (v >> 8);
					data[3 * k + 2] = (byte) (v >> 16);
				}
				payloads.add(payload(7, ticks[i], data, null));
			}
			run("light_" + c, 68, 9, 2, 2, 0, op, header, payloads, null);
		}
	}

	/** The MLX90632: each refresh code, medical and extended. */
	static void skinTemperature() throws Exception {
		for (int c = 0; c < 10; c++) {
			int refresh = c % 8;
			boolean extended = c >= 8 || c % 3 == 1;
			byte[] op = op(92);
			op[1] = (byte) 0x18;
			op[4] = (byte) 0x10;
			op[76] = (byte) ((extended ? 1 : 0) | (refresh << 1));
			byte[] header = header(68, 10, 2, 1, 3);
			header[25] = (byte) 0x12;
			header[28] = op[76];
			double hz = new double[] { 0.5, 1, 2, 4, 8, 16, 32, 64 }[refresh] / (extended ? 3 : 2);
			List<byte[]> payloads = new ArrayList<byte[]>();
			long[] ticks = ticks(2, 16, hz, c == 5 ? 1 : 0);
			for (int i = 0; i < 2; i++) {
				byte[] data = new byte[16 * 4];
				int[] temps = { 3650, 2500, 32767, -32768, 0, -1, -4000, 4250 };
				for (int k = 0; k < 32; k++) {
					int v = i == 0 && k < temps.length ? temps[k] : (short) random();
					data[2 * k] = (byte) v;
					data[2 * k + 1] = (byte) (v >> 8);
				}
				payloads.add(payload(9, ticks[i], data, null));
			}
			run("skin_temperature_" + c, 68, 10, 2, 1, 3, op, header, payloads, null);
		}
	}

	/** Payloads the driver refuses: data block sensor IDs it has no decoder for, a sensor the
	 * configuration has off, and blocks shorter than their sensor's FIFO. */
	static void refused() throws Exception {
		byte[] op = op(72);
		op[1] = (byte) 0x98;
		op[5] = (byte) ((4 << 4) | (1 << 2));
		List<byte[]> payloads = new ArrayList<byte[]>();
		for (int id : new int[] { 0, 5, 6, 7, 8, 9, 10, 11, 0xFF }) {
			payloads.add(payload(id, 1000, fields16(30), null));
		}
		payloads.add(payload(3, 2000, fields16(36), null)); // the LSM6DS3, off
		payloads.add(payload(1, 3000, fields16(96), null)); // the ADC, off
		payloads.add(payload(2, 4000, fields16(48), null)); // 16 samples, not 32
		payloads.add(payload(2, 5000, new byte[0], null)); // no samples at all
		payloads.add(payload(2, 6000, fields16(32 * 3 + 1), null)); // a byte over 32
		run("refused", 61, 4, 1, 2, 110, op, null, payloads, null);

		// An LSM6DSV block whose entry count runs past its bytes.
		byte[] op2 = op(92);
		op2[1] = (byte) 0x58;
		op2[18] = (byte) 0x15;
		byte[] header = header(68, 9, 2, 1, 3);
		header[0] |= 0x40;
		header[14] = op2[18];
		header[25] = 0x02;
		byte[] fifo = fifo(true, false, false, 60, 0, 4, false);
		fifo[0] = 5;
		List<byte[]> p2 = new ArrayList<byte[]>();
		p2.add(payload(6, 1000, fifo, null));
		p2.add(payload(6, 2000, new byte[] { 0 }, null));
		run("refused_lsm6dsv", 68, 9, 2, 1, 3, op2, header, p2, null);
	}

	/** Payloads and configurations from other hosts' tests, each the device it was written for. */
	static void hosts() throws Exception {
		hostCase("hosts_accel1", 61, 0, 1, 2, 87, "5a977400003020007f00d80f00000000800000000000000000000000000003f4183c000a0f00183c000a0f00183c000a0f00ffffaa01033c000e00006328cccc1e000a0000000001",
				"02b4001690ff60ff10f0a0ff60ffe0efb0ff90ffe0efb0ff80ff00f0d0ff70ff00f0d0ff80fff0efb0ffb0ff10f080ff"
						+ "80ffe0efb0ff70fff0efa0ff80ff00f0d0ff60fff0efa0ff60ff20f090ff60fff0efe0ff60ff10f0a0ff90ff10f0c0ff"
						+ "90ff00f0c0ff90ff10f0b0ff60ff00f0a0ff70fff0efe0ff70ff10f0a0ff60ff00f0b0ffa0ffd0efb0ff70ff00f0b0ff"
						+ "80ff20f0d0ff70ffd0efa0ff70fff0efa0ff70ff20f0a0ff70ff00f090ff70fff0efd0ffa0ff00f0a0ff50ff10f0b0ff"
						+ "90ff20f05cf1");
		hostCase("hosts_gsr", 62, 0, 1, 2, 99, "5a178002003020007f00d80f00000000800000000000000000000000000003f4183c000a0f00183c000a0f00183c000a0f00ff04aa01033c000e00006328cccc1e000a0000000001",
				"0173a01a3d8c328c378c338c468c3a8c388c2f8c358c388c3a8c338c368c338c398c388c418c328c3c8c4a8c388c368c"
						+ "328c378c408c3c8c358c468c338c3c8c2d8c408c3b8c378c2f8c388c388c388c3e8c3a8c3c8c388c3d8c368c378c358c"
						+ "518c3a8c328c328c348c3c8c338c478c408c358c378c468c388c338c368c458c2f8c328c398c338c3c8c2f8c358c2d8c"
						+ "338c328c328c408c308c3d8c338c3a8c308c2f8c478c3c8c308c2f8c3b8c338c308c388c2f8c358c358c4b8c368c388c"
						+ "358c458cca78");
		hostCase("hosts_gsr_pulse_plus", 68, 7, 1, 2, 98, "5a178002003020007f00d80f00000000800000000000000000000000000003f4183c000a0f00183c000a0f00183c000a0f00ff04aa01033c000e00006328cccc1e000a0000000001",
				"01e2241c050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4"
						+ "050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4"
						+ "050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4"
						+ "050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4050b90c4"
						+ "050b90c4e3e0");
		hostCase("hosts_ppg", 61, 0, 1, 2, 87, "5a177400000000007f00d80f00000000800000000000000000000000000003f4183c000a0f00183c000a0f00183c000a0f00ffffaa01033c000e00002028cccc1e000a0000000001",
				"0473a01a3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc9"
						+ "9e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc9"
						+ "9e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc9"
						+ "9e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc99e3bc9"
						+ "9e3bc99e3bc99e3bc99e3bc99e3bc99ec1f6");
	}

	static void hostCase(String name, int hw, int rev, int major, int minor, int internal, String op, String payload) throws Exception {
		List<byte[]> payloads = new ArrayList<byte[]>();
		payloads.add(unhex(payload));
		byte[] config = unhex(op);
		run(name, hw, rev, major, minor, internal, config, null, payloads, d -> {
			SensorGSRVerisense gsr = d.getSensorGsr();
			if (gsr != null) {
				out.println("FIX	" + name + "	gsr_range	" + gsr.getGsrRange().ordinal() + "	" + (config[51] & 0x07));
				gsr.setGsrRange(GSR_RANGE.getForConfigValue(config[51] & 0x07));
			}
		});
	}

	static byte[] unhex(String hex) {
		byte[] b = new byte[hex.length() / 2];
		for (int i = 0; i < b.length; i++) {
			b[i] = (byte) Integer.parseInt(hex.substring(2 * i, 2 * i + 2), 16);
		}
		return b;
	}

	// --- The driver -------------------------------------------------------------------------------

	interface Fix {
		void apply(VerisenseDevice d) throws Exception;
	}

	static void run(String name, int hw, int rev, int major, int minor, int internal, byte[] op, byte[] header, List<byte[]> payloads,
			Fix fix) throws Exception {
		VerisenseDevice d;
		COMMUNICATION_TYPE commType;
		if (header == null) {
			commType = BT;
			d = new VerisenseDevice(BT);
			d.setShimmerVersionObject(new ShimmerVerObject(FW_ID.VERISENSE, major, minor, internal));
			d.setHardwareVersion(hw);
			d.setExpansionBoardDetails(new ExpansionBoardDetails(hw, rev, 0));
			d.sensorAndConfigMapsCreate();
			d.configBytesParse(op.clone(), BT);
			out.println("CASE\t" + name + "\t" + hw + "\t" + rev + "\t" + major + "\t" + minor + "\t" + internal + "\tbt\t" + hex(op));
		} else {
			commType = SD;
			d = new VerisenseDevice(SD);
			d.configBytesParse(header.clone(), SD);
			out.println("CASE\t" + name + "\t" + hw + "\t" + rev + "\t" + major + "\t" + minor + "\t" + internal + "\tsd\t" + hex(op) + "\t"
					+ hex(header));
		}
		if (fix != null) {
			fix.apply(d);
		}
		Map<Integer, DataBlockDetails> previous = new HashMap<Integer, DataBlockDetails>();
		for (int i = 0; i < payloads.size(); i++) {
			byte[] p = payloads.get(i);
			out.println("BLOCK\t" + name + "\t" + i + "\t" + hex(p));
			DataBlockDetails block;
			try {
				block = d.parseDataBlockMetaData(p.clone(), 0L);
				d.parseDataBlockData(block, p.clone(), 4, commType);
			} catch (Throwable e) {
				out.println("ERROR\t" + name + "\t" + i + "\t" + e.getClass().getSimpleName());
				continue;
			}
			ObjectCluster[] ojcs = block.getOjcArray();
			out.println("END\t" + name + "\t" + i + "\t" + ojcs.length + "\t" + Double.toString(block.getEndTimeRwcMs()));
			String columns = null;
			for (int j = 0; j < ojcs.length; j++) {
				StringBuilder head = new StringBuilder("COLUMNS\t" + name + "\t" + i);
				StringBuilder sb = new StringBuilder("SAMPLE\t" + name + "\t" + i + "\t" + j + "\t"
						+ Double.toString(ojcs[j].getTimestampMilliSecs()));
				for (String channel : ojcs[j].getChannelNamesByInsertionOrder()) {
					if (channel.equals("Timestamp") || channel.startsWith("System_Timestamp")) {
						continue;
					}
					List<FormatCluster> formats = new ArrayList<FormatCluster>(ojcs[j].getCollectionOfFormatClusters(channel));
					formats.sort((a, b) -> b.mFormat.compareTo(a.mFormat));
					for (FormatCluster f : formats) {
						if (f.mFormat.equals("DERIVED")) {
							continue;
						}
						head.append('\t').append(channel).append('|').append(f.mFormat).append('|').append(f.mUnits);
						sb.append('\t').append(Double.toString(f.mData));
					}
				}
				if (!head.toString().equals(columns)) {
					columns = head.toString();
					out.println(columns);
				}
				out.println(sb);
			}
			int id = p[0] & 0xFF;
			double[] limits = limits(d, block);
			DataBlockDetails before = previous.get(id);
			if (before != null && limits != null) {
				String gap = UtilCsvSplitting.isSamplingRateOutsideOfLimits(limits, before, block, block.getListOfSensorClassKeys().get(0));
				out.println("CONTINUOUS\t" + name + "\t" + i + "\t" + (gap.isEmpty() ? 1 : 0));
			}
			previous.put(id, block);
		}
		windows(name, d);
	}

	/** The limits UtilCsvSplitting holds for the block's first sensor. */
	@SuppressWarnings("unchecked")
	static double[] limits(VerisenseDevice d, DataBlockDetails block) throws Exception {
		UtilCsvSplitting.clearMapOfSamplingRateLimitsPerSensor();
		if (block.datablockSensorId == DATABLOCK_SENSOR_ID.LIGHT || block.datablockSensorId == DATABLOCK_SENSOR_ID.SKIN_TEMP) {
			UtilCsvSplitting.seedSlowSensorGapWindow(d, block.datablockSensorId);
		}
		UtilCsvSplitting.populateExpectedPayloadTsDiffLimitMapIfNeeded(d, d.getMapOfSensorIdsPerDataBlock());
		Field f = UtilCsvSplitting.class.getDeclaredField("SAMPLING_RATE_LIMITS_PER_SENSOR");
		f.setAccessible(true);
		Map<SENSORS, double[]> map = (Map<SENSORS, double[]>) f.get(null);
		return map.get(block.getListOfSensorClassKeys().get(0));
	}

	@SuppressWarnings("unchecked")
	static void windows(String name, VerisenseDevice d) throws Exception {
		Field f = UtilCsvSplitting.class.getDeclaredField("SAMPLING_RATE_LIMITS_PER_SENSOR");
		f.setAccessible(true);
		for (DATABLOCK_SENSOR_ID id : new ArrayList<DATABLOCK_SENSOR_ID>(d.getMapOfSensorIdsPerDataBlock().keySet())) {
			UtilCsvSplitting.clearMapOfSamplingRateLimitsPerSensor();
			if (id == DATABLOCK_SENSOR_ID.LIGHT || id == DATABLOCK_SENSOR_ID.SKIN_TEMP) {
				UtilCsvSplitting.seedSlowSensorGapWindow(d, id);
			}
			UtilCsvSplitting.populateExpectedPayloadTsDiffLimitMapIfNeeded(d, d.getMapOfSensorIdsPerDataBlock());
			Map<SENSORS, double[]> map = (Map<SENSORS, double[]>) f.get(null);
			for (SENSORS key : d.getMapOfSensorIdsPerDataBlock().get(id)) {
				double[] l = map.get(key);
				if (l != null && key != SENSORS.CLOCK) {
					out.println("WINDOW\t" + name + "\t" + id.ordinal() + "\t" + key + "\t" + bits(l[0]) + "\t" + bits(l[1]));
				}
			}
		}
	}

	// --- Inputs -----------------------------------------------------------------------------------

	/** An operational configuration of `n` bytes, valid and otherwise zero. */
	static byte[] op(int n) {
		byte[] op = new byte[n];
		op[0] = 0x5A;
		if (n > 72) {
			op[9] = 9;
		}
		return op;
	}

	/** A 32-byte payload header of payload design v13 (the extended configuration, the versions,
	 * no reset reason, the board). */
	static byte[] header(int hw, int rev, int major, int minor, int internal) {
		byte[] h = new byte[32];
		h[0] = 0x10;
		h[2] = (byte) major;
		h[3] = (byte) minor;
		h[4] = (byte) internal;
		h[5] = (byte) (internal >> 8);
		h[6] = (byte) 0xFF;
		h[11] = (byte) hw;
		h[12] = (byte) rev;
		return h;
	}

	/** A stream payload: the sensor ID, the ticks, the samples, the LED currents of a
	 * first-generation PPG block, and the CRC. */
	static byte[] payload(int id, long ticks, byte[] data, byte[] led) {
		int ledLength = led == null ? 0 : led.length;
		byte[] p = new byte[4 + data.length + ledLength + 2];
		p[0] = (byte) id;
		p[1] = (byte) ticks;
		p[2] = (byte) (ticks >> 8);
		p[3] = (byte) (ticks >> 16);
		System.arraycopy(data, 0, p, 4, data.length);
		if (led != null) {
			System.arraycopy(led, 0, p, 4 + data.length, ledLength);
		}
		byte[] body = Arrays.copyOf(p, p.length - 2);
		int crc = new CRC16CCITT().computeCrc(body);
		p[p.length - 2] = (byte) crc;
		p[p.length - 1] = (byte) (crc >> 8);
		return p;
	}

	/** The end ticks of `blocks` blocks of `samples` at `hz`, one after another from late in a
	 * minute, so that they cross into the next; `skip` blocks missing after the first. */
	static long[] ticks(int blocks, int samples, double hz, int skip) {
		long span = Math.round(samples / hz * 32768);
		long[] t = new long[blocks];
		long start = TICKS_PER_MINUTE - span / 2 - 1000;
		for (int i = 0; i < blocks; i++) {
			long k = i == 0 ? 0 : i + skip;
			t[i] = Math.floorMod(start + k * span, (long) TICKS_PER_MINUTE);
		}
		return t;
	}

	/** `n` 16-bit fields, LSB first: real-looking, full scale, negative and zero, then pseudo-random. */
	static byte[] fields16(int n) {
		int[] pattern = { 1000, -1000, 4096, 32767, -32768, 0, -1, 1, 16384, -16384 };
		byte[] b = new byte[2 * n];
		for (int i = 0; i < n; i++) {
			int v = i < pattern.length ? pattern[i] : (short) random();
			b[2 * i] = (byte) v;
			b[2 * i + 1] = (byte) (v >> 8);
		}
		return b;
	}

	static long random() {
		seed = seed * 6364136223846793005L + 1442695040888963407L;
		return seed >>> 33;
	}

	static String bits(double v) {
		return String.format("%016x", Double.doubleToRawLongBits(v));
	}

	static String hex(byte[] b) {
		StringBuilder sb = new StringBuilder();
		for (byte x : b) {
			sb.append(String.format("%02x", x & 0xFF));
		}
		return sb.toString();
	}
}
