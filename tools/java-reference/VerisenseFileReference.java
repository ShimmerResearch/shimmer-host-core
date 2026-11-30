import java.io.BufferedInputStream;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileDescriptor;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.time.LocalDateTime;
import java.time.ZoneOffset;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Map.Entry;

import com.shimmerresearch.driver.Configuration.COMMUNICATION_TYPE;
import com.shimmerresearch.driver.FormatCluster;
import com.shimmerresearch.driver.ObjectCluster;
import com.shimmerresearch.fileManager.FileManager;
import com.shimmerresearch.fileParser.AsmBinaryFileParse;
import com.shimmerresearch.fileParser.AsmBinaryFileParseCallback;
import com.shimmerresearch.fileParser.AsmCsvWriterSensorData;
import com.shimmerresearch.fileParser.CalibrationFileManager;
import com.shimmerresearch.sensors.AbstractSensor;
import com.shimmerresearch.sensors.AbstractSensor.SENSORS;
import com.shimmerresearch.verisense.UtilVerisenseDriver;
import com.shimmerresearch.verisense.VerisenseDeviceAdvanced;
import com.shimmerresearch.verisense.VerisenseDevice.RESET_REASON;
import com.shimmerresearch.verisense.payloaddesign.AsmBinaryFileConstants;
import com.shimmerresearch.verisense.payloaddesign.AsmBinaryFileConstants.BYTE_COUNT;
import com.shimmerresearch.verisense.payloaddesign.CRC16CCITT;
import com.shimmerresearch.verisense.payloaddesign.DataBlockDetails;
import com.shimmerresearch.verisense.payloaddesign.DataSegmentDetails;
import com.shimmerresearch.verisense.payloaddesign.PayloadContentsDetails;
import com.shimmerresearch.verisense.payloaddesign.PayloadContentsDetailsV1_7;
import com.shimmerresearch.verisense.payloaddesign.PayloadDetails;
import com.shimmerresearch.verisense.payloaddesign.UtilCsvSplitting;

/**
 * The binary files a Verisense logs, as ASM_PC's file parser reads them, as the reference for
 * shimmer-logandstream's verisense::data_file (DEV-1381).
 *
 * <pre>
 * java -cp &lt;the driver's classpath&gt;;&lt;ASM_PC's VerisenseDriver classes&gt;;. VerisenseFileReference &lt;scratch folder&gt;
 * </pre>
 *
 * Every file here is synthetic, built byte by byte from the firmware's storage format
 * (verisense-firmware docs/VERISENSE_SENSOR_DATA_STORAGE_FORMAT.md; recordBuffers.c,
 * PayloadPackaging and processCurrentPayloadRecBuffer; main.c, backupConfigSettings): payloads of
 * a header (the index, the length, the configuration bytes), data blocks timed on the
 * microcontroller's clock (or the real-world clock before payload design v11) and a footer, each
 * with its CRC. A simulated device clock places every block and payload, so that the files cross
 * minutes, midday and midnight, reset, lose blocks and have their clock set as a device does. No
 * recording is used.
 *
 * Each file goes through ASM_PC's parser twice. Once through AsmBinaryFileParse itself
 * (parseFile, as the PC and AWS parsers call it), on a device that records each sample the parser
 * makes, and with the CSV files it writes listed. And once through the same steps written out
 * here (parseBinaryFile's loop, its CSV-splitting decisions and savePayloadContentsToCSVs's
 * continuity check), on the driver's own classes, so that every payload's, block's and sample's
 * details can be printed. The two must make the same samples in the same order, or the exporter
 * stops.
 *
 * Output, tab-separated:
 * <ul>
 * <li>FILE name hex: the file's bytes</li>
 * <li>PAYLOAD name p offset index length crc_ok: each payload the parser reads</li>
 * <li>RESTART name p reason: where the parser writes out its CSVs and starts afresh (config, reset,
 * midday, midnight)</li>
 * <li>TIMES name p start_rwc end_rwc start_uc end_uc temperature_raw temperature battery: the
 * payload's times and footer</li>
 * <li>BLOCK name p k offset sensor_id part samples start_rwc end_rwc start_uc end_uc: each block of
 * the payload in order, after the parser's midday/midnight splits (part 0 whole, 1 and 2 the halves
 * of a split one; offset its first byte in the payload's contents; samples its sample count, for the
 * LSM6DSV its reference stream's)</li>
 * <li>COLUMNS and SAMPLE: each block's samples, as in VerisenseDataReference</li>
 * <li>SEGMENT name sensor p k reason: where the parser starts a new CSV for a sensor (start, gap,
 * transition: midday or midnight)</li>
 * <li>WARN name text: what the parser warns of the ambient light's rate field</li>
 * <li>END name ok|exception: how the parse ended</li>
 * <li>CSV name file lines: each sensor-data CSV AsmBinaryFileParse wrote, and its data lines</li>
 * </ul>
 */
public class VerisenseFileReference {

	static PrintStream out;
	static ByteArrayOutputStream console = new ByteArrayOutputStream();
	static String scratch;
	static final int TPM = 60 * 32768;
	static long seed = 0xF11E5EEDL;

	public static void main(String[] args) throws Exception {
		out = new PrintStream(new FileOutputStream(FileDescriptor.out), true, "UTF-8");
		// The parser prints its progress; keep it, to find its warnings, but out of the reference.
		System.setOut(new PrintStream(console, true, "UTF-8"));
		System.setErr(new PrintStream(new OutputStream() {
			@Override
			public void write(int b) {
			}
		}));
		scratch = args[0];
		new File(scratch).mkdirs();
		AsmCsvWriterSensorData.tempDir = scratch + "/";

		out.println("# The binary files a Verisense logs, as ASM_PC's file parser reads them (DEV-1381): synthetic files");
		out.println("# built from the firmware's storage format, and for each the payloads, blocks and samples the parser");
		out.println("# makes, its times, where it starts afresh and where it starts a new CSV for a sensor, its warnings,");
		out.println("# and the CSVs AsmBinaryFileParse writes.");
		out.println("# tools/java-reference/VerisenseFileReference.java: ASM_PC's VerisenseDriver (AsmBinaryFileParse and");
		out.println("# the classes it needs) against Shimmer-Java-Android-API master at ee43fbd9.");
		out.println("# Tab-separated.");
		out.println("# FILE name hex");
		out.println("# PAYLOAD name p offset index length crc_ok");
		out.println("# RESTART name p config|reset|midday|midnight");
		out.println("# TIMES name p start_rwc end_rwc start_uc end_uc temperature_raw temperature battery");
		out.println("# BLOCK name p k offset sensor_id part samples start_rwc end_rwc start_uc end_uc");
		out.println("# COLUMNS name p k channel|format|units... (before a block's first sample, and when they change)");
		out.println("# SAMPLE name p k sample time_ms value...");
		out.println("# SEGMENT name sensor p k start|gap|transition");
		out.println("# WARN name text");
		out.println("# END name ok|exception");
		out.println("# CSV name file lines");

		boards();
		designs();
		splits();
		damage();
		clock();
		// Last, so that the files before it keep their pseudo-random data.
		hubPpg();
	}

	// --- The cases ---------------------------------------------------------------------------------

