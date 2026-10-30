import java.io.FileDescriptor;
import java.io.FileOutputStream;
import java.io.OutputStream;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

import com.shimmerresearch.driver.Configuration.COMMUNICATION_TYPE;
import com.shimmerresearch.driverUtilities.ExpansionBoardDetails;
import com.shimmerresearch.driverUtilities.SensorDetails;
import com.shimmerresearch.driverUtilities.ShimmerVerDetails.FW_ID;
import com.shimmerresearch.driverUtilities.ShimmerVerObject;
import com.shimmerresearch.verisense.PendingEventSchedule;
import com.shimmerresearch.verisense.VerisenseDevice;
import com.shimmerresearch.verisense.VerisenseDevice.BATTERY_TYPE;
import com.shimmerresearch.verisense.VerisenseDevice.BLE_TX_POWER;
import com.shimmerresearch.verisense.VerisenseDevice.PASSKEY_MODE;
import com.shimmerresearch.verisense.communication.payloads.OperationalConfigPayload;
import com.shimmerresearch.verisense.payloaddesign.AsmBinaryFileConstants.DATA_COMPRESSION_MODE;
import com.shimmerresearch.verisense.sensors.SensorBattVoltageVerisense.ADC_SAMPLING_RATES;
import com.shimmerresearch.verisense.sensors.SensorGSRVerisense;
import com.shimmerresearch.verisense.sensors.SensorGSRVerisense.GSR_RANGE;
import com.shimmerresearch.verisense.sensors.SensorLIS2DW12;
import com.shimmerresearch.verisense.sensors.SensorLIS2DW12.LIS2DW12_ACCEL_RANGE;
import com.shimmerresearch.verisense.sensors.SensorLIS2DW12.LIS2DW12_ACCEL_RATE;
import com.shimmerresearch.verisense.sensors.SensorLIS2DW12.LIS2DW12_BW_FILT;
import com.shimmerresearch.verisense.sensors.SensorLIS2DW12.LIS2DW12_FIFO_MODE;
import com.shimmerresearch.verisense.sensors.SensorLIS2DW12.LIS2DW12_FIFO_THRESHOLD;
import com.shimmerresearch.verisense.sensors.SensorLIS2DW12.LIS2DW12_FILTERED_DATA_TYPE_SELECTION;
import com.shimmerresearch.verisense.sensors.SensorLIS2DW12.LIS2DW12_HP_REF_MODE;
import com.shimmerresearch.verisense.sensors.SensorLIS2DW12.LIS2DW12_LOW_NOISE;
import com.shimmerresearch.verisense.sensors.SensorLIS2DW12.LIS2DW12_LP_MODE;
import com.shimmerresearch.verisense.sensors.SensorLIS2DW12.LIS2DW12_MODE;
import com.shimmerresearch.verisense.sensors.SensorLSM6DS3;
import com.shimmerresearch.verisense.sensors.SensorLSM6DS3.ACCEL_ANTI_ALIASING_BANDWIDTH_FILTER;
import com.shimmerresearch.verisense.sensors.SensorLSM6DS3.FIFO_DECIMATION_ACCEL;
import com.shimmerresearch.verisense.sensors.SensorLSM6DS3.FIFO_DECIMATION_GYRO;
import com.shimmerresearch.verisense.sensors.SensorLSM6DS3.FIFO_MODE;
import com.shimmerresearch.verisense.sensors.SensorLSM6DS3.HIGH_PASS_FILTER_CUT_OFF_FREQ_ACCEL;
import com.shimmerresearch.verisense.sensors.SensorLSM6DS3.HIGH_PASS_FILTER_CUT_OFF_FREQ_GYRO;
import com.shimmerresearch.verisense.sensors.SensorLSM6DS3.LSM6DS3_ACCEL_RANGE;
import com.shimmerresearch.verisense.sensors.SensorLSM6DS3.LSM6DS3_GYRO_RANGE;
import com.shimmerresearch.verisense.sensors.SensorLSM6DS3.LSM6DS3_RATE;
import com.shimmerresearch.verisense.sensors.SensorMAX86916;
import com.shimmerresearch.verisense.sensors.SensorMAX86916.MAX86916_SAMPLE_RATE;
import com.shimmerresearch.verisense.sensors.SensorMAX86916.PROX_DETECTION_MODE;
import com.shimmerresearch.verisense.sensors.SensorMAX86XXX.MAX86XXX_ADC_RESOLUTION;
import com.shimmerresearch.verisense.sensors.SensorMAX86XXX.MAX86XXX_PULSE_WIDTH;
import com.shimmerresearch.verisense.sensors.SensorMAX86XXX.MAX86XXX_SAMPLE_AVG;

