package com.shimmerresearch.hostcore.capture;

import java.util.Collections;
import java.util.HashMap;
import java.util.Locale;
import java.util.Map;

import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.logandstream.Calibration;
import com.shimmerresearch.hostcore.logandstream.If820Unsupported;
import com.shimmerresearch.hostcore.logandstream.NamePlatform;

/**
 * Words and numbers as every Capture app shows them (bindings/CAPTURE.md), so that the apps compare:
 * the factory test's result, percentages, sizes, a clock's difference, the Bluetooth module's label,
 * the platform that wrote a name record, a module image chosen and why a module may not be updated,
 * and the configuration editor's names for the library's sensors.
 */
final class Text {

	/** What Write asks before it writes an Audio Recording that keeps raw audio (bindings/CAPTURE.md, The configuration). */
	static final String SPEECH_QUESTION = "Audio Recording is set to keep raw audio, and raw audio records speech: everyone near the "
			+ "device needs to know. Write this configuration?";

	/** The factory test's suites, as the firmware numbers them. */
	static final String[] FACTORY_TEST_SUITES = { "Everything", "LEDs only", "Chips only", "LED operating states" };

	/** The sensors' names, as bindings/CAPTURE.md gives them. */
	static final Map<String, String> SENSOR_NAMES;

	/** The configuration's range setting for each calibrated sensor, to mark the range in use. */
	static final Map<String, String> RANGE_SETTINGS;

	static {
		Map<String, String> names = new HashMap<String, String>();
		String[] pairs = { "accel_ln", "Low-noise accelerometer", "gyro", "Gyroscope", "mag", "Magnetometer", "accel_wr",
				"Wide-range accelerometer", "alt_accel", "High-g accelerometer", "alt_mag", "Second magnetometer",
				"pressure", "Pressure and temperature", "battery", "Battery voltage", "ext_exp_adc_a7", "External ADC A7",
				"ext_exp_adc_a6", "External ADC A6", "ext_exp_adc_a15", "External ADC A15", "int_exp_adc_a1",
				"Internal ADC A1", "int_exp_adc_a12", "Internal ADC A12", "int_exp_adc_a13", "Internal ADC A13",
				"int_exp_adc_a14", "Internal ADC A14", "gsr", "GSR", "ppg", "PPG", "ecg", "ECG", "emg", "EMG", "exg_test",
				"ExG test signal", "exg_respiration", "Respiration", "exg_three_unipolar", "ExG three unipolar inputs",
				"exg_custom", "ExG custom", "bridge_amp", "Bridge amplifier", "resistance_amp", "Resistance amplifier",
				"skin_temperature_probe", "Skin temperature probe" };
		for (int i = 0; i < pairs.length; i += 2) {
			names.put(pairs[i], pairs[i + 1]);
		}
		SENSOR_NAMES = Collections.unmodifiableMap(names);
		Map<String, String> ranges = new HashMap<String, String>();
		ranges.put("accel_ln", "accel_ln_range");
		ranges.put("gyro", "gyro_range");
		ranges.put("accel_wr", "wr_accel_range");
		ranges.put("mag", "mag_range");
		ranges.put("alt_accel", "alt_accel_range");
		ranges.put("alt_mag", "alt_mag_range");
		RANGE_SETTINGS = Collections.unmodifiableMap(ranges);
	}

	private Text() {
	}

	/** {@code received / (received + missing)} in percent; NaN before any. */
	static double percent(long received, long missing) {
		return received + missing > 0 ? 100.0 * received / (received + missing) : Double.NaN;
	}

	/** A number with so many decimals, "-" for NaN. */
	static String number(double value, int decimals) {
		return Double.isNaN(value) ? "-" : String.format(Locale.ROOT, "%." + decimals + "f", value);
	}

	/** Bytes as the app shows them: 512 B, 2.9 KB, 1.4 MB, 14.84 GB. */
	static String bytes(long n) {
		double d = n;
		if (n < 1024) {
			return n + " B";
		}
		if (d < 1024 * 1024) {
			return String.format(Locale.ROOT, "%.1f KB", d / 1024);
		}
		if (d < 1024.0 * 1024 * 1024) {
			return String.format(Locale.ROOT, "%.1f MB", d / 1024 / 1024);
		}
		return String.format(Locale.ROOT, "%.2f GB", d / 1024 / 1024 / 1024);
	}

	/**
	 * The Bluetooth module as a device's figures show it (bindings/CAPTURE.md, What each device
	 * shows): the library's label for the text the module gave ({@code bluetoothModuleLabel}, C ABI
	 * 48), or "not reported" for a module that gave none.
	 */
	static String bluetoothModuleShown(String label) {
		return label == null ? "not reported" : label;
	}

	/**
	 * What the event log says of the module once read: its label, then the module's own text in
	 * brackets, left out where the module gave none or the label is that text.
	 */
	static String bluetoothModuleLogLine(String label, String text) {
		String own = text == null ? "" : text.trim();
		return label == null || own.isEmpty() || own.equals(label) ? "Bluetooth module: " + bluetoothModuleShown(label)
				: "Bluetooth module: " + label + " (" + own + ")";
	}