	/** Each sensor on the boards that carry it, several payloads each. */
	static void boards() throws Exception {
		// The GSR+ (SR62): the LIS2DW12, the battery and the GSR at a fixed range, a reset reason in
		// the first payload.
		{
			Dev d = new Dev("lis2dw12_gsr_sr62", 62, 2, 1, 2, 99);
			d.resetReason = 0x01;
			// A full battery: the firmware writes 4150 mV, past 12 bits.
			d.battery = 4150;
			d.cfg[0] |= 0x80 | (1 << 2);
			d.cfg[1] = (byte) ((3 << 4) | (0 << 2) | 1);
			d.cfg[13] = (byte) (0x80 | 0x02);
			d.cfg[16] = (byte) (2 << 5);
			d.cfg[24] = 22; // 64 Hz
			List<Ev> ev = new ArrayList<Ev>();
			ev.addAll(schedule(2, 25.0, 32, 1_900_000, 4, () -> fields16(96)));
			ev.addAll(schedule(1, 64.0, 48, 1_910_000, 3, () -> adcWords(48, true, 2, false)));
			d.run(ev, 3);
			d.write();
		}
		// The LIS2DW12's rates, ranges and modes, a payload each (each a configuration change).
		{
			Dev d = new Dev("lis2dw12_settings", 61, 2, 1, 2, 99);
			int[][] settings = { { 1, 1, 0, 0 }, { 3, 0, 0, 1 }, { 4, 1, 0, 2 }, { 9, 1, 0, 3 }, { 1, 1, 1, 3 }, { 9, 1, 1, 3 },
					{ 3, 3, 1, 3 }, { 2, 1, 0, 3 } };
			long t = 600_000;
			for (int[] s : settings) {
				d.cfg[0] = (byte) (0x80 | 0x10 | (s[1] << 2));
				d.cfg[1] = (byte) ((s[0] << 4) | (s[2] << 2) | s[3]);
				double hz = s[2] == 0 ? new double[] { 0, 1.6, 12.5, 25, 50, 100, 200, 200, 200, 200 }[s[0]]
						: new double[] { 0, 12.5, 12.5, 25, 50, 100, 200, 400, 800, 1600 }[s[0]];
				List<Ev> ev = schedule(2, hz, 32, t, 2, () -> fields16(96));
				d.run(ev, 2);
				t = d.ucTicks + 40_000;
			}
			d.write();
		}
		// The first-generation IMU (SR61-4): the LSM6DS3's accel and gyro, then each alone.
		{
			Dev d = new Dev("lsm6ds3_sr61", 61, 4, 1, 2, 99);
			// Gyro ODR 104 Hz at 500 dps, accel at +-4 g (register code 2), a FIFO of 24 words.
			d.cfg[0] |= 0x40 | 0x20 | (2 << 2);
			d.cfg[14] = (byte) ((4 << 4) | (1 << 2) | 2);
			d.cfg[15] = 24;
			d.run(schedule(3, 104.0, 4, 3_000_000, 3, () -> fields16(24)), 3);
			d.cfg[0] = (byte) (0x10 | 0x40 | (3 << 2));
			d.cfg[14] = (byte) ((3 << 4) | 3);
			d.cfg[15] = 30;
			d.run(schedule(3, 52.0, 10, d.ucTicks + 9_000, 2, () -> fields16(30)), 2);
			d.cfg[0] = (byte) (0x10 | 0x20);
			d.cfg[14] = (byte) ((5 << 4) | (3 << 2));
			d.cfg[15] = 18;
			d.run(schedule(3, 208.0, 6, d.ucTicks + 9_000, 2, () -> fields16(18)), 2);
			d.write();
		}
		// Both IMUs on a GSR+: the firmware writes the LSM6DS3 accel's range into the LIS2DW12's
		// range bits (backupConfigSettings), as here.
		{
			Dev d = new Dev("lis2dw12_and_lsm6ds3_sr62", 62, 3, 1, 2, 99);
			d.cfg[0] |= 0x80 | 0x40 | 0x20 | (1 << 2);
			d.cfg[1] = (byte) ((5 << 4) | (1 << 2));
			d.cfg[14] = (byte) ((4 << 4) | (2 << 2) | 1);
			d.cfg[15] = 12;
			List<Ev> ev = new ArrayList<Ev>();
			ev.addAll(schedule(2, 100.0, 32, 1_000_000, 3, () -> fields16(96)));
			ev.addAll(schedule(3, 104.0, 2, 1_002_000, 12, () -> fields16(12)));
			d.run(ev, 2);
			d.write();
		}
		// The PPG board (SR63-3) and the Pulse+ (SR68-6): the MAX86916's channels, rates, averaging
		// and ADC ranges.
		{
			Dev d = new Dev("ppg_sr63", 63, 3, 1, 2, 99);
			d.cfg[13] = (byte) (0x40 | 0x20 | 0x10 | 0x04);
			d.cfg[17] = (byte) ((1 << 5) | (0 << 2) | 3); // range 1, 50 Hz
			d.cfg[18] = (byte) (0 << 5);
			d.cfg[19] = 0x20;
			d.cfg[20] = 0x21;
			d.run(schedule(4, 50.0, 17, 1_500_000, 3, () -> ppg24(17 * 4)), 3);
			d.write();
		}
		{
			Dev d = new Dev("ppg_sr68_6", 68, 6, 1, 2, 99);
			d.cfg[0] |= 0x80 | (2 << 2);
			d.cfg[1] = (byte) ((4 << 4) | 1);
			d.cfg[13] = (byte) (0x20 | 0x10);
			d.cfg[17] = (byte) ((3 << 5) | (1 << 2) | 1); // range 3, 100 Hz
			d.cfg[18] = (byte) (1 << 5); // averaging 2
			List<Ev> ev = new ArrayList<Ev>();
			ev.addAll(schedule(4, 50.0, 17, 400_000, 3, () -> ppg24(17 * 2)));
			ev.addAll(schedule(2, 50.0, 32, 410_000, 2, () -> fields16(96)));
			d.run(ev, 2);
			d.write();
		}
		// The Pulse+ SR68-8: the battery and the charging voltage (VPROG).
		{
			Dev d = new Dev("battery_vprog_sr68_8", 68, 8, 1, 2, 99);
			d.cfg[0] |= 0x80 | (3 << 2);
			d.cfg[1] = (byte) ((3 << 4) | 1);
			d.cfg[13] = (byte) (0x02 | 0x01);
			d.cfg[24] = 28; // 16 Hz
			List<Ev> ev = new ArrayList<Ev>();
			ev.addAll(schedule(1, 16.0, 48, 200_000, 2, () -> adcWords(48, true, -1, true)));
			ev.addAll(schedule(2, 25.0, 32, 210_000, 3, () -> fields16(96)));
			d.run(ev, 3);
			d.write();
		}
		// The GSR in auto-range on a first-generation Pulse+ (SR68-6, the second generation's front end)
		// and on the GSR+.
		{
			Dev d = new Dev("gsr_auto_sr68_6", 68, 6, 1, 2, 99);
			d.cfg[13] = (byte) (0x80 | 0x02);
			d.cfg[16] = (byte) (4 << 5);
			d.cfg[24] = 25; // 32 Hz
			d.run(schedule(1, 32.0, 48, 100_000, 4, () -> adcWords(48, true, 4, false)), 2);
			d.write();
		}
		{
			Dev d = new Dev("gsr_auto_sr62", 62, 2, 1, 2, 99);
			d.cfg[13] = (byte) 0x80;
			d.cfg[16] = (byte) (4 << 5);
			d.cfg[24] = 19; // 128 Hz
			d.run(schedule(1, 128.0, 96, 100_000, 3, () -> adcWords(96, false, 4, false)), 3);
			d.write();
		}
		// The second generation (Pulse+ SR68-9, firmware v2.02.000): the LSM6DSV's accel, gyro and
		// mag, the ambient light at 2 Hz and the skin temperature.
		{
			Dev d = new Dev("gen2_lsm6dsv_light_skin_sr68_9", 68, 9, 2, 2, 0);
			d.cfg[0] |= 0x40 | 0x20;
			d.cfg[14] = (byte) (0x03 | (1 << 4)); // accel 15 Hz +-4 g
			d.cfg[15] = (byte) (0x03 | (2 << 4)); // gyro 15 Hz 500 dps
			d.cfg[16] = 0x00; // mag 15 Hz
			d.cfg[25] = (byte) (0x04 | 0x08 | 0x10);
			d.cfg[26] = (byte) (2 | (3 << 3)); // gain 2, 2 Hz
			d.cfg[27] = 3;
			d.cfg[28] = (byte) ((4 << 1) | 0); // 8 Hz refresh, medical
			List<Ev> ev = new ArrayList<Ev>();
			ev.addAll(schedule(6, 15.0, 6, 1_200_000, 4, () -> fifo(6, 6, 6)));
			ev.addAll(schedule(7, 2.0, 10, 1_250_000, 2, () -> random(180)));
			ev.addAll(schedule(9, 4.0, 16, 1_260_000, 2, () -> fields16(32)));
			d.run(ev, 4);
			d.write();
		}
		// Only the slow sensors on: the ambient light at its rate index's 5 Hz and dark channel, and the
		// skin temperature in extended mode.
		{
			Dev d = new Dev("gen2_slow_sensors_only_sr68_10", 68, 10, 2, 2, 0);
			d.cfg[25] = (byte) (0x08 | 0x10);
			d.cfg[26] = (byte) (1 | (4 << 3) | 0x80);
			d.cfg[27] = 2;
			d.cfg[28] = (byte) ((5 << 1) | 1);
			List<Ev> ev = new ArrayList<Ev>();
			ev.addAll(schedule(7, 5.0, 10, 400_000, 3, () -> random(180)));
			ev.addAll(schedule(9, 16.0 / 3, 16, 410_000, 2, () -> fields16(32)));
			d.run(ev, 3);
			d.write();
		}
		// The second-generation Pulse+'s PPG through its algorithm hub, before firmware v2.02.000: 32
		// samples of green, IR and red with no count, at 25 Hz whatever PPG_SR holds (here 200 Hz). The
		// counted layout of v2.02.000 is in hubPpg().
		{
			Dev d = new Dev("gen2_ppg_hub_sr68_9", 68, 9, 2, 1, 3);
			d.cfg[13] = (byte) (0x40 | 0x20 | 0x10);
			d.cfg[17] = (byte) ((2 << 5) | (2 << 2));
			d.cfg[18] = 0;
			d.run(schedule(4, 25.0, 32, 700_000, 3, () -> random(288)), 3);
			d.write();
		}
		// The second-generation Pulse+'s GSR in auto-range and battery beside the LSM6DSV's accel at
		// 60 Hz: fixed and counted blocks interleaved across payloads.
		{
			Dev d = new Dev("gen2_gsr_and_lsm6dsv_sr68_9", 68, 9, 2, 2, 0);
			d.cfg[0] |= 0x40;
			d.cfg[14] = (byte) (0x05 | (1 << 4));
			d.cfg[13] = (byte) (0x80 | 0x02);
			d.cfg[16] = (byte) (4 << 5);
			d.cfg[24] = 25; // 32 Hz
			List<Ev> ev = new ArrayList<Ev>();
			ev.addAll(schedule(1, 32.0, 48, 600_000, 3, () -> adcWords(48, true, 4, false)));
			ev.addAll(schedule(6, 60.0, 30, 590_000, 9, () -> fifo(30, 0, 0)));
			d.run(ev, 4);
			d.write();
		}
		// A first-generation GSR+ on second-generation firmware: the firmware takes the LIS2DW12 and
		// the LSM6DS3 the board has (ShimBrd_isLsm6dsvSupported), as before v2.00.004.
		{
			Dev d = new Dev("gen1_board_fw2_sr62", 62, 2, 2, 2, 0);
			d.cfg[0] |= 0x80 | 0x40 | 0x20 | (1 << 2);
			d.cfg[1] = (byte) ((4 << 4) | 0);
			d.cfg[14] = (byte) ((3 << 4) | (0 << 2) | 1);
			d.cfg[15] = 12;
			d.cfg[13] = (byte) 0x02;
			d.cfg[24] = 22;
			List<Ev> ev = new ArrayList<Ev>();
			ev.addAll(schedule(2, 50.0, 32, 800_000, 2, () -> fields16(96)));
			ev.addAll(schedule(3, 52.0, 2, 801_000, 6, () -> fields16(12)));
			ev.addAll(schedule(1, 64.0, 96, 805_000, 1, () -> adcWords(96, true, -1, false)));
			d.run(ev, 2);
			d.write();
		}
	}

