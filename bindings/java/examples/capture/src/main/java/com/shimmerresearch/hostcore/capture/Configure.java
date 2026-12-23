package com.shimmerresearch.hostcore.capture;

import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;

import com.shimmerresearch.hostcore.logandstream.Calibration;
import com.shimmerresearch.hostcore.logandstream.Configuration;

/**
 * The configuration editor's and the calibration view's words beside the library's own settings
 * and calibrations, the same in every app (bindings/CAPTURE.md, "The configuration"): the sensors'
 * names, the Java driver's labels made plain, each calibrated sensor's range setting, where a
 * calibration was read, how many bytes an edit changes, and a docked unit's card calibration file
 * given to the edit.
 */
final class Configure {

	/** The sensors' names, as bindings/CAPTURE.md gives them. */
	static final Map<String, String> SENSOR_NAMES;

	/** The configuration's range setting for each calibrated sensor, to mark the range in use. */
	static final Map<String, String> RANGE_SETTINGS;

	static {
		Map<String, String> n = new HashMap<String, String>();
		String[] pairs = { "accel_ln", "Low-noise accelerometer", "gyro", "Gyroscope", "mag", "Magnetometer", "accel_wr",
				"Wide-range accelerometer", "alt_accel", "High-g accelerometer", "alt_mag", "Second magnetometer", "pressure",
				"Pressure and temperature", "battery", "Battery voltage", "ext_exp_adc_a7", "External ADC A7", "ext_exp_adc_a6",
				"External ADC A6", "ext_exp_adc_a15", "External ADC A15", "int_exp_adc_a1", "Internal ADC A1", "int_exp_adc_a12",
				"Internal ADC A12", "int_exp_adc_a13", "Internal ADC A13", "int_exp_adc_a14", "Internal ADC A14", "gsr", "GSR",
				"ppg", "PPG", "ecg", "ECG", "emg", "EMG", "exg_test", "ExG test signal", "exg_respiration", "Respiration",
				"exg_three_unipolar", "ExG three unipolar inputs", "exg_custom", "ExG custom", "bridge_amp", "Bridge amplifier",
				"resistance_amp", "Resistance amplifier", "skin_temperature_probe", "Skin temperature probe" };
		for (int i = 0; i < pairs.length; i += 2) {
			n.put(pairs[i], pairs[i + 1]);
		}
		SENSOR_NAMES = Collections.unmodifiableMap(n);
		Map<String, String> r = new HashMap<String, String>();
		r.put("accel_ln", "accel_ln_range");
		r.put("gyro", "gyro_range");
		r.put("accel_wr", "wr_accel_range");
		r.put("mag", "mag_range");
		r.put("alt_accel", "alt_accel_range");
		r.put("alt_mag", "alt_mag_range");
		RANGE_SETTINGS = Collections.unmodifiableMap(r);
	}

	private Configure() {
	}

	/** A sensor's name; its key where the spec gives none. */
	static String sensorName(String key) {
		String name = SENSOR_NAMES.get(key);
		return name == null ? key : name;
	}

	/** A label of the Java driver's, some of which are HTML ("&lt;html&gt;SD Log Recording&lt;br&gt;Only&lt;/html&gt;"), made plain. */
	static String plainLabel(String label) {
		return label.replaceAll("(?i)<br\\s*/?>", " ").replaceAll("<[^>]+>", "").trim();
	}

	/** Where a calibration was read, in words. */
	static String sourceText(int source) {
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

	/**
	 * The name of the calibration file the firmware keeps on a unit's card, in its {@code Calibration}
	 * folder: {@code calib_} and the last four hex digits of the unit's MAC; null for no MAC.
	 */
	static String calibrationFileName(String mac) {
		String hex = mac == null ? "" : mac.replaceAll("[^0-9A-Fa-f]", "");
		return hex.length() < 4 ? null : "calib_" + hex.substring(hex.length() - 4).toUpperCase(Locale.ROOT);
	}

	/**
	 * The card's calibration file given to a docked unit's configuration (C ABI 49), so a range change
	 * writes the unit's own calibration for the new range; how many records it took. What to log goes
	 * to {@code log}: a warning first where the file's name is not this unit's ({@code calib_} and its
	 * MAC's last four hex digits; none checked for a null MAC), then how many records it took. The
	 * file is taken whatever its name.
	 */
	static int giveCalibrationFile(Configuration c, String name, byte[] bytes, String mac, List<String> log) {
		String own = calibrationFileName(mac);
		if (own != null && !own.equalsIgnoreCase(name)) {
			log.add("WARN " + name + " is not named for this unit (" + own + ")");
		}
		int taken = c.applyCalibrationDump(bytes);
		log.add(taken > 0 ? "Calibration file " + name + ": " + taken + " records taken"
				: "Calibration file " + name + " is not this device's calibration dump: nothing taken");
		return taken;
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
