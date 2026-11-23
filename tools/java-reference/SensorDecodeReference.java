import java.nio.file.Files;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

import com.shimmerresearch.driver.Configuration.COMMUNICATION_TYPE;
import com.shimmerresearch.driver.FormatCluster;
import com.shimmerresearch.driver.ObjectCluster;
import com.shimmerresearch.driver.calibration.CalibDetails.CALIB_READ_SOURCE;
import com.shimmerresearch.driverUtilities.ExpansionBoardDetails;
import com.shimmerresearch.driverUtilities.ShimmerVerDetails.FW_ID;
import com.shimmerresearch.driverUtilities.ShimmerVerDetails.HW_ID;
import com.shimmerresearch.driverUtilities.ShimmerVerObject;
import com.shimmerresearch.pcDriver.ShimmerPC;
import com.shimmerresearch.sensors.AbstractSensor.SENSORS;

/**
 * The channels shimmer-logandstream decoded last (DEV-1339): a Shimmer3R's high-g accel (ADXL371)
 * and second mag (LIS3MDL), the BMP581, a Shimmer3's BMP180, and the bridge amplifier, as the Java
 * driver decodes them, streamed and from SD data files.
 * <p>
 * Streamed: each case builds the driver's model as connecting would (the hardware and firmware
 * version, the expansion board, configBytesParse of a configuration, the pressure coefficients
 * reply as ShimmerBluetooth.processPressureCalibCoefficientsResponse applies it, calibByteDumpParse
 * of a calibration dump, then interpretInqResponse of an inquiry reply), and decodes synthetic
 * packets with buildMsg (BLUETOOTH). SD: each case configures a model from an SD data file's header
 * as ShimmerSDLog.processSDLogHeader does (that class is Consensys's, not the driver's, so its
 * steps are repeated here, in a subclass of the same name, which ShimmerObject's
 * interpretDataPacketFormat checks for), and decodes records with buildMsg (SD).
 * <p>
 * Each case prints its inputs as hex, then every channel buildMsg adds, in its order, CAL then
 * UNCAL with its units, and for each packet the values: Double.toString, "-" where the channel has
 * no value in that format (the driver adds no calibrated value for a pressure sensor it cannot
 * calibrate). The packets mix real-looking readings with full scale, negative and zero for every
 * field width, then a fixed pseudo-random sequence.
 *
 * <pre>
 * java -cp &lt;the driver's classpath&gt;;. SensorDecodeReference tests/data/config_write_devices.txt
 * </pre>
 */
public class SensorDecodeReference {

	static Map<String, String[]> devices = new HashMap<String, String[]>();
	static long seed = 20261029L;
	static int macIds = 0;

	/**
	 * A MAC ID of its own for each case's model: CalibDetailsBmp390 keeps its coefficients in a
	 * static map by MAC ID, so models sharing one would share them.
	 */
	static String nextMacId() {
		return String.format("00000000%04x", ++macIds);
	}

	/** The reference; the driver's own console lines go to stderr. */
	static java.io.PrintStream out = System.out;

	public static void main(String[] args) throws Exception {
		System.setOut(System.err);
		for (String line : Files.readAllLines(Paths.get(args[0]))) {
			if (!line.trim().isEmpty() && !line.startsWith("#")) {
				String[] f = line.trim().split("\\s+");
				devices.put(f[0], f);
			}
		}
		streamed();
		sd();
		shimmer3AltAccelMag();
	}

	// --- Streamed --------------------------------------------------------------------------------

	static final byte[] ALL_INERTIAL = { 0x00, 0x01, 0x02, 0x04, 0x05, 0x06, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x0A,
			0x0B, 0x0C, 0x07, 0x08, 0x09 };
	static final byte[] PRESSURE_GSR = { 0x1A, 0x1B, 0x1C };
	static final byte[] BRIDGE = { 0x27, 0x28, 0x1C };
	static final byte[] SHIMMER3_PRESSURE_BRIDGE = { 0x00, 0x01, 0x02, 0x03, 0x1A, 0x1B, 0x27, 0x28, 0x1C };

	/** The BMP180 datasheet's calibration coefficients, big-endian (BST-BMP180-DS000, 3.5). */
	static final int[] BMP180_DATASHEET = { 408, -72, -14383, 32741, 32757, 23153, 6190, 4, -32768, -8711, 2868 };
	/** A real BMP390's coefficients (registers 0x31-0x45), as CalibDetailsBmp390.main has them. */
	static final byte[] BMP390_COEFFICIENTS = unhex("e76bf04af9ab1c9b150601d249185f03fa3a0f07f5");