	/** The payload designs from v8 (firmware v1.02.073) on, each a timing of its own. */
	static void designs() throws Exception {
		int[][] versions = { { 1, 2, 73 }, { 1, 2, 74 }, { 1, 2, 85 }, { 1, 2, 87 }, { 1, 2, 88 } };
		String[] names = { "design_v8", "design_v9", "design_v10", "design_v11", "design_v12" };
		for (int i = 0; i < versions.length; i++) {
			Dev d = new Dev(names[i], 61, 2, versions[i][0], versions[i][1], versions[i][2]);
			d.cfg[0] |= 0x80 | (1 << 2);
			d.cfg[1] = (byte) ((3 << 4) | 1);
			d.setClock(LocalDateTime.of(2026, 3, 9, 10, 15, 20), 1234);
			// Blocks across a minute boundary, packaged in the minute of the last block.
			List<Ev> ev = schedule(2, 25.0, 32, TPM - 70_000, 4, () -> fields16(96));
			d.run(ev, 2, 300);
			d.write();
		}
		// A payload packaged in the minute after its last block, so that the footer's ticks are before
		// the block's: on the real-world clock (v9) and on the microcontroller's (v12).
		for (int[] v : new int[][] { { 1, 2, 74 }, { 1, 2, 99 } }) {
			Dev d = new Dev("packaged_next_minute_v" + design(v[0], v[1], v[2]), 61, 2, v[0], v[1], v[2]);
			d.cfg[0] |= 0x80 | (1 << 2);
			d.cfg[1] = (byte) ((3 << 4) | 1);
			d.setClock(LocalDateTime.of(2026, 3, 9, 10, 15, 0), 0);
			long span = Math.round(32 / 25.0 * 32768);
			d.run(schedule(2, 25.0, 32, 2L * TPM - 200 - 3 * span, 4, () -> fields16(96)), 4, 600);
			d.write();
		}
		// Before payload design v8 (v1.02.070): the parser reads it as an older design.
		{
			Dev d = new Dev("design_v7", 61, 2, 1, 2, 70);
			d.cfg[0] |= 0x80 | (1 << 2);
			d.cfg[1] = (byte) ((3 << 4) | 1);
			d.run(schedule(2, 25.0, 32, 500_000, 2, () -> fields16(96)), 2);
			d.write();
		}
	}

