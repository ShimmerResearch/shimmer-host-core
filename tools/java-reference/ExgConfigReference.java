import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Map;

import com.shimmerresearch.driver.Configuration;
import com.shimmerresearch.driver.ShimmerObject;
import com.shimmerresearch.driverUtilities.ConfigOptionDetailsSensor;
import com.shimmerresearch.driverUtilities.ExpansionBoardDetails;
import com.shimmerresearch.driverUtilities.ShimmerVerDetails.FW_ID;
import com.shimmerresearch.driverUtilities.ShimmerVerObject;
import com.shimmerresearch.exgConfig.ExGConfigBytesDetails.EXG_SETTINGS;
import com.shimmerresearch.exgConfig.ExGConfigOptionDetails.EXG_CHIP_INDEX;
import com.shimmerresearch.pcDriver.ShimmerPC;
import com.shimmerresearch.sensors.SensorEXG;

/**
 * What the Java driver makes of the ExG chips' configuration (configuration bytes 10-29, and the
 * ExG enable bits in bytes 3 and 5), as the reference for shimmer-logandstream's ExG settings
 * (DEV-1256).
 *
 * Each device is built as connecting would build it (the hardware and firmware version, the
 * expansion board, then configBytesParse of the bytes the device holds), changed with the driver's
 * own API, and configBytesGenerate(true) printed: the bytes writeConfigBytes sends.
 *
 * <pre>
 * java ExgConfigReference devices tests/data/config_write_devices.txt
 *     the ExG devices of tests/data/config_write_exg_devices.txt, derived from the recordings'
 *     configurations (see that file), each as "DEVICE" and the line
 * java ExgConfigReference reference tests/data/config_write_devices.txt tests/data/config_write_exg_devices.txt
 *     the reference, for every device with an ExG board in those files:
 *     OPTIONS device key values...    the setting's options (setConfigValueUsingConfigLabel's
 *                                     labels), or "-" where the device has no such setting
 *     GET device key value            getConfigValueUsingConfigLabel, on the bytes as parsed
 *     SET device key value bytes      setConfigValueUsingConfigLabel(label, value)
 *     PRESET device sensor divider bytes
 *                                     setSensorEnabledState(sensor, true) on the device's bytes
 *                                     with the sampling-rate divider set to `divider` (on the
 *                                     PRESET_DEVICES)
 *     OFF device sensor bytes         setSensorEnabledState(sensor, false)
 *     bytes: configBytesGenerate(true)'s bytes 0-29 in hex
 * </pre>
 *
 * The per-chip and per-channel gains have no configuration label: they are set with
 * ShimmerObject.setExGGainSetting(chip, channel, value), which writeEXGGainSetting(chip, channel,
 * gain) uses. The driver prints its own messages too; take the lines above.
 */
public class ExgConfigReference {

	/** The library's key, and the driver's configuration label. */
	static final String[][] LABELS = {
			{ "exg_resolution", SensorEXG.GuiLabelConfig.EXG_RESOLUTION },
			{ "exg_gain", SensorEXG.GuiLabelConfig.EXG_GAIN },
			{ "exg_rate", SensorEXG.GuiLabelConfig.EXG_RATE },
			{ "exg_reference_electrode", SensorEXG.GuiLabelConfig.EXG_REFERENCE_ELECTRODE },
			{ "exg_lead_off_detection", SensorEXG.GuiLabelConfig.EXG_LEAD_OFF_DETECTION },
			{ "exg_lead_off_current", SensorEXG.GuiLabelConfig.EXG_LEAD_OFF_CURRENT },
			{ "exg_lead_off_comparator", SensorEXG.GuiLabelConfig.EXG_LEAD_OFF_COMPARATOR },
			{ "exg_respiration_detect_freq", SensorEXG.GuiLabelConfig.EXG_RESPIRATION_DETECT_FREQ },
			{ "exg_respiration_detect_phase", SensorEXG.GuiLabelConfig.EXG_RESPIRATION_DETECT_PHASE } };