	static void streamed() throws Exception {
		String r = "shimmer3r_altparts", r1 = "shimmer3r_2f31", older = "shimmer3_older", newer = "shimmer3_3e36";

		// The high-g accel and the second mag at each of its ranges: the range from the inquiry, the
		// configuration's calibration blocks crafted (the second mag's for the range the configuration
		// names), and a dump with a record for each range.
		for (int range = 0; range < 4; range++) {
			byte[] config = config(r);
			setBits(config, 8, 5, 0x07, range);
			config(config, 133, block(new int[] { 25, -40, 3 }, new int[] { 11, 9, 10 }, new int[] { 2, 99, -1, 100, 0, 3, 0, -2, -100 }));
			config(config, 154, block(new int[] { -300, 120, 45 }, new int[] { 6800, 6900, 6700 }, new int[] { 100, 1, 0, -2, -99, 0, 0, 3, -100 }));
			streamedCase("shimmer3r_high_g_alt_mag_range_" + range, r, config, null, dump(r, range), inquiry(r, config, range, ALL_INERTIAL));
		}
		// The configuration names the second mag's range 1, the inquiry range 3: the inquiry's is the
		// one decoded with, and the configuration's block went to range 1's calibration.
		byte[] config = config(r);
		setBits(config, 8, 5, 0x07, 1);
		config(config, 154, block(new int[] { 10, 20, 30 }, new int[] { 3500, 3400, 3300 }, new int[] { 99, 0, 0, 0, -100, 0, 0, 0, -100 }));
		streamedCase("shimmer3r_alt_mag_range_from_the_inquiry", r, config, null, new byte[0], inquiry(r, config, 3, ALL_INERTIAL));
		// Defaults throughout: nothing calibrated in the configuration or the dump.
		config = config(r);
		Arrays.fill(config, 133, 175, (byte) 0xFF);
		streamedCase("shimmer3r_high_g_alt_mag_defaults", r, config, null, new byte[0], inquiry(r, config, 0, ALL_INERTIAL));
		// A board without them (SR48-8-1) streaming their channel IDs anyway.
		config = config(r1);
		streamedCase("shimmer3r_high_g_alt_mag_on_a_board_without_them", r1, config, null, new byte[0], inquiry(r1, config, 2, ALL_INERTIAL));

		// The BMP581: by the SR number (SR48-8-2) with no reply, as v1.01.006 NACKs the request; named
		// in-band on that board; named in-band on a BMP390 board (SR48-8-1); and a BMP390 named
		// in-band on the BMP581 board.
		String[] bmp581Board = with(r1, 48, 8, 2);
		String[] v1_1_6 = withFirmware(bmp581Board, 1, 1, 6);
		config = config(r1);
		streamedCase("shimmer3r_bmp581_by_sr_number", v1_1_6, config, null, new byte[0], inquiry(v1_1_6, config, 0, PRESSURE_GSR));
		streamedCase("shimmer3r_bmp581_in_band", bmp581Board, config, new byte[] { 3 }, new byte[0], inquiry(bmp581Board, config, 0, PRESSURE_GSR));
		String[] bmp390Board = devices.get(r1);
		streamedCase("shimmer3r_bmp581_in_band_on_a_bmp390_board", bmp390Board, config, new byte[] { 3 }, new byte[0],
				inquiry(bmp390Board, config, 0, PRESSURE_GSR));
		streamedCase("shimmer3r_bmp390_in_band_on_a_bmp581_board", bmp581Board, config, concat(new byte[] { 2 }, BMP390_COEFFICIENTS),
				new byte[0], inquiry(bmp581Board, config, 0, PRESSURE_GSR));

		// The BMP180, with the datasheet's coefficients, at each oversampling setting (the inquiry's;
		// the configuration says otherwise), with the bridge amplifier; at its defaults; and the
		// coefficient replies a board's sensor refuses.
		for (int oss = 0; oss < 4; oss++) {
			config = config(older);
			setBits(config, 9, 4, 0x03, 3 - oss);
			byte[] inquiry = inquiry(older, config, 0, SHIMMER3_PRESSURE_BRIDGE);
			setBits(inquiry, 5, 4, 0x03, oss); // config byte 3 of the inquiry: bits 28-29
			streamedCase("shimmer3_bmp180_oversampling_" + oss, older, config, concat(new byte[] { 0 }, bmp180Coefficients(BMP180_DATASHEET)),
					new byte[0], inquiry);
		}
		config = config(older);
		streamedCase("shimmer3_bmp180_defaults", older, config, null, new byte[0], inquiry(older, config, 0, SHIMMER3_PRESSURE_BRIDGE));
		streamedCase("shimmer3_bmp180_refuses_bmp280_coefficients", older, config, concat(new byte[] { 1 }, new byte[24]), new byte[0],
				inquiry(older, config, 0, SHIMMER3_PRESSURE_BRIDGE));
		config = config(newer);
		streamedCase("shimmer3_bmp280_refuses_bmp180_coefficients", newer, config, concat(new byte[] { 0 }, bmp180Coefficients(BMP180_DATASHEET)),
				new byte[0], inquiry(newer, config, 0, SHIMMER3_PRESSURE_BRIDGE));

		// The bridge amplifier board on each platform.
		String[] shimmer3Bridge = with(newer, 49, 4, 0), shimmer3rBridge = with(r1, 49, 4, 0);
		config = config(newer);
		streamedCase("shimmer3_bridge_amplifier", shimmer3Bridge, config, null, new byte[0], inquiry(shimmer3Bridge, config, 0, BRIDGE));
		config = config(r1);
		streamedCase("shimmer3r_bridge_amplifier", shimmer3rBridge, config, null, new byte[0], inquiry(shimmer3rBridge, config, 0, BRIDGE));
	}