	/** Where the parser starts afresh, and where it starts a new CSV for a sensor. */
	static void splits() throws Exception {
		// A configuration change (the LIS2DW12's range), then a reset (a new boot, its reason, the
		// reset counter and the first payload index after it), then the LED currents changing, which
		// the parser does not take for a change.
		{
			Dev d = new Dev("config_change_and_reset", 62, 2, 1, 2, 99);
			d.cfg[0] |= 0x80 | (1 << 2);
			d.cfg[1] = (byte) ((3 << 4) | 1);
			d.resetCounter = 41;
			d.firstIndex = 300;
			d.index = 300;
			d.setClock(LocalDateTime.of(2026, 5, 2, 8, 0, 0), 0);
			d.run(schedule(2, 25.0, 32, 900_000, 4, () -> fields16(96)), 2);
			d.cfg[0] = (byte) (0x80 | 0x10 | (2 << 2));
			d.run(schedule(2, 25.0, 32, d.ucTicks + 2000, 2, () -> fields16(96)), 2);
			// A watchdog reset: the clock restarts, the RWC offset is kept by the host's next write.
			d.boot(0x02, 400_000);
			d.setClock(LocalDateTime.of(2026, 5, 2, 8, 10, 0), 0);
			d.run(schedule(2, 25.0, 32, d.ucTicks + 2000, 2, () -> fields16(96)), 2);
			d.cfg[19] = 0x33;
			d.cfg[23] = 0x11;
			d.run(schedule(2, 25.0, 32, d.lastBlock + Math.round(32 / 25.0 * 32768), 2, () -> fields16(96)), 2);
			d.write();
		}
		// Lost blocks: within a payload and between payloads, for the LIS2DW12 and the ADC.
		{
			Dev d = new Dev("gaps", 62, 2, 1, 2, 99);
			d.cfg[0] |= 0x80 | (1 << 2);
			d.cfg[1] = (byte) ((3 << 4) | 1);
			d.cfg[13] = (byte) 0x02;
			d.cfg[24] = 22;
			d.setClock(LocalDateTime.of(2026, 5, 2, 9, 0, 0), 0);
			List<Ev> ev = new ArrayList<Ev>();
			ev.addAll(schedule(2, 25.0, 32, 1_000_000, 8, () -> fields16(96), 2, 5));
			ev.addAll(schedule(1, 64.0, 96, 1_003_000, 4, () -> adcWords(96, true, -1, false), 3));
			d.run(ev, 3);
			d.write();
		}
		// Midnight inside a LIS2DW12 block, and between the ADC's blocks, in one payload.
		{
			Dev d = new Dev("midnight_inside_a_payload", 62, 2, 1, 2, 99);
			d.cfg[0] |= 0x80 | (1 << 2);
			d.cfg[1] = (byte) ((3 << 4) | 1);
			d.cfg[13] = (byte) 0x02;
			d.cfg[24] = 22;
			d.setClockAt(LocalDateTime.of(2026, 5, 2, 23, 59, 58), 1_000_000);
			List<Ev> ev = new ArrayList<Ev>();
			ev.addAll(schedule(2, 25.0, 32, 1_000_000 - 30_000, 4, () -> fields16(96)));
			ev.addAll(schedule(1, 64.0, 96, 1_000_000 - 20_000, 3, () -> adcWords(96, true, -1, false)));
			d.run(ev, 7);
			d.write();
		}
		// Midday between two payloads.
		{
			Dev d = new Dev("midday_between_payloads", 61, 2, 1, 2, 99);
			d.cfg[0] |= 0x80 | (1 << 2);
			d.cfg[1] = (byte) ((3 << 4) | 1);
			d.setClockAt(LocalDateTime.of(2026, 5, 3, 11, 59, 59), 700_000);
			d.run(schedule(2, 25.0, 32, 700_000 - 10_000, 4, () -> fields16(96)), 1);
			d.write();
		}
		// Midday between two blocks of a payload whose start is before it.
		{
			Dev d = new Dev("midday_between_blocks", 61, 2, 1, 2, 99);
			d.cfg[0] |= 0x80 | (1 << 2);
			d.cfg[1] = (byte) ((3 << 4) | 1);
			// After the second block's last sample and before the third's first.
			d.setClockAt(LocalDateTime.of(2026, 5, 3, 12, 0, 0), 742_600);
			d.run(schedule(2, 25.0, 32, 700_000, 4, () -> fields16(96)), 4);
			d.write();
		}
		// The clock set back between payloads (a resynchronisation) across midday: not a transition.
		{
			Dev d = new Dev("clock_set_back", 61, 2, 1, 2, 99);
			d.cfg[0] |= 0x80 | (1 << 2);
			d.cfg[1] = (byte) ((3 << 4) | 1);
			d.setClockAt(LocalDateTime.of(2026, 5, 3, 12, 0, 20), 700_000);
			d.run(schedule(2, 25.0, 32, 700_000, 2, () -> fields16(96)), 2);
			d.setClockAt(LocalDateTime.of(2026, 5, 3, 11, 59, 30), d.ucTicks);
			d.run(schedule(2, 25.0, 32, d.ucTicks + 3000, 2, () -> fields16(96)), 2);
			d.write();
		}
		// Midnight through the LSM6DSV's accel, gyro and mag and the ADC on a second-generation SR61-5,
		// and midday through its accel and gyro alone.
		{
			Dev d = new Dev("gen2_midnight_lsm6dsv_and_adc_sr61_5", 61, 5, 2, 2, 0);
			d.cfg[0] |= 0x40 | 0x20;
			d.cfg[14] = (byte) (0x05 | (0 << 4));
			d.cfg[15] = (byte) (0x05 | (1 << 4));
			d.cfg[16] = 0x01;
			d.cfg[25] = 0x04;
			d.cfg[13] = (byte) 0x02;
			d.cfg[24] = 22; // 64 Hz
			d.setClockAt(LocalDateTime.of(2026, 5, 4, 23, 59, 59), 500_000);
			List<Ev> ev = new ArrayList<Ev>();
			ev.addAll(schedule(6, 60.0, 30, 470_000, 6, () -> fifo(30, 30, 15)));
			ev.addAll(schedule(1, 64.0, 96, 480_000, 2, () -> adcWords(96, true, -1, false)));
			d.run(ev, 8);
			d.write();
		}
		{
			Dev d = new Dev("gen2_midday_lsm6dsv_sr68_10", 68, 10, 2, 2, 0);
			d.cfg[0] |= 0x40 | 0x20;
			d.cfg[14] = (byte) (0x04 | (2 << 4));
			d.cfg[15] = (byte) (0x04 | (3 << 4));
			d.setClockAt(LocalDateTime.of(2026, 5, 5, 12, 0, 0), 320_000);
			d.run(schedule(6, 30.0, 20, 280_000, 6, () -> fifo(20, 20, 0)), 3);
			d.write();
		}
	}

	/** Files the parser cannot read whole. */
	static void damage() throws Exception {
		// A payload whose CRC is wrong, between two good ones.
		{
			Dev d = new Dev("bad_crc", 61, 2, 1, 2, 99);
			d.cfg[0] |= 0x80 | (1 << 2);
			d.cfg[1] = (byte) ((3 << 4) | 1);
			d.setClock(LocalDateTime.of(2026, 6, 1, 14, 0, 0), 0);
			d.corruptPayload = 1;
			d.run(schedule(2, 25.0, 32, 300_000, 6, () -> fields16(96)), 2);
			d.write();
		}
		// A file cut short inside its last payload.
		{
			Dev d = new Dev("cut_short", 61, 2, 1, 2, 99);
			d.cfg[0] |= 0x80 | (1 << 2);
			d.cfg[1] = (byte) ((3 << 4) | 1);
			d.cutShort = 150;
			d.run(schedule(2, 25.0, 32, 300_000, 4, () -> fields16(96)), 2);
			d.write();
		}
		// An erased bank (every byte 0xFF) after a good payload.
		{
			Dev d = new Dev("erased_bank", 61, 2, 1, 2, 99);
			d.cfg[0] |= 0x80 | (1 << 2);
			d.cfg[1] = (byte) ((3 << 4) | 1);
			d.trailer = new byte[24];
			Arrays.fill(d.trailer, (byte) 0xFF);
			d.run(schedule(2, 25.0, 32, 300_000, 2, () -> fields16(96)), 2);
			d.write();
		}
		// Twenty-four bytes of 0xFF: an erased bank on its own.
		{
			Dev d = new Dev("erased_only", 61, 2, 1, 2, 99);
			d.trailer = new byte[24];
			Arrays.fill(d.trailer, (byte) 0xFF);
			d.write();
		}
		// A block of a sensor ID the parser has no length for (flicker), then a good payload.
		{
			Dev d = new Dev("unknown_block", 68, 9, 2, 2, 0);
			d.cfg[0] |= 0x40;
			d.cfg[14] = (byte) (0x03 | (1 << 4));
			List<Ev> ev = new ArrayList<Ev>();
			ev.addAll(schedule(6, 15.0, 6, 300_000, 4, () -> fifo(6, 0, 0)));
			ev.add(new Ev(10, 310_000, random(20)));
			ev.sort(Comparator.comparingLong(e -> e.ticks));
			d.run(ev, 3);
			d.write();
		}
		// The algorithm hub's blocks, which the parser has no decoder for, among the LSM6DSV's.
		{
			Dev d = new Dev("algo_hub_block", 68, 9, 2, 2, 0);
			d.cfg[0] |= 0x40;
			d.cfg[14] = (byte) (0x03 | (1 << 4));
			d.cfg[25] = 0x20;
			d.cfg[29] = 0x11;
			List<Ev> ev = new ArrayList<Ev>();
			ev.addAll(schedule(6, 15.0, 6, 300_000, 4, () -> fifo(6, 0, 0)));
			ev.addAll(schedule(8, 1.0, 3, 320_000, 1, () -> hub(3)));
			d.run(ev, 3);
			d.write();
		}
		// An LIS2DW12 whose rate is off (code 0) in the header, and the ADC beside it.
		{
			Dev d = new Dev("rate_off", 62, 2, 1, 2, 99);
			d.cfg[0] |= 0x80 | (1 << 2);
			d.cfg[1] = (byte) ((0 << 4) | 1);
			d.cfg[13] = (byte) 0x02;
			d.cfg[24] = 22;
			List<Ev> ev = new ArrayList<Ev>();
			ev.addAll(schedule(2, 25.0, 32, 300_000, 2, () -> fields16(96)));
			ev.addAll(schedule(1, 64.0, 96, 301_000, 2, () -> adcWords(96, true, -1, false)));
			d.run(ev, 2);
			d.write();
		}
	}

