import java.io.PrintStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;

import com.shimmerresearch.driver.ShimmerDevice;
import com.shimmerresearch.driverUtilities.ConfigOptionDetailsSensor;
import com.shimmerresearch.driverUtilities.ExpansionBoardDetails;
import com.shimmerresearch.driverUtilities.SensorDetails;
import com.shimmerresearch.driverUtilities.ShimmerVerDetails.FW_ID;
import com.shimmerresearch.driverUtilities.ShimmerVerObject;
import com.shimmerresearch.pcDriver.ShimmerPC;
import com.shimmerresearch.sensors.AbstractSensor.SENSORS;
import com.shimmerresearch.sensors.lsm6dsv.SensorLSM6DSV;
import com.shimmerresearch.sensors.mpu9x50.SensorMPU9X50;

/**
 * What the Java driver writes when a named setting is changed or a sensor is turned on or off, as
 * the reference for shimmer-logandstream's configuration editing (DEV-1256).
 *
 * <pre>
 * java -cp &lt;the driver's classpath&gt;;. ConfigSettingsReference settings|sensors|states \
 *     tests/data/config_write_devices.txt tests/data/config_settings_devices.txt
 * </pre>
 *
 * The devices come from both files: the first holds whole configurations (name, hardware, firmware
 * major, minor and internal, expansion board id, revision and special revision, the bytes in hex);
 * the second holds variants of them (name, the configuration they start from, the expansion
 * board, and the sensors the driver turns on before anything else, as Java sensor IDs, or "-").
 *
 * Each device is first normalised: the driver's model is built as connecting would
 * (setShimmerVersionObjectAndCreateSensorMap, setExpansionBoardDetailsAndCreateSensorMap,
 * configBytesParse), its sensors turned on, and configBytesGenerate(true) taken, with the
 * device's own MAC address (which that call replaces with 0xFF) put back. The driver regenerates
 * that configuration unchanged, which is checked. So every byte of the driver's output after a
 * change differs from the device's only where the change made it differ.
 *
 * Output, tab-separated, one line per item; byte lists are "index=hex" pairs where the driver's
 * output differs from the normalised configuration, "-" if nowhere:
 * <ul>
 * <li>DEVICE name hardware major minor internal board_id board_rev board_special config_hex</li>
 * <li>OPTION name label index value=label|value=label... (settings mode: every option table the
 * driver holds for the device, by its configuration label; index is the alternative table)</li>
 * <li>SET name key value diff (settings mode: the setting changed as the driver's
 * setConfigValueUsingConfigLabel, or its setter, changes it)</li>
 * <li>SENSOR name key on|off diff (sensors mode: ShimmerDevice.setSensorEnabledState)</li>
 * <li>STATE name key enabled compatible conflicts (states mode: the driver's sensor map after
 * configBytesParse of the device's own bytes, not normalised: whether each sensor is enabled,
 * whether the board has it (isVerCompatibleWithAnyOf), and which enabled sensors it conflicts with
 * (sensorMapConflictCheck)); also POWER name internal_exp_power after configBytesGenerate</li>
 * </ul>
 * The driver prints its own messages too; take the lines above.
 */
public class ConfigSettingsReference {

	/** The library's sensor keys and the Java sensor ID each is on a Shimmer3 and a Shimmer3R. */
	static final Object[][] SENSORS_BY_KEY = {
			{ "accel_ln", 2, 37 }, { "gyro", 30, 38 }, { "mag", 32, 42 }, { "accel_wr", 31, 39 },
			{ "alt_accel", 33, 40 }, { "alt_mag", 34, 41 }, { "pressure", 36, -1 }, { "battery", 3, 3 },
			{ "ext_exp_adc_a7", 4, 4 }, { "ext_exp_adc_a6", 5, 5 }, { "ext_exp_adc_a15", 6, 6 },
			{ "int_exp_adc_a1", 17, 17 }, { "int_exp_adc_a12", 7, 7 }, { "int_exp_adc_a13", 10, 10 },
			{ "int_exp_adc_a14", 13, 13 }, { "gsr", 19, 19 }, { "bridge_amp", 15, 15 },
			{ "resistance_amp", 16, 16 }, { "skin_temperature_probe", 104, 104 }, { "ppg", 105, 105 },
			{ "ppg1", 110, 110 }, { "ppg2", 113, 113 }, { "ecg", 100, 100 }, { "emg", 101, 101 },
			{ "exg_test", 102, 102 }, { "exg_respiration", 103, 103 }, { "exg_custom", 116, 116 },
			{ "exg_three_unipolar", 106, 106 } };