	/**
	 * A Shimmer3's alternative accel (0x14-0x16, the MPU9x50/ICM-20948 accel, big-endian) and
	 * alternative mag (0x17-0x19, its magnetometer, little-endian), which the firmware sends 2
	 * bytes each (DEV-1451): with every other inertial sensor and the pressure sensor after them, on
	 * a newer board and on an older one (whose LSM303DLHC sends its mag X, Z, Y); the mag on its
	 * own; and an SD data file with both.
	 */
	static void shimmer3AltAccelMag() throws Exception {
		String older = "shimmer3_older", newer = "shimmer3_3e36";
		byte[] config = config(newer);
		streamedCase("shimmer3_alt_accel_alt_mag", newer, config, null, new byte[0], inquiry(newer, config, 0,
				new byte[] { 0x00, 0x01, 0x02, 0x03, 0x0A, 0x0B, 0x0C, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x14, 0x15, 0x16, 0x17,
						0x18, 0x19, 0x1A, 0x1B }));
		config = config(older);
		streamedCase("shimmer3_alt_accel_alt_mag_older_board", older, config, null, new byte[0], inquiry(older, config, 0,
				new byte[] { 0x00, 0x01, 0x02, 0x0A, 0x0B, 0x0C, 0x04, 0x05, 0x06, 0x07, 0x09, 0x08, 0x14, 0x15, 0x16, 0x17, 0x18,
						0x19 }));
		config = config(newer);
		streamedCase("shimmer3_alt_mag_alone", newer, config, null, new byte[0],
				inquiry(newer, config, 0, new byte[] { 0x17, 0x18, 0x19, 0x03 }));

		byte[] h = header(HW_ID.SHIMMER_3, 1, 1, 6, BATTERY | ALT_ACCEL | ALT_MAG | BMPX80, new int[] { 48, 4, 2 });
		h[224] = 0x01;
		sdCase("sd_shimmer3_alt_accel_alt_mag", h);
	}

	/** A ShimmerPC, never connected, whose inquiry parser the reference calls. */
	static class Device extends ShimmerPC {
		private static final long serialVersionUID = 1L;

		Device(String[] f) {
			super("COM99");
			mMacIdFromUart = nextMacId();
			setShimmerVersionObjectAndCreateSensorMap(new ShimmerVerObject(Integer.parseInt(f[1]), FW_ID.LOGANDSTREAM,
					Integer.parseInt(f[2]), Integer.parseInt(f[3]), Integer.parseInt(f[4])));
			setExpansionBoardDetailsAndCreateSensorMap(
					new ExpansionBoardDetails(Integer.parseInt(f[5]), Integer.parseInt(f[6]), Integer.parseInt(f[7])));
		}

		/** ShimmerBluetooth.processPressureCalibCoefficientsResponse, after its read. */
		String pressure(byte[] payload) {
			int sensorId = payload[0] & 0xFF;
			byte[] coefficients = Arrays.copyOfRange(payload, 1, payload.length);
			int expected = getPressureCalibCoefficientByteLength(sensorId);
			if (expected < 0 || coefficients.length != expected) {
				return "wrong length";
			}
			SENSORS reported = sensorId == PRESSURE_SENSOR_ID.BMP180 ? SENSORS.BMP180
					: sensorId == PRESSURE_SENSOR_ID.BMP280 ? SENSORS.BMP280
							: sensorId == PRESSURE_SENSOR_ID.BMP390 ? SENSORS.BMP390 : SENSORS.BMP581;
			if (getHardwareVersion() == HW_ID.SHIMMER_3R) {
				if (sensorId != PRESSURE_SENSOR_ID.BMP390 && sensorId != PRESSURE_SENSOR_ID.BMP581) {
					return "not a Shimmer3R's";
				}
				setPressureSensorIdInBand(sensorId);
			} else if (!mSensorBMPX80.mSensorType.equals(reported)) {
				return "not this board's sensor";
			}
			if (coefficients.length > 0) {
				retrievePressureCalibrationParametersFromPacket(coefficients, CALIB_READ_SOURCE.LEGACY_BT_COMMAND);
			}
			return "applied";
		}

		void inquiry(byte[] inquiry) {
			interpretInqResponse(inquiry);
		}
	}

	static void streamedCase(String name, String device, byte[] config, byte[] pressure, byte[] dump, byte[] inquiry) {
		streamedCase(name, devices.get(device), config, pressure, dump, inquiry);
	}

	static void streamedCase(String name, String[] f, byte[] config, byte[] pressure, byte[] dump, byte[] inquiry) {
		Device d = new Device(f);
		d.configBytesParse(config);
		String applied = pressure == null ? "none" : d.pressure(pressure);
		if (dump.length > 0) {
			d.calibByteDumpParse(dump, CALIB_READ_SOURCE.RADIO_DUMP);
		}
		d.inquiry(inquiry);

		out.println("CASE " + name + " streamed");
		out.println("DEVICE " + String.join(" ", Arrays.copyOfRange(f, 1, 8)));
		out.println("CONFIG " + hex(config));
		out.println("PRESSURE " + (pressure == null ? "-" : hex(pressure)) + " " + applied);
		out.println("DUMP " + (dump.length == 0 ? "-" : hex(dump)));
		out.println("INQUIRY " + hex(inquiry));

		int settings = Integer.parseInt(f[1]) == HW_ID.SHIMMER_3R ? 11 : 8;
		byte[] ids = Arrays.copyOfRange(inquiry, settings, inquiry.length);
		List<byte[]> packets = packets(Integer.parseInt(f[1]), ids, 3 + 12);
		decode(d, packets, COMMUNICATION_TYPE.BLUETOOTH);
	}

	// --- SD data files ----------------------------------------------------------------------------