/**
 * What the Java driver reads from a Verisense's operational configuration, and what it writes when
 * a setting is changed or a sensor turned on or off, as the reference for shimmer-logandstream's
 * Verisense settings (DEV-1381).
 *
 * <pre>
 * java -cp &lt;the driver's classpath&gt;;. VerisenseSettingsReference \
 *     tests/data/verisense_operational_config_devices.txt
 * </pre>
 *
 * The devices file holds configurations (CONFIG name hex) and the devices built from them (DEVICE
 * name hardware revision major minor internal config sensors general): a VerisenseDevice set up as
 * the production configuration sets it up (the firmware version, the hardware version and revision
 * as the expansion board, sensorAndConfigMapsCreate), the configuration parsed (configBytesParse,
 * BLUETOOTH), the listed sensors turned on (setSensorEnabledState, in order), and
 * configBytesGenerate(true, BLUETOOTH) taken: the normalised configuration, which the driver
 * regenerates unchanged (checked). Every change starts from it, in a device that has parsed it.
 *
 * Output, tab-separated, one line per item; byte lists are "index=hex" pairs where the driver's
 * output differs from the normalised configuration, "-" if nowhere:
 * <ul>
 * <li>SIZE major minor internal size (getPayloadConfigSizeForFwVersion: 0 where the firmware has no
 * operational configuration)</li>
 * <li>OPTION type code=label|... (each enum the settings take, its codes and labels)</li>
 * <li>DEVICE name hardware revision major minor internal general normalised_hex</li>
 * <li>MAP name key=compatible|... (the sensors in the driver's sensor map that have an enable bit in
 * the operational configuration, in map order, and isVerCompatibleWithAnyOf)</li>
 * <li>READ name raw|normalised key value (the driver's view after configBytesParse: each setting's
 * getter, each sensor's isSensorEnabled; "error" where the parse throws)</li>
 * <li>SET name key value changed_bytes readback (the change through the driver's own API; readback is
 * the setting's getter after parsing the bytes the driver wrote)</li>
 * <li>SENSOR name key on|off changed_bytes</li>
 * </ul>
 */
public class VerisenseSettingsReference {

	static final COMMUNICATION_TYPE BT = COMMUNICATION_TYPE.BLUETOOTH;

	/** The library's sensor keys and the Java sensor IDs. */
	static final Object[][] SENSORS = { { "accel1", 2005 }, { "accel2", 2007 }, { "gyro", 2006 },
			{ "gsr", 2014 }, { "ppg_green", 2011 }, { "ppg_red", 2008 }, { "ppg_ir", 2009 }, { "ecg", 2010 },
			{ "ppg_blue", 2012 }, { "vbatt", 2013 } };

	/** The settings of the configuration itself, on every device. */
	static final String[] GENERAL = { "bluetooth_enabled", "usb_enabled", "prioritise_long_term_flash",
			"device_enabled", "recording_enabled", "data_compression_mode", "passkey_mode", "battery_type",
			"recording_start_time", "recording_end_time", "ble_connection_retries_per_day", "ble_tx_power",
			"data_transfer_interval_hours", "data_transfer_wakeup_time_minutes",
			"data_transfer_wakeup_duration_minutes", "data_transfer_retry_interval_minutes",
			"status_sync_interval_hours", "status_sync_wakeup_time_minutes", "status_sync_wakeup_duration_minutes",
			"status_sync_retry_interval_minutes", "rwc_sync_interval_hours", "rwc_sync_wakeup_time_minutes",
			"rwc_sync_wakeup_duration_minutes", "rwc_sync_retry_interval_minutes", "adaptive_scheduler_interval",
			"adaptive_scheduler_fail_count", "ppg_recording_duration_seconds", "ppg_recording_interval_minutes" };

	static final String[] ADC = { "adc_sampling_rate" };
	static final String[] GSR = { "gsr_range" };
	static final String[] ACCEL1 = { "accel1_range", "accel1_rate", "accel1_mode", "accel1_lp_mode",
			"accel1_bandwidth", "accel1_filtered_data_type", "accel1_low_noise", "accel1_hp_reference_mode",
			"accel1_fifo_mode", "accel1_fifo_threshold" };
	static final String[] ACCEL2_GYRO = { "accel2_gyro_rate", "accel2_range", "gyro_range",
			"accel2_fifo_decimation", "gyro_fifo_decimation", "accel2_gyro_fifo_mode", "accel2_bandwidth",
			"gyro_full_scale_125dps", "gyro_high_performance_disabled", "gyro_high_pass_filter",
			"gyro_high_pass_cut_off", "gyro_high_pass_reset", "rounding_status", "timer_pedo_fifo_enable",
			"timer_pedo_fifo_drdy", "accel2_lpf2_selection", "accel2_filter_cut_off",
			"accel2_high_pass_slope_filter", "accel2_low_pass_on_6d" };
	static final String[] PPG = { "ppg_sample_rate", "ppg_pulse_width", "ppg_adc_resolution",
			"ppg_sample_average", "ppg_proximity_detection_mode" };

	static PrintStream out;