	/** The values each setting is set to: every option it has anywhere, and a few beyond. */
	static final int[][] VALUES = {
			{ 0, 1 },
			{ 0, 1, 2, 3, 4, 5, 6 },
			{ 0, 1, 2, 3, 4, 5, 6 },
			{ 0, 3, 5, 7, 13 },
			{ 0, 1 },
			{ 0, 1, 2, 3 },
			{ 0, 1, 2, 3, 4, 5, 6, 7 },
			{ 0, 1 },
			{ 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15 } };

	/** The ExG sensors, by the library's names. */
	static final Object[][] SENSORS = {
			{ "ecg", Configuration.Shimmer3.SENSOR_ID.HOST_ECG },
			{ "emg", Configuration.Shimmer3.SENSOR_ID.HOST_EMG },
			{ "exg_test", Configuration.Shimmer3.SENSOR_ID.HOST_EXG_TEST },
			{ "exg_respiration", Configuration.Shimmer3.SENSOR_ID.HOST_EXG_RESPIRATION },
			{ "exg_custom", Configuration.Shimmer3.SENSOR_ID.HOST_EXG_CUSTOM },
			{ "exg_three_unipolar", Configuration.Shimmer3.SENSOR_ID.HOST_EXG_THREE_UNIPOLAR } };

	/**
	 * The sampling-rate dividers each preset is loaded at: 1 Hz to 2048 Hz, with the rates either
	 * side of each ADS1292R data-rate step (125, 250, 500, 1000 and 2000 Hz).
	 */
	static final int[] DIVIDERS = { 32768, 640, 328, 263, 262, 256, 132, 131, 128, 66, 65, 64, 33, 32, 17, 16 };

	/**
	 * The devices the presets are loaded on: each board and hardware with its ExG registers cleared,
	 * and two with another sensor on in 16-bit.
	 */
	static final List<String> PRESET_DEVICES = Arrays.asList("shimmer3_exg", "shimmer3_exg_rev3", "shimmer3_sr37",
			"shimmer3r_exg", "shimmer3_exg_emg16", "shimmer3r_exg_resp16");

	public static void main(String[] args) throws Exception {
		if (args[0].equals("devices")) {
			devices(args[1]);
			return;
		}
		for (int i = 1; i < args.length; i++) {
			for (String line : Files.readAllLines(Paths.get(args[i]))) {
				if (line.trim().isEmpty() || line.startsWith("#")) {
					continue;
				}
				String[] f = line.trim().split("\\s+");
				// The ExG boards; not config_write_devices.txt's variants of shimmer3_exg with every
				// other sensor on or off, whose ExG registers are its own.
				int board = Integer.parseInt(f[5]);
				if ((board == 37 || board == 47) && !f[0].endsWith("_all") && !f[0].endsWith("_none")) {
					reference(f);
				}
			}
		}
	}