	/**
	 * A model configured from an SD data file's header as ShimmerSDLog.processSDLogHeader configures
	 * one, for a LogAndStream file: as far as decoding depends on it.
	 */
	static class ShimmerSDLog extends ShimmerPC {
		private static final long serialVersionUID = 1L;
		int[] ids = new int[0];

		ShimmerSDLog(byte[] h) {
			super("COM99");
			mMacIdFromUart = nextMacId();
			// parseHwFwVerForMaps
			int hardware = ((h[30] & 0xFF) << 8) + (h[31] & 0xFF);
			setShimmerVersionObject(new ShimmerVerObject(hardware, ((h[34] & 0xFF) << 8) + (h[35] & 0xFF),
					((h[36] & 0xFF) << 8) + (h[37] & 0xFF), h[38] & 0xFF, h[39] & 0xFF));
			setExpansionBoardDetails(new ExpansionBoardDetails(h[214] & 0xFF, h[215] & 0xFF, h[216] & 0xFF));
			setPressureSensorIdFromSdHeader(h[224] & 0xFF);
			sensorAndConfigMapsCreate();

			setShimmerAndSensorsSamplingRate(getSamplingClockFreq() / ((h[0] & 0xFF) + ((h[1] & 0xFF) << 8)));
			// parseEnabledDerivedSensorsForMaps, for LogAndStream
			byte[] e = Arrays.copyOfRange(h, 3, 8);
			e[2] &= ~0x02;
			e[3] = 0;
			e[4] = 0;
			long enabled = 0;
			for (int i = 0; i < 5; i++) {
				enabled += ((long) e[i] & 0xFF) << (8 * i);
			}
			long derived = (h[40] & 0xFF) + ((long) (h[41] & 0xFF) << 8) + ((long) (h[42] & 0xFF) << 16);
			for (int i = 0; i < 5; i++) {
				derived |= ((long) (h[217 + i] & 0xFF)) << (8 * (3 + i));
			}
			mEnabledSensors = enabled & 0xFFFFFF;
			mDerivedSensors = derived;
			setEnabledAndDerivedSensorsAndUpdateMaps(mEnabledSensors, mDerivedSensors);

			if (hardware == HW_ID.SHIMMER_3R) {
				setDigitalAccelRange((h[8] >> 2) & 03);
				setAltMagRange((h[10] >> 5) & 07);
				setLSM6DSVAccelRange((h[11] >> 6) & 03);
				setGyroRange(((h[10]) & 03) + (((h[12] >> 2) & 01) << 2));
				setPressureResolution(((h[11] >> 4) & 03) + (((h[12]) & 01) << 2));
				setGSRRange((h[11] >> 1) & 07);
				ids = new int[h[314]];
				for (int i = 0; i < ids.length; i++) {
					ids[i] = h[315 + i] & 0xFF;
				}
			} else {
				setDigitalAccelRange((h[8] >> 2) & 03);
				setLSM303MagRange((h[10] >> 5) & 07);
				setMPU9150GyroRange((h[10]) & 03);
				setMPU9150AccelRange((h[11] >> 6) & 03);
				setPressureResolution((h[11] >> 4) & 03);
				setGSRRange((h[11] >> 1) & 07);
			}
			setTCXO((h[17] >> 4) & 01);
			setRTCDifferenceInTicks(0);
			exgBytesGetConfigFrom(Arrays.copyOfRange(h, 56, 66), Arrays.copyOfRange(h, 66, 76));

			parseCalibParamFromPacketAccelLsm(Arrays.copyOfRange(h, 76, 97), CALIB_READ_SOURCE.SD_HEADER);
			parseCalibParamFromPacketGyro(Arrays.copyOfRange(h, 97, 118), CALIB_READ_SOURCE.SD_HEADER);
			parseCalibParamFromPacketMag(Arrays.copyOfRange(h, 118, 139), CALIB_READ_SOURCE.SD_HEADER);
			parseCalibParamFromPacketAccelAnalog(Arrays.copyOfRange(h, 139, 160), CALIB_READ_SOURCE.SD_HEADER);
			byte[] pressure = new byte[24];
			System.arraycopy(h, 160, pressure, 0, 22);
			if (isSupportedBmp280()) {
				System.arraycopy(h, 222, pressure, 22, 2);
			}
			retrievePressureCalibrationParametersFromPacket(pressure, CALIB_READ_SOURCE.SD_HEADER);
			setInitialTimeStampTicksSd(0);
			if (hardware == HW_ID.SHIMMER_3R) {
				getCurrentCalibDetailsAccelAlt(Arrays.copyOfRange(h, 256, 277), CALIB_READ_SOURCE.SD_HEADER);
				getCurrentCalibDetailsMagWr(Arrays.copyOfRange(h, 285, 306), CALIB_READ_SOURCE.SD_HEADER);
			}
			initializeAlgorithms();

			if (hardware == HW_ID.SHIMMER_3R) {
				byte[] b = new byte[ids.length];
				for (int i = 0; i < ids.length; i++) {
					b[i] = (byte) ids[i];
				}
				interpretDataPacketFormat(ids.length, b);
			} else {
				shimmer3Layout();
			}
		}