	public static void main(String[] args) throws Exception {
		out = new PrintStream(new FileOutputStream(FileDescriptor.out), true, "UTF-8");
		// The driver prints its own messages; keep them out of the reference.
		System.setOut(new PrintStream(new OutputStream() {
			@Override
			public void write(int b) {
			}
		}));
		System.setErr(System.out);

		sizes();
		options();

		Map<String, byte[]> configs = new LinkedHashMap<String, byte[]>();
		List<String[]> devices = new ArrayList<String[]>();
		for (String line : Files.readAllLines(Paths.get(args[0]), StandardCharsets.UTF_8)) {
			if (line.startsWith("#") || line.trim().isEmpty()) {
				continue;
			}
			String[] f = line.split("\t");
			if (f[0].equals("CONFIG")) {
				configs.put(f[1], unhex(f[2]));
			} else if (f[0].equals("DEVICE")) {
				devices.add(f);
			}
		}
		for (String[] f : devices) {
			device(f, configs.get(f[7]));
		}
	}

	// --- The firmware's operational configuration ------------------------------------------------

	static void sizes() {
		int[][] versions = { { 0, 34, 1 }, { 1, 2, 2 }, { 1, 2, 69 }, { 1, 2, 70 }, { 1, 2, 71 }, { 1, 2, 72 },
				{ 1, 2, 87 }, { 1, 2, 88 }, { 1, 3, 0 }, { 2, 0, 4 }, { 2, 2, 0 } };
		for (int[] v : versions) {
			ShimmerVerObject svo = new ShimmerVerObject(FW_ID.VERISENSE, v[0], v[1], v[2]);
			out.println(String.join("\t", "SIZE", "" + v[0], "" + v[1], "" + v[2],
					"" + OperationalConfigPayload.getPayloadConfigSizeForFwVersion(svo)));
		}
	}

	static void options() throws Exception {
		Object[][] enums = { { "LIS2DW12_ACCEL_RANGE", LIS2DW12_ACCEL_RANGE.values() },
				{ "LIS2DW12_ACCEL_RATE", LIS2DW12_ACCEL_RATE.values() }, { "LIS2DW12_MODE", LIS2DW12_MODE.values() },
				{ "LIS2DW12_LP_MODE", LIS2DW12_LP_MODE.values() }, { "LIS2DW12_BW_FILT", LIS2DW12_BW_FILT.values() },
				{ "LIS2DW12_FILTERED_DATA_TYPE_SELECTION", LIS2DW12_FILTERED_DATA_TYPE_SELECTION.values() },
				{ "LIS2DW12_LOW_NOISE", LIS2DW12_LOW_NOISE.values() },
				{ "LIS2DW12_HP_REF_MODE", LIS2DW12_HP_REF_MODE.values() },
				{ "LIS2DW12_FIFO_MODE", LIS2DW12_FIFO_MODE.values() },
				{ "LIS2DW12_FIFO_THRESHOLD", LIS2DW12_FIFO_THRESHOLD.values() },
				{ "LSM6DS3_RATE", LSM6DS3_RATE.values() }, { "LSM6DS3_ACCEL_RANGE", LSM6DS3_ACCEL_RANGE.values() },
				{ "LSM6DS3_GYRO_RANGE", LSM6DS3_GYRO_RANGE.values() },
				{ "FIFO_DECIMATION_ACCEL", FIFO_DECIMATION_ACCEL.values() },
				{ "FIFO_DECIMATION_GYRO", FIFO_DECIMATION_GYRO.values() }, { "FIFO_MODE", FIFO_MODE.values() },
				{ "ACCEL_ANTI_ALIASING_BANDWIDTH_FILTER", ACCEL_ANTI_ALIASING_BANDWIDTH_FILTER.values() },
				{ "HIGH_PASS_FILTER_CUT_OFF_FREQ_GYRO", HIGH_PASS_FILTER_CUT_OFF_FREQ_GYRO.values() },
				{ "HIGH_PASS_FILTER_CUT_OFF_FREQ_ACCEL", HIGH_PASS_FILTER_CUT_OFF_FREQ_ACCEL.values() },
				{ "MAX86916_SAMPLE_RATE", MAX86916_SAMPLE_RATE.values() },
				{ "MAX86XXX_PULSE_WIDTH", MAX86XXX_PULSE_WIDTH.values() },
				{ "MAX86XXX_ADC_RESOLUTION", MAX86XXX_ADC_RESOLUTION.values() },
				{ "MAX86XXX_SAMPLE_AVG", MAX86XXX_SAMPLE_AVG.values() },
				{ "PROX_DETECTION_MODE", PROX_DETECTION_MODE.values() },
				{ "ADC_SAMPLING_RATES", ADC_SAMPLING_RATES.values() }, { "GSR_RANGE", GSR_RANGE.values() } };
		for (Object[] e : enums) {
			List<String> pairs = new ArrayList<String>();
			for (Object v : (Object[]) e[1]) {
				pairs.add(code(v) + "=" + field(v, "label"));
			}
			out.println(String.join("\t", "OPTION", (String) e[0], String.join("|", pairs)));
		}
		List<String> pairs = new ArrayList<String>();
		for (BLE_TX_POWER p : BLE_TX_POWER.values()) {
			pairs.add((p.getByteMask() & 0xFF) + "=" + p.getLabel());
		}
		out.println(String.join("\t", "OPTION", "BLE_TX_POWER", String.join("|", pairs)));
		for (Object[] e : new Object[][] { { "DATA_COMPRESSION_MODE", DATA_COMPRESSION_MODE.values() },
				{ "PASSKEY_MODE", PASSKEY_MODE.values() }, { "BATTERY_TYPE", BATTERY_TYPE.values() } }) {
			pairs = new ArrayList<String>();
			for (Object v : (Object[]) e[1]) {
				pairs.add(((Enum<?>) v).ordinal() + "=" + ((Enum<?>) v).name());
			}
			out.println(String.join("\t", "OPTION", (String) e[0], String.join("|", pairs)));
		}
	}