	/** The real-world clock: never set, then set, across files and boots; and the light's rate field. */
	static void clock() throws Exception {
		// One boot (reset counter 9): two payloads before the clock is set, in their own file, then the
		// payloads after it, in the next file.
		{
			Dev d = new Dev("rtc_unset_file", 62, 2, 1, 2, 99);
			d.cfg[0] |= 0x80 | (1 << 2);
			d.cfg[1] = (byte) ((3 << 4) | 1);
			d.resetCounter = 9;
			d.firstIndex = 120;
			d.index = 120;
			d.run(schedule(2, 25.0, 32, 2_000_000, 4, () -> fields16(96)), 2);
			d.write();
			Dev e = d.next("rtc_set_file");
			e.setClock(LocalDateTime.of(2026, 7, 21, 16, 42, 7), 20000);
			e.run(schedule(2, 25.0, 32, d.ucTicks + 3000, 4, () -> fields16(96)), 2);
			e.write();
			// Another boot's file, whose clock is never set.
			Dev f = e.next("rtc_other_boot_file");
			f.boot(0x01, 50_000);
			f.run(schedule(2, 25.0, 32, f.ucTicks + 3000, 2, () -> fields16(96)), 2);
			f.write();
		}
		// The clock set part way through one file.
		{
			Dev d = new Dev("rtc_set_within_file", 61, 2, 1, 2, 99);
			d.cfg[0] |= 0x80 | (1 << 2);
			d.cfg[1] = (byte) ((3 << 4) | 1);
			d.resetCounter = 3;
			d.run(schedule(2, 25.0, 32, 400_000, 4, () -> fields16(96)), 2);
			d.setClock(LocalDateTime.of(2026, 7, 22, 9, 30, 0), 777);
			d.run(schedule(2, 25.0, 32, d.ucTicks + 2000, 2, () -> fields16(96)), 2);
			d.write();
		}
		// The ambient light's rate field: not stored (firmware before v2.02.000), stored as 0 by
		// v2.02.000 (a firmware fault), and a reserved index.
		{
			int[][] fields = { { 2, 1, 3, 0 }, { 2, 2, 0, 0 }, { 2, 2, 0, 9 } };
			String[] names = { "light_rate_not_stored", "light_rate_zero_on_v2_02", "light_rate_reserved" };
			for (int i = 0; i < fields.length; i++) {
				Dev d = new Dev(names[i], 68, 9, fields[i][0], fields[i][1], fields[i][2]);
				d.cfg[0] |= 0x40;
				d.cfg[14] = (byte) (0x03 | (1 << 4));
				d.cfg[25] = 0x08;
				d.cfg[26] = (byte) (0 | (fields[i][3] << 3));
				d.cfg[27] = 0;
				List<Ev> ev = new ArrayList<Ev>();
				ev.addAll(schedule(7, 1.0, 10, 500_000, 3, () -> random(180)));
				ev.addAll(schedule(6, 15.0, 15, 480_000, 3, () -> fifo(15, 0, 0)));
				d.run(ev, 3);
				d.write();
			}
		}
		// The clock set near 1970 on a device most of a day after its boot: the parser times each block
		// back on the microcontroller's clock and then adds the offset, which here is not the same as
		// timing it back from the real-world end.
		{
			Dev d = new Dev("clock_near_the_epoch_sr68_9", 68, 9, 2, 2, 0);
			d.cfg[0] |= 0x40 | 0x20;
			d.cfg[14] = (byte) (0x05 | (1 << 4));
			d.cfg[15] = (byte) (0x05 | (2 << 4));
			d.offMinutes = 1519;
			d.offTicks = 751_903;
			d.run(schedule(6, 60.0, 30, 2_675_342_405L, 4, () -> fifo(30, 30, 0)), 2);
			d.write();
		}
	}

	/**
	 * The second-generation Pulse+'s PPG through its algorithm hub from firmware v2.02.000 (DEV-1593;
	 * verisense-firmware docs/VERISENSE_SENSOR_DATA_STORAGE_FORMAT.md §4.4, hal_algoHubStream.c
	 * copyAlgoPpgSampleBufferAndReset): a sample count, then that many samples of the channels header
	 * byte 17 has on, green, IR and red in that order (blue ignored), green on photodiode 1 and IR and
	 * red on photodiode 2, each a signed 24-bit value least significant first (DEV-1619: the
	 * MAX86176's 20-bit reading, its FIFO tag
	 * stripped and its sign extended). Each file's first sample holds the extremes: full scale,
	 * 0x07FFFF, which an exposure overflow reads; the least, 0xF80000; and -1. Each block holds what
	 * one drain of the hub read, so the counts vary. 25 Hz, or 200 Hz where PPG_SR (header byte 21,
	 * bits 4-2) is 2 or above, a block of at most 24 samples.
	 */
	static void hubPpg() throws Exception {
		// Green and red at 25 Hz: 6 bytes a sample.
		{
			Dev d = new Dev("gen2_ppg_hub_counted_sr68_9", 68, 9, 2, 2, 0);
			d.cfg[13] = (byte) (0x40 | 0x20);
			d.cfg[17] = (byte) ((2 << 5) | (0 << 2));
			List<Ev> ev = hubPpgBlocks(25.0, 2, 700_000, 6, 7, 6, 32);
			first(ev, FULL_SCALE, LEAST, MINUS_ONE);
			d.run(ev, 2);
			d.write();
		}
		// IR alone at 200 Hz on an SR68-10, beside the battery: 3 bytes a sample, and the next block
		// found by the count.
		{
			Dev d = new Dev("gen2_ppg_hub_ir_200hz_sr68_10", 68, 10, 2, 2, 0);
			d.cfg[13] = (byte) (0x10 | 0x02);
			d.cfg[17] = (byte) ((2 << 5) | (2 << 2));
			d.cfg[24] = 28; // 16 Hz
			List<Ev> ev = new ArrayList<Ev>();
			ev.addAll(hubPpgBlocks(200.0, 1, 900_000, 24, 24, 24, 9));
			first(ev, FULL_SCALE, LEAST);
			ev.addAll(schedule(1, 16.0, 96, 905_000, 1, () -> adcWords(96, true, -1, false)));
			d.run(ev, 3);
			d.write();
		}
		// All three with blue's bit as well, which the hub ignores, and PPG_SR at 100 Hz, which is 25
		// Hz here: 9 bytes a sample.
		{
			Dev d = new Dev("gen2_ppg_hub_all_sr68_9", 68, 9, 2, 2, 0);
			d.cfg[13] = (byte) (0x40 | 0x20 | 0x10 | 0x04);
			d.cfg[17] = (byte) ((2 << 5) | (1 << 2));
			List<Ev> ev = hubPpgBlocks(25.0, 3, 1_100_000, 5, 6);
			first(ev, MINUS_ONE, FULL_SCALE, LEAST);
			d.run(ev, 2);
			d.write();
		}
	}

	static final byte[] FULL_SCALE = { (byte) 0xFF, (byte) 0xFF, 0x07 };
	static final byte[] LEAST = { 0x00, 0x00, (byte) 0xF8 };
	static final byte[] MINUS_ONE = { (byte) 0xFF, (byte) 0xFF, (byte) 0xFF };

	/** The first hub PPG block's first values, after its count, set to `values`. */
	static void first(List<Ev> ev, byte[]... values) {
		for (int i = 0; i < values.length; i++) {
			System.arraycopy(values[i], 0, ev.get(0).data, 1 + 3 * i, 3);
		}
	}

	/** Hub PPG blocks of `counts` samples of `channels` channels at `hz`, back to back, the first
	 * ending at `first`. */
	static List<Ev> hubPpgBlocks(double hz, int channels, long first, int... counts) {
		List<Ev> ev = new ArrayList<Ev>();
		long t = first;
		for (int k = 0; k < counts.length; k++) {
			if (k > 0) {
				t += Math.round(counts[k] / hz * 32768);
			}
			byte[] b = random(1 + 3 * channels * counts[k]);
			b[0] = (byte) counts[k];
			ev.add(new Ev(4, t, b));
		}
		return ev;
	}

	// --- The simulated device ----------------------------------------------------------------------

	/** A block the firmware records: its sensor, its last sample's time on the device's clock (ticks
	 * since boot), and its samples. */
	static class Ev {
		int id;
		long ticks;
		byte[] data;

		Ev(int id, long ticks, byte[] data) {
			this.id = id;
			this.ticks = ticks;
			this.data = data;
		}
	}

	interface Data {
		byte[] make();
	}

	/** `n` blocks of `samples` at `hz`, the first ending at `first`; the blocks numbered in `lost`
	 * are left out, as the firmware loses a FIFO it cannot store. */
	static List<Ev> schedule(int id, double hz, int samples, long first, int n, Data data, int... lost) {
		List<Ev> ev = new ArrayList<Ev>();
		int k = 0;
		for (int made = 0; made < n; k++) {
			boolean skip = false;
			for (int l : lost) {
				skip |= l == k;
			}
			long t = first + Math.round(k * samples / hz * 32768);
			byte[] b = data.make();
			if (!skip) {
				ev.add(new Ev(id, t, b));
				made++;
			}
		}
		return ev;
	}