		/**
		 * ShimmerSDLog.interpretdatapacketformat's Shimmer3 layout, for the sensors these files
		 * log: battery, the bridge amplifier, GSR, the MPU9x50's accel and mag, then temperature and
		 * pressure.
		 */
		void shimmer3Layout() {
			String[] names = new String[MAX_NUMBER_OF_SIGNALS];
			String[] types = new String[MAX_NUMBER_OF_SIGNALS];
			names[0] = com.shimmerresearch.driver.Configuration.Shimmer3.ObjectClusterSensorName.TIMESTAMP;
			types[0] = "u24";
			List<String[]> channels = new ArrayList<String[]>();
			List<Integer> idList = new ArrayList<Integer>();
			if ((mEnabledSensors & SDLogHeader.BATTERY) > 0) {
				channels.add(new String[] { com.shimmerresearch.driver.Configuration.Shimmer3.ObjectClusterSensorName.BATTERY, "u12" });
				idList.add(0x03);
			}
			if ((mEnabledSensors & SDLogHeader.BRIDGE_AMP) > 0) {
				channels.add(new String[] { com.shimmerresearch.driver.Configuration.Shimmer3.ObjectClusterSensorName.BRIDGE_AMP_HIGH, "u12" });
				channels.add(new String[] { com.shimmerresearch.driver.Configuration.Shimmer3.ObjectClusterSensorName.BRIDGE_AMP_LOW, "u12" });
				idList.add(0x27);
				idList.add(0x28);
			}
			if ((mEnabledSensors & SDLogHeader.GSR) > 0) {
				channels.add(new String[] { com.shimmerresearch.sensors.SensorGSR.ObjectClusterSensorName.GSR_RESISTANCE, "u16" });
				idList.add(0x1C);
			}
			// The MPU9x50's accel, big-endian, and its mag, little-endian (DEV-1451)
			if ((mEnabledSensors & SDLogHeader.ACCEL_MPU) > 0) {
				channels.add(new String[] { com.shimmerresearch.driver.Configuration.Shimmer3.ObjectClusterSensorName.ACCEL_MPU_X, "i16r" });
				channels.add(new String[] { com.shimmerresearch.driver.Configuration.Shimmer3.ObjectClusterSensorName.ACCEL_MPU_Y, "i16r" });
				channels.add(new String[] { com.shimmerresearch.driver.Configuration.Shimmer3.ObjectClusterSensorName.ACCEL_MPU_Z, "i16r" });
				idList.add(0x14);
				idList.add(0x15);
				idList.add(0x16);
			}
			if ((mEnabledSensors & SDLogHeader.MAG_MPU) > 0) {
				channels.add(new String[] { com.shimmerresearch.driver.Configuration.Shimmer3.ObjectClusterSensorName.MAG_MPU_X, "i16" });
				channels.add(new String[] { com.shimmerresearch.driver.Configuration.Shimmer3.ObjectClusterSensorName.MAG_MPU_Y, "i16" });
				channels.add(new String[] { com.shimmerresearch.driver.Configuration.Shimmer3.ObjectClusterSensorName.MAG_MPU_Z, "i16" });
				idList.add(0x17);
				idList.add(0x18);
				idList.add(0x19);
			}
			if ((mEnabledSensors & SDLogHeader.BMPX80) > 0) {
				boolean bmp280 = isSupportedBmp280();
				channels.add(new String[] { bmp280 ? com.shimmerresearch.sensors.bmpX80.SensorBMP280.ObjectClusterSensorName.TEMPERATURE_BMP280
						: com.shimmerresearch.sensors.bmpX80.SensorBMP180.ObjectClusterSensorName.TEMPERATURE_BMP180, "u16r" });
				channels.add(new String[] { bmp280 ? com.shimmerresearch.sensors.bmpX80.SensorBMP280.ObjectClusterSensorName.PRESSURE_BMP280
						: com.shimmerresearch.sensors.bmpX80.SensorBMP180.ObjectClusterSensorName.PRESSURE_BMP180, "u24r" });
				idList.add(0x1A);
				idList.add(0x1B);
			}
			int size = mTimeStampPacketByteSize;
			for (int i = 0; i < channels.size(); i++) {
				names[i + 1] = channels.get(i)[0];
				types[i + 1] = channels.get(i)[1];
				size += channels.get(i)[1].equals("u24r") ? 3 : 2;
			}
			mNChannels = 1 + channels.size();
			mSignalNameArray = names;
			mSignalDataTypeArray = types;
			mPacketSize = size;
			ids = new int[idList.size()];
			for (int i = 0; i < ids.length; i++) {
				ids[i] = idList.get(i);
			}
		}
	}

	// The header's sensor bits (ShimmerObject.SDLogHeader).
	static final long ACCEL_LN = 1 << 7, GSR = 1 << 2, BRIDGE_AMP = 1 << 15, BATTERY = 1 << 13, ALT_ACCEL = 1 << 22,
			ALT_MAG = 1 << 21, BMPX80 = 1 << 18;