	// --- Devices ----------------------------------------------------------------------------------

	static void device(String[] f, byte[] config) throws Exception {
		String name = f[1];
		boolean general = f[9].equals("1");
		if (f[9].equals("read")) {
			out.println(String.join("\t", "DEVICE", name, f[2], f[3], f[4], f[5], f[6], f[9], "-"));
			read(name, "raw", f, config);
			return;
		}
		VerisenseDevice raw = parsed(f, config);
		if (!f[8].equals("-")) {
			for (String key : f[8].split(",")) {
				raw.setSensorEnabledState(sensorId(key), true);
			}
		}
		byte[] base = raw.configBytesGenerate(true, BT);
		byte[] again = parsed(f, base).configBytesGenerate(true, BT);
		if (!Arrays.equals(base, again)) {
			throw new IllegalStateException(name + ": the driver does not regenerate its own configuration");
		}
		out.println(String.join("\t", "DEVICE", name, f[2], f[3], f[4], f[5], f[6], f[9], hex(base)));

		VerisenseDevice probe = parsed(f, base);
		List<String> map = new ArrayList<String>();
		for (Integer id : probe.getSensorMap().keySet()) {
			String key = sensorKey(id);
			if (key != null) {
				SensorDetails sd = probe.getSensorMap().get(id);
				map.add(key + "=" + (probe.isVerCompatibleWithAnyOf(sd.mSensorDetailsRef.mListOfCompatibleVersionInfo) ? 1 : 0));
			}
		}
		out.println(String.join("\t", "MAP", name, String.join("|", map)));

		if (f[8].equals("-")) {
			read(name, "raw", f, config);
		}
		read(name, "normalised", f, base);

		List<String> keys = new ArrayList<String>();
		if (general) {
			keys.addAll(Arrays.asList(GENERAL));
		}
		if (probe.getSensorBatteryVoltage() != null || (probe.getSensorGsr() != null && probe.isPayloadDesignV12orAbove())) {
			keys.addAll(Arrays.asList(ADC));
		}
		if (probe.getSensorGsr() != null && probe.isPayloadDesignV12orAbove()) {
			keys.addAll(Arrays.asList(GSR));
		}
		if (probe.isSensorEnabled(2005)) {
			keys.addAll(Arrays.asList(ACCEL1));
		}
		if (probe.getSensorLSM6DS3() != null && (probe.isSensorEnabled(2006) || probe.isSensorEnabled(2007))) {
			keys.addAll(Arrays.asList(ACCEL2_GYRO));
		}
		if (probe.getSensorMax86916() != null && (probe.isSensorEnabled(2008) || probe.isSensorEnabled(2009)
				|| probe.isSensorEnabled(2011) || probe.isSensorEnabled(2012))) {
			keys.addAll(Arrays.asList(PPG));
		}
		for (String key : keys) {
			for (long value : values(key)) {
				VerisenseDevice d = parsed(f, base);
				set(d, key, value);
				byte[] bytes = d.configBytesGenerate(true, BT);
				out.println(String.join("\t", "SET", name, key, "" + value, diff(base, bytes),
						get(parsed(f, bytes), key)));
			}
		}
		for (Object[] s : SENSORS) {
			if (!probe.getSensorMap().containsKey(s[1])) {
				continue;
			}
			for (boolean on : new boolean[] { true, false }) {
				VerisenseDevice d = parsed(f, base);
				d.setSensorEnabledState((Integer) s[1], on);
				out.println(String.join("\t", "SENSOR", name, (String) s[0], on ? "on" : "off",
						diff(base, d.configBytesGenerate(true, BT))));
			}
		}
	}

	/** A device as the production configuration sets it up, with the configuration parsed; null if
	 * the parse throws. */
	static VerisenseDevice parsed(String[] f, byte[] config) {
		int hardware = Integer.parseInt(f[2]);
		VerisenseDevice d = new VerisenseDevice(BT);
		d.setShimmerVersionObject(new ShimmerVerObject(FW_ID.VERISENSE, Integer.parseInt(f[4]),
				Integer.parseInt(f[5]), Integer.parseInt(f[6])));
		d.setHardwareVersion(hardware);
		d.setExpansionBoardDetails(new ExpansionBoardDetails(hardware, Integer.parseInt(f[3]), 0));
		d.sensorAndConfigMapsCreate();
		try {
			d.configBytesParse(config.clone(), BT);
		} catch (RuntimeException e) {
			return null;
		}
		return d;
	}