	/** A device: its board and firmware, its clocks, its counters and its configuration bytes, and
	 * the file it writes. */
	static class Dev {
		String name;
		int hw, rev, major, minor, internal;
		int design;
		/** The microcontroller's clock, in ticks since boot, and its last block's end. */
		long ucTicks = 0;
		long lastBlock = 0;
		/** The real-world clock's offset from it, in ticks (offset minutes and ticks as the firmware
		 * keeps them). */
		long offMinutes = 0, offTicks = 0;
		int resetCounter = 0, firstIndex = 0, index = 0;
		int resetReason = 0xFF;
		byte[] cfg;
		ByteArrayOutputStream file = new ByteArrayOutputStream();
		int payloads = 0;
		int corruptPayload = -1;
		int cutShort = 0;
		byte[] trailer = null;
		int temperature = 92;
		int battery = 3850;

		Dev(String name, int hw, int rev, int major, int minor, int internal) {
			this.name = name;
			this.hw = hw;
			this.rev = rev;
			this.major = major;
			this.minor = minor;
			this.internal = internal;
			design = design(major, minor, internal);
			// The configuration's length (PayloadContentsDetails.calculatePayloadConfigBytesSize).
			int n = 2 + 4 + 1 + 4 + 5 + 1 + 2 + (design >= 7 ? 1 : 0) + (design >= 8 ? 4 : 0) + (design >= 12 ? 1 : 0)
					+ (design >= 13 ? 7 : 0);
			cfg = new byte[n];
			cfg[0] = 0x10;
		}

		/** The next file of the same device. */
		Dev next(String name) {
			Dev d = new Dev(name, hw, rev, major, minor, internal);
			d.ucTicks = ucTicks;
			d.offMinutes = offMinutes;
			d.offTicks = offTicks;
			d.resetCounter = resetCounter;
			d.firstIndex = firstIndex;
			d.index = index;
			d.cfg = cfg.clone();
			return d;
		}

		/** A reset: the clock from `ticks`, the RWC offsets lost (RAM-only), the counter on, the
		 * reason in the next payload, and the first payload index after it. */
		void boot(int reason, long ticks) {
			ucTicks = ticks;
			offMinutes = 0;
			offTicks = 0;
			resetCounter++;
			resetReason = reason;
			firstIndex = index;
		}

		/** setRWC (hal_rtc.c) at the device's current time, to `when`. */
		void setClock(LocalDateTime when, int ticks) {
			long rwcMinutes = when.toEpochSecond(ZoneOffset.UTC) / 60;
			long nowMinutes = ucTicks / TPM;
			long nowTicks = ucTicks % TPM;
			offMinutes = rwcMinutes - nowMinutes;
			offTicks = 0;
			if (nowTicks > ticks) {
				offMinutes--;
				offTicks = TPM;
			}
			offTicks += ticks - nowTicks;
		}

		/** The clock set so that `ucAt` (ticks since boot) is `when`. */
		void setClockAt(LocalDateTime when, long ucAt) {
			long at = when.toEpochSecond(ZoneOffset.UTC) * 32768;
			long offset = at - ucAt;
			offMinutes = Math.floorDiv(offset, TPM);
			offTicks = Math.floorMod(offset, TPM);
		}

		long offset() {
			return offMinutes * TPM + offTicks;
		}

		void run(List<Ev> ev, int perPayload) {
			run(ev, perPayload, 500);
		}

		/** Records the blocks in time order, `perPayload` a payload, each packaged `delay` ticks after
		 * its last block. */
		void run(List<Ev> ev, int perPayload, int delay) {
			ev = new ArrayList<Ev>(ev);
			ev.sort(Comparator.comparingLong(e -> e.ticks));
			List<Ev> current = new ArrayList<Ev>();
			for (Ev e : ev) {
				current.add(e);
				if (current.size() == perPayload) {
					payload(current, current.get(current.size() - 1).ticks + delay);
					current.clear();
				}
			}
			if (!current.isEmpty()) {
				payload(current, current.get(current.size() - 1).ticks + delay);
			}
		}

		/** PayloadPackaging (recordBuffers.c). */
		void payload(List<Ev> blocks, long packagedAt) {
			ucTicks = packagedAt;
			ByteArrayOutputStream body = new ByteArrayOutputStream();
			byte[] c = cfg.clone();
			c[2] = (byte) major;
			c[3] = (byte) minor;
			c[4] = (byte) internal;
			c[5] = (byte) (internal >> 8);
			c[6] = (byte) resetReason;
			c[7] = (byte) resetCounter;
			c[8] = (byte) (resetCounter >> 8);
			c[9] = (byte) firstIndex;
			c[10] = (byte) (firstIndex >> 8);
			c[11] = (byte) hw;
			c[12] = (byte) rev;
			resetReason = 0xFF;
			body.write(c, 0, c.length);
			lastBlock = blocks.get(blocks.size() - 1).ticks;
			for (Ev e : blocks) {
				// Before payload design v11 the blocks carry the real-world clock's ticks.
				long t = design >= 11 ? e.ticks : e.ticks + offset();
				body.write(e.id);
				body.write((int) (Math.floorMod(t, (long) TPM) & 0xFF));
				body.write((int) ((Math.floorMod(t, (long) TPM) >> 8) & 0xFF));
				body.write((int) ((Math.floorMod(t, (long) TPM) >> 16) & 0xFF));
				body.write(e.data, 0, e.data.length);
			}
			long rwc = packagedAt + offset();
			if (design >= 11) {
				le(body, offMinutes, 4);
				le(body, offTicks, 3);
			} else {
				le(body, Math.floorDiv(rwc, (long) TPM), 4);
				if (design >= 9) {
					le(body, Math.floorMod(rwc, (long) TPM), 3);
				}
			}
			le(body, temperature + payloads, 2);
			le(body, battery - payloads, 2);
			if (design >= 10) {
				le(body, packagedAt / TPM, 4);
				le(body, packagedAt % TPM, 3);
			}
			byte[] b = body.toByteArray();
			byte[] p = new byte[4 + b.length + 2];
			// From payload design v8 the length counts the configuration (recordBuffers.c,
			// PayloadPackaging); before, the contents alone (PayloadDetails.calculateRamBlockDataLength).
			int length = design >= 8 ? b.length : b.length - c.length;
			p[0] = (byte) index;
			p[1] = (byte) (index >> 8);
			p[2] = (byte) length;
			p[3] = (byte) (length >> 8);
			System.arraycopy(b, 0, p, 4, b.length);
			int crc = new CRC16CCITT().computeCrc(Arrays.copyOf(p, p.length - 2));
			p[p.length - 2] = (byte) crc;
			p[p.length - 1] = (byte) (crc >> 8);
			if (payloads == corruptPayload) {
				p[p.length / 2] ^= 0x5A;
			}
			file.write(p, 0, p.length);
			index = (index + 1) & 0xFFFF;
			payloads++;
		}

		void write() throws Exception {
			if (trailer != null) {
				file.write(trailer, 0, trailer.length);
			}
			byte[] bytes = file.toByteArray();
			if (cutShort > 0) {
				bytes = Arrays.copyOf(bytes, bytes.length - cutShort);
			}
			file.reset();
			payloads = 0;
			parse(name, bytes);
		}
	}

	static void le(ByteArrayOutputStream b, long v, int n) {
		for (int i = 0; i < n; i++) {
			b.write((int) ((v >> (8 * i)) & 0xFF));
		}
	}

	/** The driver's payload design for a firmware version (PayloadContentsDetails). */
	static int design(int major, int minor, int internal) {
		int[][] steps = { { 1, 2, 73, 8 }, { 1, 2, 74, 9 }, { 1, 2, 85, 10 }, { 1, 2, 87, 11 }, { 1, 2, 88, 12 }, { 2, 0, 4, 13 } };
		int design = 7;
		for (int[] s : steps) {
			if (major > s[0] || (major == s[0] && (minor > s[1] || (minor == s[1] && internal >= s[2])))) {
				design = s[3];
			}
		}
		return design;
	}

	// --- Sample data -------------------------------------------------------------------------------

	static long random() {
		seed = seed * 6364136223846793005L + 1442695040888963407L;
		return seed >>> 33;
	}

	static byte[] random(int n) {
		byte[] b = new byte[n];
		for (int i = 0; i < n; i++) {
			b[i] = (byte) random();
		}
		return b;
	}

	/** `n` 16-bit fields, LSB first: real-looking, full scale, negative and zero, then pseudo-random. */
	static byte[] fields16(int n) {
		int[] pattern = { 1000, -1000, 4096, 32767, -32768, 0, -1, 1, 16384, -16384 };
		byte[] b = new byte[2 * n];
		for (int i = 0; i < n; i++) {
			int v = i < pattern.length && random() % 3 == 0 ? pattern[i] : (short) random();
			b[2 * i] = (byte) v;
			b[2 * i + 1] = (byte) (v >> 8);
		}
		return b;
	}