	/** Settings set through a configuration label: key, label, kind (choice, bool, text). */
	static final String[][] LABELLED = {
			{ "accel_ln_range", "Low Noise Accel Range", "choice" },
			{ "wr_accel_range", "Wide Range Accel Range", "choice" },
			{ "wr_accel_rate", "Wide Range Accel Rate", "choice" },
			{ "wr_accel_low_power", "Wide Range Accel Low-Power Mode", "bool" },
			{ "mag_range", "Mag Range", "choice" }, { "mag_rate", "Mag Rate", "choice" },
			{ "gyro_range", "Gyro Range", "choice" },
			{ "alt_accel_rate", "High G Accel Rate", "choice" },
			{ "alt_mag_range", "Alternate Mag Range", "choice" },
			{ "alt_mag_rate", "Alternate Mag Rate", "choice" },
			{ "pressure_resolution", "Pressure Resolution", "choice" },
			{ "gsr_range", "GSR Range", "choice" },
			{ "internal_exp_power", "Internal Expansion Board Power", "bool" },
			{ "bluetooth_baud_rate", "Bluetooth Baud Rate", "int" },
			{ "button_start", "User Button", "bool" }, { "single_touch", "Single Touch Start", "bool" },
			{ "tcxo", "TCX0", "bool" }, { "rtc_error_leds", "RTC Error LEDs", "bool" },
			{ "sd_error_leds", "SD Error LEDs", "bool" },
			{ "low_power_autostop", "Low-power Autostop", "bool" },
			{ "estimated_experiment_length", "Estimated Duration", "text" },
			{ "maximum_experiment_length", "Maximum Duration", "text" },
			{ "trial_id", "Experiment ID", "text" }, { "number_of_shimmers", "Number Of Shimmers", "text" },
			{ "device_name", "Shimmer Name", "text" }, { "trial_name", "Trial Name", "text" } };

	/** The settings every supported device's configuration carries, whatever its options list. */
	static final List<String> ALWAYS = Arrays.asList("bluetooth_baud_rate", "button_start", "single_touch",
			"tcxo", "rtc_error_leds", "sd_error_leds", "low_power_autostop", "estimated_experiment_length",
			"maximum_experiment_length", "trial_id", "number_of_shimmers", "device_name", "trial_name");

	static final String[] NUMBERS = { "-5", "0", "1", "60", "255", "256", "3600", "65535", "65536" };
	static final String[] DEVICE_NAMES = { "", "AB", "ThisNameIsWayTooLong", "1abc", "a b-c!", "Name.With_OK",
			"RADIO-1", "ROUNDTRIP" };
	static final String[] TRIAL_NAMES = { "", "T", "TRIAL-9", "Trial9", "ABCDEFGHIJKL", "ABCDEFGHIJKLM",
			"a b!c", "!!!" };

	static PrintStream out;

	public static void main(String[] args) throws Exception {
		out = new PrintStream(System.out, true, "UTF-8");
		String mode = args[0];
		Map<String, String[]> devices = readDevices(Arrays.copyOfRange(args, 1, args.length));
		for (String[] f : devices.values()) {
			if (mode.equals("states")) {
				states(f);
				continue;
			}
			byte[] base = normalised(f);
			out.println(String.join("\t", "DEVICE", f[0], f[1], f[2], f[3], f[4], f[5], f[6], f[7], hex(base)));
			if (mode.equals("settings")) {
				settings(f, base);
			} else if (mode.equals("sensors")) {
				sensors(f, base);
			}
		}
	}

	// --- Settings ---------------------------------------------------------------------------------