	static void read(String name, String which, String[] f, byte[] config) throws Exception {
		VerisenseDevice d = parsed(f, config);
		if (d == null) {
			out.println(String.join("\t", "READ", name, which, "*", "error"));
			return;
		}
		List<String> keys = new ArrayList<String>(Arrays.asList(GENERAL));
		keys.addAll(Arrays.asList(ADC));
		keys.addAll(Arrays.asList(GSR));
		keys.addAll(Arrays.asList(ACCEL1));
		keys.addAll(Arrays.asList(ACCEL2_GYRO));
		keys.addAll(Arrays.asList(PPG));
		for (String key : keys) {
			String value = get(d, key);
			if (value != null) {
				out.println(String.join("\t", "READ", name, which, key, value));
			}
		}
		for (Object[] s : SENSORS) {
			out.println(String.join("\t", "READ", name, which, (String) s[0],
					d.isSensorEnabled((Integer) s[1]) ? "1" : "0"));
		}
	}

	// --- The settings through the driver's API ----------------------------------------------------

	static long[] values(String key) {
		switch (key) {
		case "data_compression_mode":
		case "passkey_mode":
		case "ppg_proximity_detection_mode":
			return range(0, 2);
		case "battery_type":
		case "accel1_mode":
		case "accel1_filtered_data_type":
		case "accel1_low_noise":
		case "accel1_hp_reference_mode":
			return range(0, 1);
		case "recording_start_time":
		case "recording_end_time":
			return new long[] { -1, 0, 1, 16777215, 16777216, 29458080, 4294967295L, 4294967296L };
		case "ble_connection_retries_per_day":
			return new long[] { -1, 0, 3, 127, 128, 200, 255, 256 };
		case "ble_tx_power": {
			long[] v = new long[BLE_TX_POWER.values().length];
			for (int i = 0; i < v.length; i++) {
				v[i] = BLE_TX_POWER.values()[i].getByteMask() & 0xFF;
			}
			return v;
		}
		case "data_transfer_interval_hours":
		case "data_transfer_wakeup_duration_minutes":
		case "status_sync_interval_hours":
		case "status_sync_wakeup_duration_minutes":
		case "rwc_sync_interval_hours":
		case "rwc_sync_wakeup_duration_minutes":
		case "adaptive_scheduler_fail_count":
			return new long[] { -1, 0, 5, 24, 255, 256 };
		case "data_transfer_wakeup_time_minutes":
		case "data_transfer_retry_interval_minutes":
		case "status_sync_wakeup_time_minutes":
		case "status_sync_retry_interval_minutes":
		case "rwc_sync_wakeup_time_minutes":
		case "rwc_sync_retry_interval_minutes":
		case "adaptive_scheduler_interval":
		case "ppg_recording_duration_seconds":
		case "ppg_recording_interval_minutes":
			return new long[] { -1, 0, 60, 1439, 4660, 65535, 65536 };
		case "adc_sampling_rate":
			return range(0, 42);
		case "gsr_range":
			return range(0, 4);
		case "accel1_range":
		case "accel1_lp_mode":
		case "accel1_bandwidth":
		case "accel2_range":
		case "gyro_range":
		case "accel2_bandwidth":
		case "gyro_high_pass_cut_off":
		case "accel2_filter_cut_off":
		case "ppg_pulse_width":
		case "ppg_adc_resolution":
			return range(0, 3);
		case "accel1_rate":
			return range(0, 9);
		case "accel1_fifo_mode":
		case "accel2_gyro_fifo_mode":
			return new long[] { 0, 1, 3, 4, 6 };
		case "accel1_fifo_threshold":
			return range(0, 31);
		case "accel2_gyro_rate":
			return range(0, 8);
		case "accel2_fifo_decimation":
		case "gyro_fifo_decimation":
		case "ppg_sample_rate":
			return range(0, 7);
		case "ppg_sample_average":
			return range(0, 5);
		default:
			return range(0, 1);
		}
	}

	static long[] range(int from, int to) {
		long[] v = new long[to - from + 1];
		for (int i = 0; i < v.length; i++) {
			v[i] = from + i;
		}
		return v;
	}