	/** `n` PPG counts, 24 bits most significant first. */
	static byte[] ppg24(int n) {
		byte[] b = new byte[3 * n];
		for (int i = 0; i < n; i++) {
			long v = random() & 0x7FFFF;
			b[3 * i] = (byte) (v >> 16);
			b[3 * i + 1] = (byte) (v >> 8);
			b[3 * i + 2] = (byte) v;
		}
		return b;
	}

	/** An ADC block of `samples`: the battery's word (with the USB and charger bits) if on, the GSR's
	 * at `gsr` (4: auto-range, the range in bits 15-14; -1: off) and the charging voltage's. */
	static byte[] adcWords(int samples, boolean battery, int gsr, boolean vprog) {
		ByteArrayOutputStream b = new ByteArrayOutputStream();
		for (int i = 0; i < samples; i++) {
			if (battery) {
				le(b, 2200 + random() % 600 | ((random() % 4) << 13) | ((random() % 2) << 15), 2);
			}
			if (gsr >= 0) {
				long code = random() % 4096;
				if (i % 7 == 3) {
					code = random() % 1200;
				}
				le(b, code | (gsr == 4 ? (random() % 4) << 14 : 0), 2);
			}
			if (vprog) {
				le(b, random() % 4096, 2);
			}
		}
		byte[] bytes = b.toByteArray();
		return Arrays.copyOf(bytes, 192);
	}

	/** An LSM6DSV FIFO: `accel` accel, `gyro` gyro and `mag` mag entries interleaved, and a timestamp
	 * entry. */
	static byte[] fifo(int accel, int gyro, int mag) {
		List<byte[]> entries = new ArrayList<byte[]>();
		int n = Math.max(accel, gyro);
		for (int i = 0; i < n; i++) {
			if (i < gyro) {
				entries.add(entry(0x01));
			}
			if (i < accel) {
				entries.add(entry(0x02));
			}
			if (i < mag) {
				entries.add(entry(0x0E));
			}
			if (i == n / 2) {
				entries.add(entry(0x04));
			}
		}
		ByteArrayOutputStream b = new ByteArrayOutputStream();
		le(b, entries.size(), 2);
		for (byte[] e : entries) {
			b.write(e, 0, e.length);
		}
		return b.toByteArray();
	}

	static byte[] entry(int tag) {
		byte[] e = random(7);
		e[0] = (byte) (tag << 3 | (e[0] & 0x06));
		return e;
	}

	/** An algorithm hub block: its sample count, then 14 bytes a sample. */
	static byte[] hub(int n) {
		byte[] b = random(1 + 14 * n);
		b[0] = (byte) n;
		return b;
	}

	// --- The parser ---------------------------------------------------------------------------------

	/** The device the parser parses into, recording each sample it makes. */
	@SuppressWarnings("serial")
	static class Capture extends VerisenseDeviceAdvanced {
		static List<String> samples = new ArrayList<String>();

		Capture() {
			super(COMMUNICATION_TYPE.SD);
		}

		@Override
		protected void dataHandler(ObjectCluster ojc) {
			samples.add(sampleLine(ojc, null));
		}
	}

	static void parse(String name, byte[] bytes) throws Exception {
		out.println("FILE\t" + name + "\t" + hex(bytes));

		// AsmBinaryFileParse itself, as the PC and AWS parsers call it.
		Capture.samples = new ArrayList<String>();
		String dir = scratch + "/" + name;
		new File(dir).mkdirs();
		AsmCsvWriterSensorData.tempDir = dir + "/";
		List<String> csvs = new ArrayList<String>();
		FileManager fileManager = new FileManager();
		AsmBinaryFileParse real = new AsmBinaryFileParse(new AsmBinaryFileParseCallback() {
			@Override
			public void filesReadyToSave(File[] files, String destFolder) {
				for (File f : files) {
					csvs.add(f.getName() + "\t" + dataLines(f));
				}
			}
		}, fileManager);
		real.verisenseDevice = new Capture();
		real.calibrationFileManager = new CalibrationFileManager(fileManager, real.verisenseDevice);
		String realEnd = "ok";
		try {
			real.parseFile(new ByteArrayInputStream(bytes), "260101_000000_00000.bin", "participant", "sensor", dir + "/sensor",
					bytes.length, null);
		} catch (Throwable e) {
			realEnd = e.getClass().getSimpleName() + ": " + e.getMessage();
		}
		List<String> realSamples = Capture.samples;

		// The same steps written out.
		Capture.samples = new ArrayList<String>();
		console.reset();
		String end = steps(name, bytes);
		for (String line : console.toString("UTF-8").split("\n")) {
			if (line.startsWith("WARNING!!! Firmware")) {
				out.println("WARN\t" + name + "\t" + line.trim());
			}
		}
		out.println("END\t" + name + "\t" + end);
		if (!realSamples.equals(Capture.samples) || !realEnd.equals(end)) {
			out.println("MISMATCH\t" + name + "\t" + realEnd + "\t" + realSamples.size() + "\t" + Capture.samples.size());
			System.exit(1);
		}
		for (String c : csvs) {
			if (!c.contains("Metadata") && !c.contains("NonWear")) {
				out.println("CSV\t" + name + "\t" + c.replaceFirst("^\\d{6}_\\d{6}_", ""));
			}
		}
	}

	static String dataLines(File f) {
		try {
			for (String line : new String(Files.readAllBytes(f.toPath()), StandardCharsets.UTF_8).split("\n")) {
				int at = line.indexOf("Data line count = ");
				if (at >= 0) {
					return line.substring(at + "Data line count = ".length()).trim();
				}
			}
		} catch (IOException e) {
			throw new RuntimeException(e);
		}
		return "?";
	}

	/** AsmBinaryFileParse.parseBinaryFile, step by step, printing what each step makes. */
	static String steps(String name, byte[] bytes) throws Exception {
		Capture device = new Capture();
		UtilCsvSplitting.clearMapOfSamplingRateLimitsPerSensor();
		int qty = 0;
		PayloadDetails previous = null;
		Map<SENSORS, DataBlockDetails> latest = new HashMap<SENSORS, DataBlockDetails>();
		InputStream in = new BufferedInputStream(new ByteArrayInputStream(bytes));
		int byteIndex = 0;
		int p = -1;
		try {
			while (true) {
				if (byteIndex >= bytes.length) {
					break;
				}
				PayloadDetails pd = new PayloadDetails();
				pd.parsePayload(in, false, byteIndex);
				p++;
				boolean crc = pd.checkCrc();
				out.println("PAYLOAD\t" + name + "\t" + p + "\t" + byteIndex + "\t" + pd.payloadIndex + "\t" + pd.payloadLengthBytesValue + "\t"
						+ (crc ? 1 : 0));
				if (crc) {
					byte[] config = pd.payloadConfig;
					if (qty > 0) {
						byte[] before = device.getShimmerConfigBytes();
						boolean reset = device.isPayloadDesignV2orAbove()
								&& config[AsmBinaryFileConstants.PAYLOAD_CONFIG_BYTE_INDEX.RESET_REASON] != RESET_REASON.CLEARED.bitMask;
						if (changed(device, before, config) || reset) {
							out.println("RESTART\t" + name + "\t" + p + "\t" + (reset ? "reset" : "config"));
							UtilCsvSplitting.clearMapOfSamplingRateLimitsPerSensor();
							qty = 0;
							previous = null;
							latest.clear();
							device.resetCalibParamAndAlgorithmBuffers();
						}
					}
					if (qty == 0) {
						device.configBytesParseAndInitialiseAlgorithms(config, COMMUNICATION_TYPE.SD);
						if (device.getSamplingRateShimmer() == 0.0) {
							throw new IOException("Sampling frequency is zero. Exiting...");
						}
					} else {
						if (device.isPayloadDesignV2orAbove()) {
							device.setResetReason(config[AsmBinaryFileConstants.PAYLOAD_CONFIG_BYTE_INDEX.RESET_REASON]);
						}
						if (device.isPayloadDesignV7orAbove() && device.isHwPpgAndAnyMaxChEnabled()) {
							AbstractSensor ppg = device.getAbstractSensorPpg();
							ppg.configBytesParse(device, config, COMMUNICATION_TYPE.SD);
						}
					}
					device.clearMapOfSensorClassKeysForDataBlockId();
					PayloadContentsDetails pcd = pd.parsePayloadContentsHeaderFooter(pd.ramBlockDataBytes, pd.payloadIndex, device,
							byteIndex + pd.payloadHeaderLength);
					if (qty == 0 && pcd instanceof PayloadContentsDetailsV1_7) {
						PayloadContentsDetailsV1_7.updateExpectedPayloadTsDiffLimits((PayloadContentsDetailsV1_7) pcd);
					}
					if (pcd == null) {
						break;
					}
					if (qty > 0) {
						String transition = transition(previous.payloadContentsDetails, pcd);
						if (transition != null) {
							out.println("RESTART\t" + name + "\t" + p + "\t" + transition);
							UtilCsvSplitting.clearMapOfSamplingRateLimitsPerSensor();
							qty = 0;
							previous = null;
							latest.clear();
						}
					}
					pcd.parsePayloadSensorData();
					printPayload(name, p, pcd);
					segments(name, p, pcd, latest);
					previous = pd;
					qty++;
				}
				byteIndex += pd.payloadWithoutCrc.length + BYTE_COUNT.PAYLOAD_FOOTER + pd.payloadWhiteSpace;
			}
		} catch (Throwable e) {
			return e.getClass().getSimpleName() + ": " + e.getMessage();
		}
		return "ok";
	}