	static void reference(String[] f) throws Exception {
		String name = f[0];
		for (int k = 0; k < LABELS.length; k++) {
			String key = LABELS[k][0];
			String label = LABELS[k][1];
			ShimmerPC shimmer = device(f);
			Map<String, ConfigOptionDetailsSensor> options = shimmer.getConfigOptionsMap();
			ConfigOptionDetailsSensor option = options.get(label);
			if (option == null) {
				System.out.println("OPTIONS " + name + " " + key + " -");
				continue;
			}
			shimmer.checkConfigOptionValues(label);
			Integer[] values = option.getConfigValues();
			System.out.println("OPTIONS " + name + " " + key + " " + join(values));
			// A fresh model: reading these two settings can change them (checkConfigOptionValues).
			System.out.println("GET " + name + " " + key + " " + device(f).getConfigValueUsingConfigLabel(label));
			for (int value : VALUES[k]) {
				ShimmerPC changed = device(f);
				changed.setConfigValueUsingConfigLabel(label, value);
				System.out.println("SET " + name + " " + key + " " + value + " " + hex(changed.configBytesGenerate(true)));
			}
		}
		Method setGain = ShimmerObject.class.getDeclaredMethod("setExGGainSetting", EXG_CHIP_INDEX.class, int.class,
				int.class);
		setGain.setAccessible(true);
		String[] gainSettings = { EXG_SETTINGS.REG4_CHANNEL_1_PGA_GAIN, EXG_SETTINGS.REG5_CHANNEL_2_PGA_GAIN };
		for (EXG_CHIP_INDEX chip : EXG_CHIP_INDEX.values()) {
			for (int channel = 1; channel <= 2; channel++) {
				String key = "exg_chip" + (chip.ordinal() + 1) + "_ch" + channel + "_gain";
				System.out.println("GET " + name + " " + key + " "
						+ device(f).getExgPropertySingleChip(chip, gainSettings[channel - 1]));
				for (int value = 0; value <= 6; value++) {
					ShimmerPC changed = device(f);
					setGain.invoke(changed, chip, channel, value);
					System.out.println("SET " + name + " " + key + " " + value + " " + hex(changed.configBytesGenerate(true)));
				}
			}
		}
		for (Object[] sensor : SENSORS) {
			for (int divider : PRESET_DEVICES.contains(name) ? DIVIDERS : new int[0]) {
				String[] g = f.clone();
				byte[] bytes = unhex(f[8]);
				bytes[0] = (byte) (divider & 0xFF);
				bytes[1] = (byte) (divider >> 8);
				g[8] = hex(bytes, bytes.length);
				ShimmerPC shimmer = device(g);
				shimmer.setSensorEnabledState((int) sensor[1], true);
				System.out.println("PRESET " + name + " " + sensor[0] + " " + divider + " " + hex(shimmer.configBytesGenerate(true)));
			}
			ShimmerPC shimmer = device(f);
			shimmer.setSensorEnabledState((int) sensor[1], false);
			System.out.println("OFF " + name + " " + sensor[0] + " " + hex(shimmer.configBytesGenerate(true)));
		}
	}