	static void set(VerisenseDevice d, String key, long value) throws Exception {
		int v = (int) value;
		boolean on = value == 1;
		SensorLIS2DW12 a1 = d.getSensorLIS2DW12();
		SensorLSM6DS3 a2 = d.getSensorLSM6DS3();
		if (key.startsWith("data_transfer_") || key.startsWith("status_sync_") || key.startsWith("rwc_sync_")) {
			PendingEventSchedule s = key.startsWith("data_transfer_") ? d.getPendingEventScheduleDataTransfer()
					: key.startsWith("status_sync_") ? d.getPendingEventScheduleStatusSync()
							: d.getPendingEventScheduleRwcSync();
			if (key.endsWith("_interval_hours")) {
				s.setIntervalHours(v);
			} else if (key.endsWith("_wakeup_time_minutes")) {
				s.setWakeupTimeMinutes(v);
			} else if (key.endsWith("_wakeup_duration_minutes")) {
				s.setWakeupDurationMinutes(v);
			} else {
				s.setRetryIntervalMinutes(v);
			}
			return;
		}
		switch (key) {
		case "bluetooth_enabled": d.setBluetoothEnabled(on); break;
		case "usb_enabled": d.setUsbEnabled(on); break;
		case "prioritise_long_term_flash": d.setPrioritiseLongTermFlash(on); break;
		case "device_enabled": d.setDeviceEnabled(on); break;
		case "recording_enabled": d.setRecordingEnabled(on); break;
		case "data_compression_mode": d.setDataCompressionMode(DATA_COMPRESSION_MODE.values()[v]); break;
		case "passkey_mode": d.setPasskeyMode(PASSKEY_MODE.values()[v]); break;
		case "battery_type": d.setBatteryType(BATTERY_TYPE.values()[v]); break;
		case "recording_start_time": d.setRecordingStartTimeMinutes(value); break;
		case "recording_end_time": d.setRecordingEndTimeMinutes(value); break;
		case "ble_connection_retries_per_day": d.setBleConnectionRetriesPerDay(v); break;
		case "ble_tx_power": d.setBleTxPower(BLE_TX_POWER.getSettingFromMask((byte) v)); break;
		case "adaptive_scheduler_interval": d.setAdaptiveSchedulerInterval(v); break;
		case "adaptive_scheduler_fail_count": d.setAdaptiveSchedulerFailCount(v); break;
		case "ppg_recording_duration_seconds": d.setPpgRecordingDurationSeconds(v); break;
		case "ppg_recording_interval_minutes": d.setPpgRecordingIntervalMinutes(v); break;
		case "adc_sampling_rate":
			// The one byte is the battery's and the GSR's rate both: each class's own setter (the
			// battery's class takes no ISensorConfig).
			if (d.getSensorBatteryVoltage() != null) {
				d.getSensorBatteryVoltage().setSensorSamplingRate(ADC_SAMPLING_RATES.getForConfigValue(v));
			}
			if (d.getSensorGsr() != null) {
				d.getSensorGsr().setSensorSamplingRate(ADC_SAMPLING_RATES.getForConfigValue(v));
			}
			break;
		case "gsr_range": d.setSensorConfig(GSR_RANGE.getForConfigValue(v)); break;
		case "accel1_range": d.setSensorConfig(LIS2DW12_ACCEL_RANGE.getForConfigValue(v)); break;
		case "accel1_rate": a1.setAccelRateConfigValue(v); break;
		case "accel1_mode": d.setSensorConfig(LIS2DW12_MODE.getForConfigValue(v)); break;
		case "accel1_lp_mode": d.setSensorConfig(LIS2DW12_LP_MODE.getForConfigValue(v)); break;
		case "accel1_bandwidth": d.setSensorConfig(LIS2DW12_BW_FILT.getForConfigValue(v)); break;
		case "accel1_filtered_data_type": d.setSensorConfig(LIS2DW12_FILTERED_DATA_TYPE_SELECTION.getForConfigValue(v)); break;
		case "accel1_low_noise": d.setSensorConfig(LIS2DW12_LOW_NOISE.getForConfigValue(v)); break;
		case "accel1_hp_reference_mode": d.setSensorConfig(LIS2DW12_HP_REF_MODE.getForConfigValue(v)); break;
		case "accel1_fifo_mode": d.setSensorConfig(LIS2DW12_FIFO_MODE.getForConfigValue(v)); break;
		case "accel1_fifo_threshold": d.setSensorConfig(LIS2DW12_FIFO_THRESHOLD.getForConfigValue(v)); break;
		case "accel2_gyro_rate": d.setSensorConfig(LSM6DS3_RATE.getForConfigValue(v)); break;
		case "accel2_range": d.setSensorConfig(LSM6DS3_ACCEL_RANGE.getForConfigValue(v)); break;
		case "gyro_range": d.setSensorConfig(LSM6DS3_GYRO_RANGE.getForConfigValue(v)); break;
		case "accel2_fifo_decimation": d.setSensorConfig(FIFO_DECIMATION_ACCEL.getForConfigValue(v)); break;
		case "gyro_fifo_decimation": d.setSensorConfig(FIFO_DECIMATION_GYRO.getForConfigValue(v)); break;
		case "accel2_gyro_fifo_mode": d.setSensorConfig(FIFO_MODE.getForConfigValue(v)); break;
		case "accel2_bandwidth": d.setSensorConfig(ACCEL_ANTI_ALIASING_BANDWIDTH_FILTER.getForConfigValue(v)); break;
		case "gyro_high_pass_cut_off": d.setSensorConfig(HIGH_PASS_FILTER_CUT_OFF_FREQ_GYRO.getForConfigValue(v)); break;
		case "gyro_full_scale_125dps": a2.setGyroFullScaleAt12dps(on); break;
		case "gyro_high_performance_disabled": a2.setGyroHighPerformanceMode(on); break;
		case "gyro_high_pass_filter": a2.setGyroDigitalHighPassFilterEnable(on); break;
		case "gyro_high_pass_reset": a2.setGyroDigitalHighPassFilterReset(on); break;
		case "rounding_status": a2.setRoundingStatus(on); break;
		case "timer_pedo_fifo_enable": a2.setTimerPedoFifodEnable(on); break;
		case "timer_pedo_fifo_drdy": a2.setTimerPedoFifodDrdy(on); break;
		case "accel2_lpf2_selection": a2.setAccelLowPassFilterLpf2Selection(on); break;
		case "accel2_filter_cut_off":
			a2.setAccelHighPassFilterCutOffFreq(HIGH_PASS_FILTER_CUT_OFF_FREQ_ACCEL.getForConfigValue(v,
					a2.isAccelLowPassFilterLpf2Selection()));
			break;
		case "accel2_high_pass_slope_filter": a2.setAccelHighPassOrSlopeFilterSelectionEnable(on); break;
		case "accel2_low_pass_on_6d": a2.setLowPassOn6D(on); break;
		case "ppg_sample_rate": d.setSensorConfig(MAX86916_SAMPLE_RATE.getForConfigValue(v)); break;
		case "ppg_pulse_width": d.setSensorConfig(MAX86XXX_PULSE_WIDTH.getForConfigValue(v)); break;
		case "ppg_adc_resolution": d.setSensorConfig(MAX86XXX_ADC_RESOLUTION.getForConfigValue(v)); break;
		case "ppg_sample_average": d.setSensorConfig(MAX86XXX_SAMPLE_AVG.getForConfigValue(v)); break;
		case "ppg_proximity_detection_mode": d.setSensorConfig(PROX_DETECTION_MODE.getForConfigValue(v)); break;
		default:
			throw new IllegalArgumentException(key);
		}
	}