	/**
	 * The platform that wrote a name record, as the names view shows it ({@code getNamesPlatform}, C
	 * ABI 47): "Shimmer3", "Shimmer3R", "Shimmer4 SDK" or "unknown"; null before a record is read.
	 */
	static String namePlatformName(NamePlatform platform) {
		if (platform == null) {
			return null;
		}
		switch (platform) {
		case SHIMMER3:
			return "Shimmer3";
		case SHIMMER3R:
			return "Shimmer3R";
		case SHIMMER4_SDK:
			return "Shimmer4 SDK";
		default:
			return "unknown";
		}
	}

	/**
	 * A module image once chosen: its name, its size and its CRC-32 in eight hex digits
	 * ({@code If820Update.crc32}, C ABI 47), to check against the CRC the image's source gives.
	 */
	static String moduleImageLine(String name, long size, long crc32) {
		return name + ", " + bytes(size) + ", CRC-32 " + String.format(Locale.ROOT, "%08x", crc32 & 0xFFFFFFFFL);
	}

	/**
	 * Why a module may not be updated, as the app shows it: the library's words
	 * ({@code getIf820Unsupported}), ending ": update the firmware first" where a firmware update
	 * would allow it ({@code getIf820UnsupportedReason}, C ABI 47: not LogAndStream, or too old).
	 */
	static String moduleRefusalLine(String why, If820Unsupported reason) {
		boolean mended = reason == If820Unsupported.NOT_LOGANDSTREAM || reason == If820Unsupported.FIRMWARE_TOO_OLD;
		return mended ? why + ": update the firmware first" : why;
	}

	/**
	 * A factory test's result in a few words, from FACTORY_TEST_RESULT's values: the suite, then PASS,
	 * FAIL and its mask, or how it ended.
	 */
	static String factoryTestSummary(double[] values) {
		int outcome = (int) values[1];
		int suite = (int) values[2];
		int verdict = (int) values[3];
		long mask = (long) values[4];
		String name = suite >= 0 && suite < FACTORY_TEST_SUITES.length ? FACTORY_TEST_SUITES[suite] : "Suite " + suite;
		switch (outcome) {
		case Event.FACTORY_TEST_COMPLETE:
			if (verdict == Event.FACTORY_TEST_VERDICT_PASS) {
				return name + ": PASS";
			}
			if (verdict == Event.FACTORY_TEST_VERDICT_FAIL) {
				return name + ": FAIL (0x" + Long.toHexString(mask).toUpperCase(Locale.ROOT) + ")";
			}
			return name + ": done, no verdict: the LEDs are checked by eye";
		case Event.FACTORY_TEST_REFUSED:
			return name + ": refused, the sensor is streaming or logging";
		case Event.FACTORY_TEST_UNANSWERED:
			return name + ": not answered";
		case Event.FACTORY_TEST_INCOMPLETE:
			return name + ": the report did not finish";
		default:
			return name + ": the link was lost";
		}
	}

	/** A clock difference: "+1.234 s", or past a minute "-31 d 14:16:14.931". */
	static String difference(double ms) {
		String sign = ms >= 0 ? "+" : "-";
		double a = Math.abs(ms) / 1000;
		if (a < 60) {
			return sign + String.format(Locale.ROOT, "%.3f s", a);
		}
		int d = (int) (a / 86400);
		int h = (int) (a % 86400 / 3600);
		int m = (int) (a % 3600 / 60);
		double s = a % 60;
		return sign + (d > 0 ? d + " d " : "") + h + ":" + String.format(Locale.ROOT, "%02d:%06.3f", m, s);
	}

	/**
	 * The colour a factory test report's line is picked out in: red for FAIL, orange for WARNING,
	 * green for PASS; 0 for none.
	 */
	static int reportMark(String line) {
		if (line.contains("FAIL")) {
			return 0xFFC62828;
		}
		if (line.contains("WARNING")) {
			return 0xFFEF6C00;
		}
		if (line.contains("PASS")) {
			return 0xFF2E7D32;
		}
		return 0;
	}

	/** A sensor's name; its key where bindings/CAPTURE.md gives none. */
	static String sensorName(String key) {
		String name = SENSOR_NAMES.get(key);
		return name == null ? key : name;
	}

	/** A label of the Java driver's, some of which are HTML ("&lt;html&gt;SD Log Recording&lt;br&gt;Only&lt;/html&gt;"), made plain. */
	static String plainLabel(String label) {
		return label.replaceAll("(?i)<br\\s*/?>", " ").replaceAll("<[^>]+>", "").trim();
	}

	/** Where a calibration was read, in words. */
	static String calibrationSource(int source) {
		switch (source) {
		case Calibration.FROM_SD_HEADER:
			return "an SD file's header";
		case Calibration.FROM_CONFIGURATION:
			return "the configuration";
		case Calibration.FROM_DUMP:
			return "the calibration dump";
		default:
			return "nowhere";
		}
	}

	/** How many bytes {@code edited} changes of {@code device}'s. */
	static int changedBytes(byte[] edited, byte[] device) {
		int n = Math.abs(edited.length - device.length);
		for (int i = 0; i < Math.min(edited.length, device.length); i++) {
			if (edited[i] != device[i]) {
				n++;
			}
		}
		return n;
	}
}