	/**
	 * The ExG devices derived from the recordings' configurations: a device's bytes with the ExG
	 * registers and enable bits (bytes 10-29, and bytes 3 and 5's ExG bits) that the driver sets
	 * when an ExG sensor is turned on at 51.2 Hz, every other byte the recording's own.
	 */
	static void devices(String file) throws Exception {
		List<String[]> bases = new ArrayList<String[]>();
		for (String line : Files.readAllLines(Paths.get(file))) {
			if (!line.trim().isEmpty() && !line.startsWith("#")) {
				bases.add(line.trim().split("\\s+"));
			}
		}
		String[] shimmer3 = find(bases, "shimmer3_exg");
		String[] shimmer3r = find(bases, "shimmer3r_2f31");
		// A Shimmer3R on an ExG board: the recorded Shimmer3R's bytes, on SR47-8-1.
		String[] shimmer3rExg = { "shimmer3r_exg", shimmer3r[1], shimmer3r[2], shimmer3r[3], shimmer3r[4], "47", "8", "1",
				shimmer3r[8] };
		// The Shimmer3 on an ExG board of revision 3, the last before its chip clocks were joined, and on
		// an SR37 (ECG/EMG, no respiration).
		String[] rev3 = { "shimmer3_exg_rev3", shimmer3[1], shimmer3[2], shimmer3[3], shimmer3[4], "47", "3", "0", shimmer3[8] };
		String[] sr37 = { "shimmer3_sr37", shimmer3[1], shimmer3[2], shimmer3[3], shimmer3[4], "37", "2", "0", shimmer3[8] };
		print(shimmer3rExg);
		print(rev3);
		print(sr37);
		print(derive(shimmer3, "shimmer3_exg_ecg24", Configuration.Shimmer3.SENSOR_ID.HOST_ECG, 1));
		print(derive(shimmer3, "shimmer3_exg_emg16", Configuration.Shimmer3.SENSOR_ID.HOST_EMG, 0));
		print(derive(shimmer3, "shimmer3_exg_test16", Configuration.Shimmer3.SENSOR_ID.HOST_EXG_TEST, 0));
		String[] resp24 = derive(shimmer3, "shimmer3_exg_resp24", Configuration.Shimmer3.SENSOR_ID.HOST_EXG_RESPIRATION, 1);
		print(resp24);
		print(derive(shimmer3, "shimmer3_exg_unipolar24", Configuration.Shimmer3.SENSOR_ID.HOST_EXG_THREE_UNIPOLAR, 1));
		print(derive(shimmer3, "shimmer3_exg_custom16", Configuration.Shimmer3.SENSOR_ID.HOST_EXG_CUSTOM, 0));
		print(derive(sr37, "shimmer3_sr37_ecg24", Configuration.Shimmer3.SENSOR_ID.HOST_ECG, 1));
		print(derive(shimmer3rExg, "shimmer3r_exg_ecg24", Configuration.Shimmer3.SENSOR_ID.HOST_ECG, 1));
		print(derive(shimmer3rExg, "shimmer3r_exg_resp16", Configuration.Shimmer3.SENSOR_ID.HOST_EXG_RESPIRATION, 0));
		// Registers no setting reaches all of, as a host other than the driver may have written them:
		// bits the driver drops, and its must-be bits the wrong way round, on both chips in 24-bit.
		byte[] odd = unhex(shimmer3[8]);
		byte[] registers = unhex("fa57ef1515c0ffff00fe" + "7d0402050500c0bf3d7a");
		System.arraycopy(registers, 0, odd, 10, 20);
		odd[3] |= 0x18;
		String[] g = shimmer3.clone();
		g[0] = "shimmer3_exg_odd";
		g[8] = hex(odd, odd.length);
		print(g);
		// Respiration at 64 kHz, where the phase takes half as many steps.
		ShimmerPC at64khz = device(resp24);
		at64khz.setConfigValueUsingConfigLabel(SensorEXG.GuiLabelConfig.EXG_RESPIRATION_DETECT_FREQ, 1);
		print(merge(resp24, "shimmer3_exg_resp24_64khz", at64khz.configBytesGenerate(true)));
	}

	/** `base` with the ExG sensor turned on at 51.2 Hz and the resolution set (0 16-bit, 1 24-bit). */
	static String[] derive(String[] base, String name, int sensor, int resolution) {
		ShimmerPC shimmer = device(base);
		shimmer.setSensorEnabledState(sensor, true);
		shimmer.setConfigValueUsingConfigLabel(SensorEXG.GuiLabelConfig.EXG_RESOLUTION, resolution);
		return merge(base, name, shimmer.configBytesGenerate(true));
	}

	/** `base` with the ExG registers and enable bits of `made`. */
	static String[] merge(String[] base, String name, byte[] made) {
		byte[] bytes = unhex(base[8]);
		System.arraycopy(made, 10, bytes, 10, 20);
		bytes[3] = (byte) ((bytes[3] & ~0x18) | (made[3] & 0x18));
		bytes[5] = (byte) ((bytes[5] & ~0x18) | (made[5] & 0x18));
		String[] g = base.clone();
		g[0] = name;
		g[8] = hex(bytes, bytes.length);
		return g;
	}

	static String[] find(List<String[]> devices, String name) {
		for (String[] f : devices) {
			if (f[0].equals(name)) {
				return f;
			}
		}
		throw new IllegalArgumentException(name);
	}

	static void print(String[] f) {
		System.out.println("DEVICE " + String.join(" ", f));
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

	static String join(Integer[] values) {
		StringBuilder sb = new StringBuilder();
		for (Integer v : values) {
			sb.append(sb.length() == 0 ? "" : " ").append(v);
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

	static String hex(byte[] b) {
		return hex(b, 30);
	}

	static String hex(byte[] b, int length) {
		StringBuilder sb = new StringBuilder();
		for (int i = 0; i < length; i++) {
			sb.append(String.format("%02x", b[i] & 0xFF));
		}
		return sb.toString();
	}
}