	/** The setting as the driver holds it after a parse; null where the device has no such part. */
	static String get(VerisenseDevice d, String key) throws Exception {
		if (key.startsWith("data_transfer_") || key.startsWith("status_sync_") || key.startsWith("rwc_sync_")) {
			PendingEventSchedule s = key.startsWith("data_transfer_") ? d.getPendingEventScheduleDataTransfer()
					: key.startsWith("status_sync_") ? d.getPendingEventScheduleStatusSync()
							: d.getPendingEventScheduleRwcSync();
			return "" + (key.endsWith("_interval_hours") ? s.getIntervalHours()
					: key.endsWith("_wakeup_time_minutes") ? s.getWakeupTimeMinutes()
							: key.endsWith("_wakeup_duration_minutes") ? s.getWakeupDurationMinutes()
									: s.getRetryIntervalMinutes());
		}
		SensorLIS2DW12 a1 = d.getSensorLIS2DW12();
		SensorLSM6DS3 a2 = d.getSensorLSM6DS3();
		SensorMAX86916 ppg = d.getSensorMax86916();
		SensorGSRVerisense gsr = d.getSensorGsr();
		switch (key) {
		case "bluetooth_enabled": return bit(d.isBluetoothEnabled());
		case "usb_enabled": return bit(d.isUsbEnabled());
		case "prioritise_long_term_flash": return bit(d.isPrioritiseLongTermFlash());
		case "device_enabled": return bit(d.isDeviceEnabled());
		case "recording_enabled": return bit(d.isRecordingEnabled());
		case "data_compression_mode": return "" + d.getDataCompressionMode().ordinal();
		case "passkey_mode": return "" + d.getPasskeyMode().ordinal();
		case "battery_type": return "" + d.getBatteryType().ordinal();
		case "recording_start_time": return "" + d.getRecordingStartTimeMinutes();
		case "recording_end_time": return "" + d.getRecordingEndTimeMinutes();
		case "ble_connection_retries_per_day": return "" + d.getBleConnectionRetriesPerDay();
		case "ble_tx_power": return d.getBleTxPower() == null ? "null" : "" + (d.getBleTxPower().getByteMask() & 0xFF);
		case "adaptive_scheduler_interval": return "" + d.getAdaptiveSchedulerInterval();
		case "adaptive_scheduler_fail_count": return "" + d.getAdaptiveSchedulerFailCount();
		case "ppg_recording_duration_seconds": return "" + d.getPpgRecordingDurationSeconds();
		case "ppg_recording_interval_minutes": return "" + d.getPpgRecordingIntervalMinutes();
		case "adc_sampling_rate":
			if (d.getSensorBatteryVoltage() != null) {
				return code(d.getSensorBatteryVoltage().getSensorSamplingRate());
			}
			return gsr == null ? null : code(gsr.getSensorSamplingRate());
		case "gsr_range": return gsr == null ? null : code(gsr.getGsrRange());
		default:
			break;
		}
		if (key.startsWith("accel1_")) {
			switch (key) {
			case "accel1_range": return "" + a1.getAccelRangeConfigValue();
			case "accel1_rate": return "" + a1.getAccelRateConfigValue();
			case "accel1_mode": return "" + a1.getAccelModeConfigValue();
			case "accel1_lp_mode": return "" + a1.getAccelLpModeConfigValue();
			case "accel1_bandwidth": return code(a1.getBwFilt());
			case "accel1_filtered_data_type": return code(a1.getFilteredDataTypeSelection());
			case "accel1_low_noise": return code(a1.getLowNoise());
			case "accel1_hp_reference_mode": return code(a1.getHpFilterMode());
			case "accel1_fifo_mode": return code(a1.getFifoMode());
			case "accel1_fifo_threshold": return code(a1.getFifoThreshold());
			default: throw new IllegalArgumentException(key);
			}
		}
		if (key.startsWith("ppg_")) {
			if (ppg == null) {
				return null;
			}
			switch (key) {
			case "ppg_sample_rate": return code(ppg.getSampleRate());
			case "ppg_pulse_width": return "" + ppg.getPpgPulseWidthConfigValue();
			case "ppg_adc_resolution": return "" + ppg.getPpgAdcResolutionConfigValue();
			case "ppg_sample_average": return "" + ppg.getPpgSampleAverageConfigValue();
			case "ppg_proximity_detection_mode": return code(ppg.getProximityDetectionMode());
			default: throw new IllegalArgumentException(key);
			}
		}
		if (a2 == null) {
			return null;
		}
		switch (key) {
		case "accel2_gyro_rate": return "" + a2.getRateConfigValue();
		case "accel2_range": return "" + a2.getAccelRangeConfigValue();
		case "gyro_range": return "" + a2.getGyroRangeConfigValue();
		case "accel2_fifo_decimation": return code(a2.getDecimationFifoAccel());
		case "gyro_fifo_decimation": return code(a2.getDecimationFifoGyro());
		case "accel2_gyro_fifo_mode": return a2.getFifoMode() == null ? "null" : code(a2.getFifoMode());
		case "accel2_bandwidth": return code(a2.getAccelAntiAliasingBandwidthFilter());
		case "gyro_full_scale_125dps": return bit(a2.isGyroFullScaleAt12dps());
		case "gyro_high_performance_disabled": return bit(a2.isGyroHighPerformanceMode());
		case "gyro_high_pass_filter": return bit(a2.isGyroDigitalHighPassFilterEnable());
		case "gyro_high_pass_cut_off": return code(a2.getGyroHighPassFilterCutOffFreq());
		case "gyro_high_pass_reset": return bit(a2.isGyroDigitalHpFilterReset());
		case "rounding_status": return bit(a2.isRoundingStatus());
		case "timer_pedo_fifo_enable": return bit(a2.isTimerPedoFifodEnable());
		case "timer_pedo_fifo_drdy": return bit(a2.isTimerPedoFifodDrdy());
		case "accel2_lpf2_selection": return bit(a2.isAccelLowPassFilterLpf2Selection());
		case "accel2_filter_cut_off": return code(a2.getAccelHighPassFilterCutOffFreq());
		case "accel2_high_pass_slope_filter": return bit(a2.isAccelHighPassOrSlopeFilterSelectionEnable());
		case "accel2_low_pass_on_6d": return bit(a2.isLowPassOn6D());
		default: throw new IllegalArgumentException(key);
		}
	}