	static void settings(String[] f, byte[] base) throws Exception {
		ShimmerPC probe = device(f, base);
		Map<String, ConfigOptionDetailsSensor> options = probe.getConfigOptionsMap();
		for (String label : new java.util.TreeSet<String>(options.keySet())) {
			if (!isSettingLabel(label)) {
				continue;
			}
			ConfigOptionDetailsSensor o = options.get(label);
			for (int index = 0; index <= 6; index++) {
				Integer[] values = index == 0 ? o.mConfigValues : (Integer[]) field(o, "mConfigValuesAlt" + index);
				String[] labels = index == 0 ? o.mGuiValues : (String[]) field(o, "mGuiValuesAlt" + index);
				if (values == null || labels == null) {
					continue;
				}
				List<String> pairs = new ArrayList<String>();
				for (int i = 0; i < Math.min(values.length, labels.length); i++) {
					pairs.add(values[i] + "=" + labels[i]);
				}
				out.println(String.join("\t", "OPTION", f[0], label, Integer.toString(index), String.join("|", pairs)));
			}
		}
		boolean everyBoard = f[10].equals("base");
		for (String[] s : LABELLED) {
			String key = s[0], label = s[1], kind = s[2];
			// The SD, trial and Bluetooth settings are the same on every board: on the
			// configurations themselves, not their variants.
			if (ALWAYS.contains(key) ? !everyBoard : !options.containsKey(label)) {
				continue;
			}
			for (String value : values(key, kind, options.get(label))) {
				ShimmerPC shimmer = device(f, base);
				Object v = kind.equals("bool") ? (Object) value.equals("1")
						: kind.equals("text") ? value : (Object) Integer.parseInt(value);
				shimmer.setConfigValueUsingConfigLabel(label, v);
				out.println(String.join("\t", "SET", f[0], key, value, diff(base, generate(shimmer))));
			}
		}
		// Settings the driver sets through a setter rather than a configuration label.
		for (String value : everyBoard ? new String[] { "0", "1" } : new String[0]) {
			ShimmerPC shimmer = device(f, base);
			shimmer.setDisableBluetooth(value.equals("1"));
			out.println(String.join("\t", "SET", f[0], "bluetooth_disabled", value, diff(base, generate(shimmer))));
		}
		for (String value : everyBoard ? new String[] { "0", "1", "305419896", "1593445132", "4294967295" } : new String[0]) {
			ShimmerPC shimmer = device(f, base);
			shimmer.setConfigTime(Long.parseLong(value));
			out.println(String.join("\t", "SET", f[0], "configuration_time", value, diff(base, generate(shimmer))));
		}
		boolean shimmer3r = Integer.parseInt(f[1]) == 10;
		if (options.containsKey("Gyro Sampling Rate")) {
			String[] rates = shimmer3r ? new String[] { "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12" }
					: new String[] { "0", "1", "7", "38", "155", "254", "255" };
			for (String value : rates) {
				ShimmerPC shimmer = device(f, base);
				int code = Integer.parseInt(value);
				if (shimmer3r) {
					((SensorLSM6DSV) shimmer.getSensorClass(SENSORS.LSM6DSV)).setLSM6DSVGyroAccelRate(code);
				} else {
					((SensorMPU9X50) shimmer.getSensorClass(SENSORS.MPU9X50)).setMPU9X50GyroAccelRate(code);
				}
				out.println(String.join("\t", "SET", f[0], "imu_rate", value, diff(base, generate(shimmer))));
			}
		}
	}

	static boolean isSettingLabel(String label) {
		for (String[] s : LABELLED) {
			if (s[1].equals(label)) {
				return true;
			}
		}
		return label.equals("Gyro Sampling Rate") || label.equals("High G Accel Range");
	}