	static void sd() {
		// A Shimmer3R with the high-g accel and second mag (SR48-8-0), its second mag at range 2,
		// both calibrated in the header (256, 285), and its BMP390 named and calibrated (160); then
		// the same header with its other pressure sensor IDs.
		byte[] ids = { 0x00, 0x01, 0x02, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x27, 0x28 };
		long enabled = ACCEL_LN | ALT_ACCEL | ALT_MAG | BMPX80 | BRIDGE_AMP;
		for (int sensor : new int[] { 0x02, 0x03, 0x83, 0x04, 0xFE, 0xFF }) {
			byte[] h = header(HW_ID.SHIMMER_3R, 1, 1, 18, enabled, new int[] { 48, 8, 0 });
			setBits(h, 10, 5, 0x07, 2);
			list(h, ids);
			put(h, 256, block(new int[] { -5, 7, 12 }, new int[] { 9, 11, 10 }, new int[] { 1, 100, 0, 99, 2, -1, 0, 0, -100 }));
			put(h, 285, block(new int[] { 210, -95, 33 }, new int[] { 2300, 2250, 2290 }, new int[] { 100, 0, 0, 0, -100, 1, 0, 0, -99 }));
			put(h, 160, BMP390_COEFFICIENTS);
			h[224] = (byte) sensor;
			sdCase(String.format("sd_shimmer3r_pressure_sensor_%02x", sensor), h);
		}
		// The same with nothing calibrated in the header, the second mag at range 3.
		byte[] h = header(HW_ID.SHIMMER_3R, 1, 1, 18, enabled, new int[] { 48, 8, 0 });
		setBits(h, 10, 5, 0x07, 3);
		list(h, ids);
		h[224] = 0x02;
		sdCase("sd_shimmer3r_defaults", h);

		// A Shimmer3 with the older sensors (SR31-4-0): its BMP180 with the datasheet's coefficients
		// at each oversampling setting, the bridge amplifier and GSR; the coefficients block blank;
		// and the other pressure sensor IDs. A newer board (SR31-6-0) whose header names a BMP180.
		enabled = BATTERY | BRIDGE_AMP | GSR | BMPX80;
		for (int oss = 0; oss < 4; oss++) {
			h = header(HW_ID.SHIMMER_3, 1, 1, 6, enabled, new int[] { 31, 4, 0 });
			setBits(h, 11, 4, 0x03, oss);
			put(h, 160, bmp180Coefficients(BMP180_DATASHEET));
			h[224] = 0x00;
			sdCase("sd_shimmer3_bmp180_oversampling_" + oss, h);
		}
		for (int sensor : new int[] { 0x01, 0x03, 0x04, 0xFE, 0xFF }) {
			h = header(HW_ID.SHIMMER_3, 1, 1, 6, enabled, new int[] { 31, 4, 0 });
			put(h, 160, bmp180Coefficients(BMP180_DATASHEET));
			h[224] = (byte) sensor;
			sdCase(String.format("sd_shimmer3_pressure_sensor_%02x", sensor), h);
		}
		h = header(HW_ID.SHIMMER_3, 1, 1, 6, enabled, new int[] { 31, 4, 0 });
		h[224] = 0x00;
		sdCase("sd_shimmer3_bmp180_coefficients_blank", h);
		h = header(HW_ID.SHIMMER_3, 1, 1, 6, enabled, new int[] { 31, 6, 0 });
		put(h, 160, bmp180Coefficients(BMP180_DATASHEET));
		h[224] = 0x00;
		sdCase("sd_shimmer3_bmp180_on_a_newer_board", h);
	}

	/**
	 * A header as LogAndStream writes one: 51.2 Hz, the hardware and firmware, the enabled sensors,
	 * the expansion board; the calibration blocks, the BMP280's last coefficient bytes and the
	 * pressure sensor ID never written (0xFF); everything else 0.
	 */
	static byte[] header(int hardware, int major, int minor, int internal, long sensors, int[] board) {
		byte[] h = new byte[hardware == HW_ID.SHIMMER_3R ? 384 : 256];
		h[0] = (byte) 0x80;
		h[1] = 0x02;
		for (int i = 0; i < 5; i++) {
			h[3 + i] = (byte) (sensors >> (8 * i));
		}
		h[31] = (byte) hardware;
		h[35] = FW_ID.LOGANDSTREAM;
		h[36] = (byte) (major >> 8);
		h[37] = (byte) major;
		h[38] = (byte) minor;
		h[39] = (byte) internal;
		Arrays.fill(h, 76, 182, (byte) 0xFF);
		for (int i = 0; i < 3; i++) {
			h[214 + i] = (byte) board[i];
		}
		Arrays.fill(h, 222, 225, (byte) 0xFF);
		if (hardware == HW_ID.SHIMMER_3R) {
			Arrays.fill(h, 256, 306, (byte) 0xFF);
		}
		return h;
	}

	static void list(byte[] h, byte[] ids) {
		h[314] = (byte) ids.length;
		System.arraycopy(ids, 0, h, 315, ids.length);
	}

	static void sdCase(String name, byte[] h) {
		ShimmerSDLog d = new ShimmerSDLog(h);
		out.println("CASE " + name + " sd");
		out.println("HEADER " + hex(h));
		byte[] ids = new byte[d.ids.length];
		for (int i = 0; i < ids.length; i++) {
			ids[i] = (byte) d.ids[i];
		}
		int hardware = ((h[30] & 0xFF) << 8) + (h[31] & 0xFF);
		List<byte[]> packets = packets(hardware, ids, 3 + 12);
		if (3 + size(hardware, ids) != d.getPacketSize()) {
			throw new IllegalStateException(name + ": record size " + d.getPacketSize());
		}
		decode(d, packets, COMMUNICATION_TYPE.SD);
	}

	// --- Packets and decoding -------------------------------------------------------------------

	/** Each channel's size, as the driver's types have it. */
	static int size(int hardware, int id) {
		boolean r = hardware == HW_ID.SHIMMER_3R;
		if (id == 0x1A) {
			return r ? 3 : 2;
		}
		if (id == 0x1B) {
			return 3;
		}
		return 2;
	}