	// --- Helpers ----------------------------------------------------------------------------------

	static int sensorId(String key) {
		for (Object[] s : SENSORS) {
			if (s[0].equals(key)) {
				return (Integer) s[1];
			}
		}
		throw new IllegalArgumentException(key);
	}

	static String sensorKey(int id) {
		for (Object[] s : SENSORS) {
			if ((Integer) s[1] == id) {
				return (String) s[0];
			}
		}
		return null;
	}

	static String bit(boolean b) {
		return b ? "1" : "0";
	}

	/** An enum's configValue (package-private in most of the sensor classes). */
	static String code(Object e) throws Exception {
		return "" + field(e, "configValue");
	}

	static Object field(Object o, String name) throws Exception {
		Field f = o.getClass().getDeclaredField(name);
		f.setAccessible(true);
		return f.get(o);
	}

	static String diff(byte[] base, byte[] bytes) {
		List<String> changes = new ArrayList<String>();
		for (int i = 0; i < Math.max(base.length, bytes.length); i++) {
			if (i >= base.length || i >= bytes.length || base[i] != bytes[i]) {
				changes.add(i + "=" + (i < bytes.length ? String.format("%02x", bytes[i] & 0xFF) : "--"));
			}
		}
		return changes.isEmpty() ? "-" : String.join(",", changes);
	}

	static String hex(byte[] b) {
		StringBuilder s = new StringBuilder();
		for (byte x : b) {
			s.append(String.format("%02x", x & 0xFF));
		}
		return s.toString();
	}

	static byte[] unhex(String s) {
		byte[] b = new byte[s.length() / 2];
		for (int i = 0; i < b.length; i++) {
			b[i] = (byte) Integer.parseInt(s.substring(2 * i, 2 * i + 2), 16);
		}
		return b;
	}
}