	/** Every value of every option table the driver holds for the setting, or probes for the rest. */
	static List<String> values(String key, String kind, ConfigOptionDetailsSensor o) throws Exception {
		LinkedHashSet<String> values = new LinkedHashSet<String>();
		if (kind.equals("bool")) {
			values.addAll(Arrays.asList("0", "1"));
		} else if (key.equals("device_name")) {
			values.addAll(Arrays.asList(DEVICE_NAMES));
		} else if (key.equals("trial_name")) {
			values.addAll(Arrays.asList(TRIAL_NAMES));
		} else if (kind.equals("text")) {
			values.addAll(Arrays.asList(NUMBERS));
		} else if (key.equals("bluetooth_baud_rate")) {
			for (int i = 0; i <= 10; i++) {
				values.add(Integer.toString(i));
			}
		} else {
			for (int index = 0; index <= 6; index++) {
				Integer[] v = index == 0 ? o.mConfigValues : (Integer[]) field(o, "mConfigValuesAlt" + index);
				if (v != null) {
					for (Integer i : v) {
						values.add(Integer.toString(i));
					}
				}
			}
		}
		return new ArrayList<String>(values);
	}

	// --- Sensors ----------------------------------------------------------------------------------

	static void sensors(String[] f, byte[] base) throws Exception {
		ShimmerPC probe = device(f, base);
		for (Object[] s : SENSORS_BY_KEY) {
			int id = sensorId(probe, s);
			SensorDetails details = probe.getSensorMap().get(id);
			if (details == null || !probe.isVerCompatibleWithAnyOf(details.mSensorDetailsRef.mListOfCompatibleVersionInfo)) {
				continue;
			}
			for (boolean on : new boolean[] { true, false }) {
				ShimmerPC shimmer = device(f, base);
				shimmer.setSensorEnabledState(id, on);
				out.println(String.join("\t", "SENSOR", f[0], (String) s[0], on ? "on" : "off", diff(base, generate(shimmer))));
			}
		}
	}

	static int sensorId(ShimmerPC shimmer, Object[] s) {
		boolean shimmer3r = shimmer.getHardwareVersion() == 10;
		if (s[0].equals("pressure")) {
			return !shimmer3r ? 36 : shimmer.getSensorMap().containsKey(44) ? 44 : 43;
		}
		return (Integer) s[shimmer3r ? 2 : 1];
	}

	/** The sensor map as configBytesParse leaves it, for the device's own bytes. */
	static void states(String[] f) throws Exception {
		ShimmerPC shimmer = device(f, unhex(f[8]));
		out.println(String.join("\t", "DEVICE", f[0], f[1], f[2], f[3], f[4], f[5], f[6], f[7], f[8]));
		for (Object[] s : SENSORS_BY_KEY) {
			int id = sensorId(shimmer, s);
			SensorDetails details = shimmer.getSensorMap().get(id);
			if (details == null) {
				continue;
			}
			// A PPG is on as its inputs are (checkIfSensorEnabled), and conflicts as they do.
			List<Integer> inputs = id == 105 ? Arrays.asList(8, 11)
					: id == 110 ? Arrays.asList(9, 12) : id == 113 ? Arrays.asList(18, 14) : Arrays.asList(id);
			boolean enabled = id == 105 || id == 110 || id == 113 ? shimmer.checkIfSensorEnabled(id) : details.isEnabled();
			boolean compatible = shimmer.isVerCompatibleWithAnyOf(details.mSensorDetailsRef.mListOfCompatibleVersionInfo);
			LinkedHashSet<String> conflicts = new LinkedHashSet<String>();
			for (Integer input : inputs) {
				List<Integer> ids = shimmer.isSensorEnabled(input) ? shimmer.sensorMapConflictCheck(input) : null;
				if (ids != null) {
					for (Integer c : ids) {
						conflicts.add(keyOf(shimmer, c));
					}
				}
			}
			out.println(String.join("\t", "STATE", f[0], (String) s[0], enabled ? "1" : "0", compatible ? "1" : "0",
					conflicts.isEmpty() ? "-" : String.join(",", conflicts)));
		}
		shimmer.configBytesGenerate(true);
		out.println(String.join("\t", "POWER", f[0], Integer.toString(shimmer.getInternalExpPower())));
	}