	static int size(int hardware, byte[] ids) {
		int n = 0;
		for (byte id : ids) {
			n += size(hardware, id & 0xFF);
		}
		return n;
	}

	/** Two-byte fields: full scale either way and either byte order, zero, and the 12-bit extremes. */
	static final String[] EDGES_2 = { "0000", "ffff", "7fff", "8000", "ff7f", "0080", "7ff0", "800f", "fff0", "0010", "1230",
			"ff0f", "0100" };
	static final String[] EDGES_3 = { "000000", "ffffff", "7fffff", "800000", "0000ff", "ff0000", "000080", "ffff7f",
			"010000", "000001" };

	/**
	 * Real-looking readings first (per channel ID), then the edges, then pseudo-random bytes. The
	 * temperature and pressure words are a BMP581's 23.5 and -10.25 deg C and 101325 Pa, a BMP180's
	 * datasheet example (UT 27898, UP 23843 at oversampling 0), and a BMP390's.
	 */
	static List<byte[]> packets(int hardware, byte[] ids, int count) {
		boolean r = hardware == HW_ID.SHIMMER_3R;
		Map<Integer, String[]> real = new HashMap<Integer, String[]>();
		if (r) {
			real.put(0x1A, new String[] { le24(23 * 65536 + 32768), le24((-10 * 65536 - 16384) & 0xFFFFFF), le24(0x7FBA00) });
			real.put(0x1B, new String[] { le24(101325 * 64), le24(90000 * 64), le24(0x640D00) });
		} else {
			real.put(0x1A, new String[] { "6cfa", "7000", "5d00" });
			real.put(0x1B, new String[] { be24(23843 << 8), be24(25000 << 8), be24(40000 << 8) });
		}
		if (r) {
			real.put(0x14, new String[] { i12(1), i12(-5), i12(-10) });
			real.put(0x15, new String[] { i12(-5), i12(100), i12(2047) });
			real.put(0x16, new String[] { i12(-10), i12(-2048), i12(0) });
		} else {
			// A Shimmer3's MPU9x50/ICM-20948 accel, big-endian: about 1 g on Z at +/-2 g
			real.put(0x14, new String[] { be16(1234), be16(-310), be16(-16) });
			real.put(0x15, new String[] { be16(-1234), be16(402), be16(32767) });
			real.put(0x16, new String[] { be16(16384), be16(16250), be16(-32768) });
		}
		List<byte[]> packets = new ArrayList<byte[]>();
		for (int k = 0; k < count; k++) {
			StringBuilder sb = new StringBuilder();
			int ticks = 1000 + 640 * k;
			sb.append(le24(ticks));
			for (int c = 0; c < ids.length; c++) {
				int id = ids[c] & 0xFF;
				int n = size(hardware, id);
				String[] reals = real.get(id);
				if (k < 3) {
					if (reals != null) {
						sb.append(reals[k]);
					} else {
						sb.append(random(n));
					}
				} else if (k < 3 + 10) {
					String[] edges = n == 2 ? EDGES_2 : EDGES_3;
					sb.append(edges[(k - 3 + c) % edges.length]);
				} else {
					sb.append(random(n));
				}
			}
			packets.add(unhex(sb.toString()));
		}
		return packets;
	}

	static String random(int n) {
		StringBuilder sb = new StringBuilder();
		for (int i = 0; i < n; i++) {
			seed = seed * 6364136223846793005L + 1442695040888963407L;
			sb.append(String.format("%02x", (seed >>> 40) & 0xFF));
		}
		return sb.toString();
	}

	static void decode(ShimmerPC d, List<byte[]> packets, COMMUNICATION_TYPE type) {
		List<ObjectCluster> samples = new ArrayList<ObjectCluster>();
		for (int i = 0; i < packets.size(); i++) {
			samples.add(d.buildMsg(packets.get(i), type, false, 1790960000000L + 20 * i));
		}
		List<String[]> columns = new ArrayList<String[]>();
		for (String channel : samples.get(0).getChannelNamesByInsertionOrder()) {
			List<FormatCluster> formats = new ArrayList<FormatCluster>(samples.get(0).getCollectionOfFormatClusters(channel));
			Collections.sort(formats, Comparator.comparing((FormatCluster f) -> f.mFormat));
			if (formats.size() == 1 && formats.get(0).mFormat.equals("UNCAL")) {
				columns.add(new String[] { channel, "CAL", "-" });
			}
			for (FormatCluster f : formats) {
				columns.add(new String[] { channel, f.mFormat, f.mUnits });
			}
		}
		StringBuilder sb = new StringBuilder("COLUMNS");
		for (String[] c : columns) {
			sb.append('\t').append(c[0]).append('|').append(c[1]).append('|').append(c[2]);
		}
		out.println(sb);
		for (int i = 0; i < samples.size(); i++) {
			sb = new StringBuilder("PACKET ").append(hex(packets.get(i)));
			for (String[] c : columns) {
				FormatCluster fc = samples.get(i).getFormatCluster(c[0], c[1]);
				sb.append('\t').append(fc == null ? "-" : Double.toString(fc.mData));
			}
			out.println(sb);
		}
		out.println("END");
	}

	// --- Inputs -----------------------------------------------------------------------------------

	static byte[] config(String device) {
		return unhex(devices.get(device)[8]);
	}

	static String[] with(String device, int id, int rev, int special) {
		String[] f = devices.get(device).clone();
		f[5] = Integer.toString(id);
		f[6] = Integer.toString(rev);
		f[7] = Integer.toString(special);
		return f;
	}

