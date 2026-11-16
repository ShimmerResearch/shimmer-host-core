package com.shimmerresearch.logandstream.capture;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.regex.Pattern;

import com.shimmerresearch.logandstream.Channel;

/**
 * The plot's panels, by the start of the library's channel names (the Java driver's), as
 * bindings/CAPTURE.md lists them and every Capture app groups them.
 */
final class Panels {

	/** Every panel, in the order the plot shows them. */
	static final List<String> ALL = Collections.unmodifiableList(Arrays.asList("Low-noise accel", "Wide-range accel",
			"Gyro", "Mag", "Battery", "Pressure", "Temperature", "ADC", "ExG", "GSR", "PPG", "Sound level", "Other"));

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

	/**
	 * The channels of one format grouped into their panels: each panel that has any, in
	 * {@link #ALL}'s order, with the indexes of its channels (into a sample's values) in the
	 * library's order.
	 */
	static Map<String, List<Integer>> group(List<Channel> channels, Channel.Format format) {
		Map<String, List<Integer>> byPanel = new LinkedHashMap<String, List<Integer>>();
		for (String panel : ALL) {
			byPanel.put(panel, new ArrayList<Integer>());
		}
		for (int i = 0; i < channels.size(); i++) {
			Channel c = channels.get(i);
			String panel = of(c.name);
			if (c.format == format && panel != null) {
				byPanel.get(panel).add(i);
			}
		}
		byPanel.values().removeIf(List::isEmpty);
		return byPanel;
	}
}