	/** The library's key for a Java sensor ID, or the ID itself for one it has no key for. */
	static String keyOf(ShimmerPC shimmer, int id) {
		for (Object[] s : SENSORS_BY_KEY) {
			if (sensorId(shimmer, s) == id) {
				return (String) s[0];
			}
		}
		if (id == 8 || id == 11) {
			return "ppg";
		}
		if (id == 9 || id == 12) {
			return "ppg1";
		}
		if (id == 18 || id == 14) {
			return "ppg2";
		}
		return Integer.toString(id);
	}

	// --- Devices ----------------------------------------------------------------------------------

	static Map<String, String[]> readDevices(String[] files) throws Exception {
		Map<String, String[]> devices = new LinkedHashMap<String, String[]>();
		for (String file : files) {
			for (String line : Files.readAllLines(Paths.get(file))) {
				if (line.trim().isEmpty() || line.startsWith("#")) {
					continue;
				}
				String[] f = line.trim().split("[ \t]+");
				if (f.length == 9) {
					String[] d = Arrays.copyOf(f, 11);
					d[10] = "base";
					devices.put(f[0], d);
				} else {
					// name, the configuration it starts from, board id, revision, special, sensors on,
					// and optionally bytes of its own ("index=hex,...")
					String[] from = devices.get(f[1]);
					byte[] bytes = unhex(from[8]);
					if (f.length > 6) {
						for (String b : f[6].split(",")) {
							String[] kv = b.split("=");
							bytes[Integer.parseInt(kv[0])] = (byte) Integer.parseInt(kv[1], 16);
						}
					}
					devices.put(f[0], new String[] { f[0], from[1], from[2], from[3], from[4], f[2], f[3], f[4], hex(bytes), f[5], "variant" });
				}
			}
		}
		return devices;
	}

	/** The device's configuration as the driver regenerates it, with its sensors turned on. */
	static byte[] normalised(String[] f) throws Exception {
		byte[] own = unhex(f[8]);
		ShimmerPC shimmer = device(f, own);
		if (f[9] != null && !f[9].equals("-")) {
			for (String id : f[9].split(",")) {
				shimmer.setSensorEnabledState(Integer.parseInt(id), true);
			}
		}
		byte[] base = generate(shimmer);
		System.arraycopy(own, 224, base, 224, 6);
		byte[] again = generate(device(f, base));
		System.arraycopy(own, 224, again, 224, 6);
		if (!Arrays.equals(base, again)) {
			throw new IllegalStateException(f[0] + ": the driver does not regenerate its own configuration: " + diff(base, again));
		}
		return base;
	}

	static ShimmerPC device(String[] f, byte[] bytes) {
		ShimmerPC shimmer = new ShimmerPC();
		shimmer.setShimmerVersionObjectAndCreateSensorMap(new ShimmerVerObject(Integer.parseInt(f[1]), FW_ID.LOGANDSTREAM,
				Integer.parseInt(f[2]), Integer.parseInt(f[3]), Integer.parseInt(f[4])));
		shimmer.setExpansionBoardDetailsAndCreateSensorMap(
				new ExpansionBoardDetails(Integer.parseInt(f[5]), Integer.parseInt(f[6]), Integer.parseInt(f[7])));
		// As connecting does: the MAC address the device reports, which names a device left unnamed.
		shimmer.setMacIdFromUart(hex(Arrays.copyOfRange(bytes, 224, 230)).toUpperCase());
		shimmer.configBytesParse(bytes.clone());
		return shimmer;
	}

	static byte[] generate(ShimmerDevice shimmer) {
		return shimmer.configBytesGenerate(true).clone();
	}

	static Object field(Object o, String name) throws Exception {
		java.lang.reflect.Field f = ConfigOptionDetailsSensor.class.getDeclaredField(name);
		f.setAccessible(true);
		return f.get(o);
	}

	/** Where the driver's output differs from the normalised configuration, the device's MAC aside. */
	static String diff(byte[] base, byte[] bytes) {
		List<String> d = new ArrayList<String>();
		for (int i = 0; i < base.length; i++) {
			if (bytes[i] != base[i] && !(i >= 224 && i < 230)) {
				d.add(i + "=" + String.format("%02x", bytes[i] & 0xFF));
			}
		}
		return d.isEmpty() ? "-" : String.join(",", d);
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