	static String[] withFirmware(String[] device, int major, int minor, int internal) {
		String[] f = device.clone();
		f[2] = Integer.toString(major);
		f[3] = Integer.toString(minor);
		f[4] = Integer.toString(internal);
		return f;
	}

	static byte[] inquiry(String device, byte[] config, int altMagRange, byte[] ids) {
		return inquiry(devices.get(device), config, altMagRange, ids);
	}

	/**
	 * An inquiry reply as the firmware builds it from a configuration: the sampling rate, config
	 * setup bytes 0-3 (6-9; and on a Shimmer3R 4-6, 130-132), the channel count, the buffer size, the channels.
	 * Bits 21-23 hold the mag range: on a Shimmer3R the second mag's.
	 */
	static byte[] inquiry(String[] f, byte[] config, int altMagRange, byte[] ids) {
		boolean r = Integer.parseInt(f[1]) == HW_ID.SHIMMER_3R;
		int settings = r ? 11 : 8;
		byte[] q = new byte[settings + ids.length];
		q[0] = config[0];
		q[1] = config[1];
		System.arraycopy(config, 6, q, 2, 4);
		if (r) {
			System.arraycopy(config, 130, q, 6, 3);
			setBits(q, 4, 5, 0x07, altMagRange);
		}
		q[settings - 2] = (byte) ids.length;
		q[settings - 1] = 1;
		System.arraycopy(ids, 0, q, settings, ids.length);
		return q;
	}

	/** A calibration dump with a record for the high-g accel and for each of the second mag's ranges. */
	static byte[] dump(String device, int salt) {
		List<Byte> d = new ArrayList<Byte>();
		String[] f = devices.get(device);
		int[] version = { Integer.parseInt(f[1]), 0, FW_ID.LOGANDSTREAM, 0, Integer.parseInt(f[2]), 0, Integer.parseInt(f[3]),
				Integer.parseInt(f[4]) };
		for (int v : version) {
			d.add((byte) v);
		}
		long t0 = 1790960000000L * 32768 / 1000;
		record(d, 40, 0, t0, block(new int[] { 40 - salt, -12, 7 * salt }, new int[] { 10 + salt, 10, 9 },
				new int[] { 1, 99, 0, 100, -1, 2, 0, 0, -99 }));
		int[] sensitivity = { 6842, 3421, 2281, 1711 };
		for (int range = 0; range < 4; range++) {
			int s = sensitivity[range] + 37 * range - 50 + salt;
			record(d, 41, range, t0 + range, block(new int[] { -120 + 13 * range, 300 - salt, 5 + range },
					new int[] { s, s + 21, s - 17 }, new int[] { 99, 2, 0, -1, -100, 0, 0, 3, -100 }));
		}
		byte[] out = new byte[d.size() + 2];
		out[0] = (byte) d.size();
		out[1] = (byte) (d.size() >> 8);
		for (int i = 0; i < d.size(); i++) {
			out[i + 2] = d.get(i);
		}
		return out;
	}

	static void record(List<Byte> d, int sensor, int range, long ticks, byte[] record) {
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

	/** A 21-byte kinematic calibration: offsets and sensitivities as big-endian i16, nine i8 alignment. */
	static byte[] block(int[] offset, int[] sensitivity, int[] alignment) {
		byte[] r = new byte[21];
		for (int i = 0; i < 3; i++) {
			r[2 * i] = (byte) (offset[i] >> 8);
			r[2 * i + 1] = (byte) offset[i];
			r[6 + 2 * i] = (byte) (sensitivity[i] >> 8);
			r[7 + 2 * i] = (byte) sensitivity[i];
		}
		for (int i = 0; i < 9; i++) {
			r[12 + i] = (byte) alignment[i];
		}
		return r;
	}

	/** The BMP180's 11 coefficients, AC1 to MD, each big-endian. */
	static byte[] bmp180Coefficients(int[] c) {
		byte[] b = new byte[22];
		for (int i = 0; i < 11; i++) {
			b[2 * i] = (byte) (c[i] >> 8);
			b[2 * i + 1] = (byte) c[i];
		}
		return b;
	}

	static void config(byte[] config, int at, byte[] block) {
		put(config, at, block);
	}

	static void put(byte[] b, int at, byte[] what) {
		System.arraycopy(what, 0, b, at, what.length);
	}

	static void setBits(byte[] b, int at, int shift, int mask, int value) {
		b[at] = (byte) ((b[at] & ~(mask << shift)) | ((value & mask) << shift));
	}

	static String i12(int v) {
		return String.format("%02x%02x", (v >> 4) & 0xFF, (v & 0x0F) << 4);
	}

	static String be16(int v) {
		return String.format("%02x%02x", (v >> 8) & 0xFF, v & 0xFF);
	}

	static String le24(int v) {
		return String.format("%02x%02x%02x", v & 0xFF, (v >> 8) & 0xFF, (v >> 16) & 0xFF);
	}

	static String be24(int v) {
		return String.format("%02x%02x%02x", (v >> 16) & 0xFF, (v >> 8) & 0xFF, v & 0xFF);
	}

	static byte[] concat(byte[] a, byte[] b) {
		byte[] c = Arrays.copyOf(a, a.length + b.length);
		System.arraycopy(b, 0, c, a.length, b.length);
		return c;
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