	/** AsmBinaryFileParse.hasAnyConfigByteChanged. */
	static boolean changed(VerisenseDeviceAdvanced device, byte[] before, byte[] now) {
		if (before.length != now.length) {
			return true;
		}
		for (int i = 0; i < before.length; i++) {
			if (before[i] != now[i]) {
				if (i == AsmBinaryFileConstants.PAYLOAD_CONFIG_BYTE_INDEX.RESET_REASON && now[i] == RESET_REASON.CLEARED.bitMask) {
					continue;
				}
				if (device.isPayloadDesignV8orAbove() && i >= AsmBinaryFileConstants.PAYLOAD_CONFIG_BYTE_INDEX.PAYLOAD_CONFIG7
						&& i <= AsmBinaryFileConstants.PAYLOAD_CONFIG_BYTE_INDEX.PAYLOAD_CONFIG12) {
					continue;
				} else if (device.isPayloadDesignV7orAbove() && i >= AsmBinaryFileConstants.PAYLOAD_CONFIG_BYTE_INDEX.PAYLOAD_CONFIG4
						&& i <= AsmBinaryFileConstants.PAYLOAD_CONFIG_BYTE_INDEX.PAYLOAD_CONFIG8) {
					continue;
				}
				return true;
			}
		}
		return false;
	}

	/** AsmBinaryFileParse.manageCsvSplittingBasedOnTime, for payload designs from v8. */
	static String transition(PayloadContentsDetails before, PayloadContentsDetails now) {
		double previous = before.getEndTimeRwcMs();
		double current = now.getStartTimeRwcMs();
		boolean forward = current > previous;
		if (forward && PayloadContentsDetails.SPLIT_CSVS_AT_MIDDAY_AND_MIDNIGHT && UtilVerisenseDriver.isTransistionMidday(previous, current)) {
			return "midday";
		}
		if (forward && PayloadContentsDetails.SPLIT_CSVS_AT_MIDDAY_AND_MIDNIGHT && UtilVerisenseDriver.isTransistionMidnight(previous, current)) {
			return "midnight";
		}
		return null;
	}

	/** savePayloadContentsToCSVs's decisions for a sensor's data CSVs: a new CSV at the first block
	 * after a start, at each of the payload's segments after its first, and at its first where it does
	 * not follow on from the sensor's last block. */
	static void segments(String name, int p, PayloadContentsDetails pcd, Map<SENSORS, DataBlockDetails> latest) throws Exception {
		List<DataBlockDetails> order = blocks(pcd);
		for (Entry<SENSORS, List<DataSegmentDetails>> e : pcd.getMapOfDataSegmentsPerSensor().entrySet()) {
			SENSORS key = e.getKey();
			List<DataSegmentDetails> segs = e.getValue();
			for (int i = 0; i < segs.size(); i++) {
				List<DataBlockDetails> blocks = segs.get(i).getListOfDataBlocks();
				DataBlockDetails first = blocks.get(0);
				String reason = null;
				if (!latest.containsKey(key)) {
					reason = "start";
				} else if (i > 0) {
					reason = first.isResultOfSplitAtMiddayOrMidnight() ? "transition" : "gap";
				} else {
					DataSegmentDetails before = new DataSegmentDetails();
					before.addDataBlock(latest.get(key));
					reason = UtilCsvSplitting.isDataBlockContinuous(key, before, first).isEmpty() ? null : "gap";
				}
				if (reason != null) {
					out.println("SEGMENT\t" + name + "\t" + key + "\t" + p + "\t" + order.indexOf(first) + "\t" + reason);
				}
				latest.put(key, blocks.get(blocks.size() - 1));
			}
		}
	}

	@SuppressWarnings("unchecked")
	static List<DataBlockDetails> blocks(PayloadContentsDetails pcd) throws Exception {
		Field f = PayloadContentsDetails.class.getDeclaredField("listOfDataBlocksInOrder");
		f.setAccessible(true);
		return (List<DataBlockDetails>) f.get(pcd);
	}

	static void printPayload(String name, int p, PayloadContentsDetails pcd) throws Exception {
		out.println("TIMES\t" + name + "\t" + p + "\t" + Double.toString(pcd.getStartTimeRwcMs()) + "\t" + Double.toString(pcd.getEndTimeRwcMs())
				+ "\t" + Double.toString(pcd.getTimeDetailsUcClock().getStartTimeMs()) + "\t"
				+ Double.toString(pcd.getTimeDetailsUcClock().getEndTimeMs()) + "\t" + pcd.getTemperatureUncal() + "\t"
				+ Double.toString(pcd.getTemperatureCal()) + "\t" + pcd.getBatteryVoltageCal());
		List<DataBlockDetails> order = blocks(pcd);
		for (int k = 0; k < order.size(); k++) {
			DataBlockDetails b = order.get(k);
			ObjectCluster[] ojcs = b.getOjcArray();
			out.println("BLOCK\t" + name + "\t" + p + "\t" + k + "\t" + b.dataBlockStartByteIndexInPayload + "\t" + b.datablockSensorId.ordinal() + "\t"
					+ b.splitDataBlockPart.ordinal() + "\t" + b.getSampleCount() + "\t" + Double.toString(b.getTimeDetailsRwc().getStartTimeMs()) + "\t"
					+ Double.toString(b.getTimeDetailsRwc().getEndTimeMs()) + "\t" + Double.toString(b.getTimeDetailsUcClock().getStartTimeMs())
					+ "\t" + Double.toString(b.getTimeDetailsUcClock().getEndTimeMs()));
			String columns = null;
			for (int j = 0; j < ojcs.length; j++) {
				if (ojcs[j] == null) {
					continue;
				}
				StringBuilder head = new StringBuilder("COLUMNS\t" + name + "\t" + p + "\t" + k);
				String line = sampleLine(ojcs[j], head);
				if (!head.toString().equals(columns)) {
					columns = head.toString();
					out.println(columns);
				}
				out.println("SAMPLE\t" + name + "\t" + p + "\t" + k + "\t" + j + "\t" + line);
			}
		}
	}

	/** A sample's time and values, Double.toString's, in the order the driver added its channels;
	 * the timestamp channels and the DERIVED formats left out. */
	static String sampleLine(ObjectCluster ojc, StringBuilder head) {
		StringBuilder sb = new StringBuilder(Double.toString(ojc.getTimestampMilliSecs()));
		for (String channel : ojc.getChannelNamesByInsertionOrder()) {
			if (channel.equals("Timestamp") || channel.startsWith("System_Timestamp") || channel.startsWith("Timestamp")) {
				continue;
			}
			List<FormatCluster> formats = new ArrayList<FormatCluster>(ojc.getCollectionOfFormatClusters(channel));
			formats.sort((a, b) -> b.mFormat.compareTo(a.mFormat));
			for (FormatCluster f : formats) {
				if (f.mFormat.equals("DERIVED")) {
					continue;
				}
				if (head != null) {
					head.append('\t').append(channel).append('|').append(f.mFormat).append('|').append(f.mUnits);
				}
				sb.append('\t').append(Double.toString(f.mData));
			}
		}
		return sb.toString();
	}

	static String hex(byte[] b) {
		StringBuilder sb = new StringBuilder();
		for (byte x : b) {
			sb.append(String.format("%02x", x & 0xFF));
		}
		return sb.toString();
	}
}
