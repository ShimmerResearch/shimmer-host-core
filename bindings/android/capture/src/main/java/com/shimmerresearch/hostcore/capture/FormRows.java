package com.shimmerresearch.hostcore.capture;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import java.util.function.Function;

import com.shimmerresearch.hostcore.Setting;
import com.shimmerresearch.hostcore.logandstream.Configuration;

/**
 * The configuration editor's rows beside the sensors and settings it can change (bindings/CAPTURE.md,
 * "The configuration"), with no window: the sensors the board does not carry, held with the library's
 * reason (sensorUnavailable); the settings the library holds back, with why (settingGate); and each
 * enabled sensor's own rate against the sampling rate (rateRows). The same class is in the Swing app
 * and the Android app.
 */
final class FormRows {

	/** The sensors of bindings/CAPTURE.md's table, in its order: those a board does not carry are shown held. */
	static final List<String> SENSORS = Collections.unmodifiableList(Arrays.asList("accel_ln", "gyro", "mag", "accel_wr",
			"alt_accel", "alt_mag", "pressure", "battery", "ext_exp_adc_a7", "ext_exp_adc_a6", "ext_exp_adc_a15", "int_exp_adc_a1",
			"int_exp_adc_a12", "int_exp_adc_a13", "int_exp_adc_a14", "gsr", "ppg", "ecg", "emg", "exg_test", "exg_respiration",
			"exg_three_unipolar", "exg_custom", "bridge_amp", "resistance_amp", "skin_temperature_probe"));

	/** The settings a form shows held when the library says why, with the names they would have: the event channel's, audio's and the TCXO. */
	static final String[][] GATED = { { "button_mode", "Button mode" }, { "log_triggers", "What else starts logging" },
			{ "ttl_input", "Record TTL input" }, { "audio_mode", "Audio recording" }, { "sound_level", "Sound level" },
			{ "tcxo", "TCXO" } };

	/** A row held back: what (a sensor's or setting's name, its key in {@code key}) and why. */
	static final class Held {
		final String key;
		final String name;
		final String why;

		Held(String key, String name, String why) {
			this.key = key;
			this.name = name;
			this.why = why;
		}

		@Override
		public String toString() {
			return why == null ? name : name + ": " + why;
		}
	}

	private FormRows() {
	}

	/**
	 * The sensors of the table the device does not offer, with the library's reason (null where it
	 * gives none); the ExG ones left to the ExG card where it shows ({@code exgCard}), which names a
	 * mode the library holds itself.
	 */
	static List<Held> heldSensors(Configuration c, boolean exgCard, Function<String, String> names) {
		Set<String> have = new HashSet<String>(c.getSensors());
		List<Held> out = new ArrayList<Held>();
		for (String key : SENSORS) {
			if (have.contains(key) || (exgCard && ExgCard.isExgSensor(key))) {
				continue;
			}
			out.add(new Held(key, names.apply(key), c.sensorUnavailable(key)));
		}
		return out;
	}

	/** The settings the library holds back, and why: those it does not list where it says why. */
	static List<Held> heldSettings(Configuration c) {
		Set<String> offered = new HashSet<String>();
		for (Setting s : c.getSettings()) {
			offered.add(s.key);
		}
		List<Held> out = new ArrayList<Held>();
		for (String[] g : GATED) {
			if (offered.contains(g[0])) {
				continue;
			}
			String why = c.settingGate(g[0]);
			if (why != null) {
				out.add(new Held(g[0], g[1], why));
			}
		}
		return out;
	}

	/** Each enabled sensor's own rate against the sampling rate, as the library gives them: "Gyroscope: 51.2 Hz, keeps up with the 51.2 Hz stream". */
	static List<String> rates(Configuration c, Function<String, String> names) {
		String hz = number(c.getSamplingRate());
		List<String> out = new ArrayList<String>();
		for (Configuration.RateRow r : c.getRateRows()) {
			out.add(names.apply(r.sensor) + ": " + number(r.hz) + " Hz, " + (r.covers ? "keeps up with" : "slower than") + " the " + hz
					+ " Hz stream");
		}
		return out;
	}

	/** A rate as it is, to three decimals at most: 51.2, 1000, 8.533. */
	static String number(double v) {
		String s = String.format(Locale.ROOT, "%.3f", v);
		s = s.replaceAll("0+$", "");
		return s.endsWith(".") ? s.substring(0, s.length() - 1) : s;
	}
}
