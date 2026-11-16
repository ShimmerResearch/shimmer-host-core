package com.shimmerresearch.logandstream.capture;

import java.util.regex.Pattern;

/**
 * The plot's panels, by the start of the library's channel names (the Java driver's), as
 * bindings/CAPTURE.md lists them and every Capture app groups them.
 */
final class Panels {

	/** The panels, in the order the menu lists them. */
	static final String[] ALL = { "Low-noise accel", "Wide-range accel", "Gyro", "Mag", "Battery", "Pressure",
			"Temperature", "ADC", "ExG", "GSR", "PPG", "Sound level", "Other" };

	private static final Pattern ADC = Pattern.compile("(Int|Ext)_Exp_A\\d+");
	private static final Pattern EXG = Pattern.compile("(ExG[12]_CH|Test_CHIP[12]_CH|ECG_|EMG_).*");
	private static final Pattern EXG_STATUS = Pattern.compile(".*_Status\\d");
	private static final Pattern PPG = Pattern.compile("PPG\\d?_A\\d+");

	private Panels() {
	}

	/**
	 * The panel a channel is drawn in; null for the timestamps and the reception figures, which are
	 * not signals.
	 */
	static String of(String name) {
		if (name.contains("Timestamp") || name.startsWith("Packet_Reception_Rate")) {
			return null;
		}
		if (name.startsWith("Accel_LN_")) {
			return "Low-noise accel";
		}
		if (name.startsWith("Accel_WR_")) {
			return "Wide-range accel";
		}
		if (name.startsWith("Gyro_")) {
			return "Gyro";
		}
		if (name.startsWith("Mag_")) {
			return "Mag";
		}
		if (name.equals("Battery")) {
			return "Battery";
		}
		if (name.startsWith("Pressure_")) {
			return "Pressure";
		}
		if (name.startsWith("Temperature_") || name.equals("Skin_Temperature")) {
			return "Temperature";
		}
		if (ADC.matcher(name).matches()) {
			return "ADC";
		}
		// The ExG status bytes are register readbacks, not signals: they go to Other.
		if (EXG.matcher(name).matches() && !EXG_STATUS.matcher(name).matches()) {
			return "ExG";
		}
		if (name.startsWith("GSR_")) {
			return "GSR";
		}
		if (PPG.matcher(name).matches()) {
			return "PPG";
		}
		// A panel of its own: a few dB of change would be lost on an axis shared with the battery's percentage.
		if (name.equals("Sound_Level")) {
			return "Sound level";
		}
		return "Other";
	}
}
