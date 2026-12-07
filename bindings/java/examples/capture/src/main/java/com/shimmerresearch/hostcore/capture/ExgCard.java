package com.shimmerresearch.hostcore.capture;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.function.Function;

import com.shimmerresearch.hostcore.Configuration;
import com.shimmerresearch.hostcore.DeviceIdentity;

/**
 * What the ExG card shows and does (bindings/CAPTURE.md, "The ExG card"), with no window: which modes
 * it offers, what the chips hold, which ExG settings are up front and which under Advanced, and the
 * two chips' register banks as hex, read and edited. Every value is the library's, from the same
 * {@link Configuration} as the rest of the editor. The same class is in the Swing app and the Android
 * app.
 */
final class ExgCard {

	/**
	 * The ExG modes a unit holds but the card does not offer to pick: they show only while held. Custom alone: three
	 * unipolar inputs are offered, as Consensys's ECG/EMG tile offers them.
	 */
	static final List<String> HELD_ONLY = Collections.unmodifiableList(Arrays.asList("exg_custom"));

	/** The ExG settings the card shows up front; the rest are under Advanced. */
	static final List<String> FRONT = Collections.unmodifiableList(Arrays.asList("exg_gain", "exg_resolution"));

	/** What a bank must be, said when one is refused. */
	static final String BANK_FORM = "10 bytes of hex, such as 02 a0 10 40 40 2d 00 00 02 03";

	/** One choice of the card's mode: Off ({@code at} -1) or the board's mode {@code at}. */
	static final class Choice {
		/** The index in {@link Configuration#getExgModes()}, or -1 for Off. */
		final int at;
		/** The mode's sensor key; "" for Off. */
		final String sensor;
		final String label;
		/** Whether it is the mode the chips are in. */
		final boolean chosen;

		Choice(int at, String sensor, String label, boolean chosen) {
			this.at = at;
			this.sensor = sensor;
			this.label = label;
			this.chosen = chosen;
		}

		@Override
		public String toString() {
			return label;
		}
	}

	private ExgCard() {
	}

	/** Whether the configuration's board has ExG, so the card shows in place of the ExG sensors. */
	static boolean shown(Configuration c) {
		return !c.getExgModes().isEmpty();
	}

	/** Whether a sensor is one of the ExG modes' (ECG, EMG, the test signal, respiration, ...). */
	static boolean isExgSensor(String key) {
		return key.equals("ecg") || key.equals("emg") || key.startsWith("exg_");
	}

	/** Whether a setting is the card's, so the settings list leaves it out: an ExG setting where the card shows. */
	static boolean onCard(boolean shown, String settingKey) {
		return shown && settingKey.startsWith("exg_");
	}

	/** Off, then the board's modes in the library's order; custom only while held. */
	static List<Choice> choices(Configuration c) {
		List<Configuration.ExgMode> modes = c.getExgModes();
		int current = c.getExgMode();
		List<Choice> out = new ArrayList<Choice>();
		out.add(new Choice(-1, "", "Off", current < 0));
		for (int i = 0; i < modes.size(); i++) {
			Configuration.ExgMode m = modes.get(i);
			if (HELD_ONLY.contains(m.sensor) && i != current) {
				continue;
			}
			out.add(new Choice(i, m.sensor, m.label, i == current));
		}
		return out;
	}

	/** The sensor of the mode the chips hold; "" for Off. */
	static String holdsSensor(Configuration c) {
		int current = c.getExgMode();
		return current < 0 ? "" : c.getExgModes().get(current).sensor;
	}

	/**
	 * What the chips hold, and each ExG mode the library holds back on this board with its reason
	 * (respiration on a board without its circuit): "The chips hold: ECG."
	 */
	static String holds(Configuration c, Function<String, String> names) {
		List<Configuration.ExgMode> modes = c.getExgModes();
		int current = c.getExgMode();
		StringBuilder s = new StringBuilder("The chips hold: ").append(current < 0 ? "Off" : modes.get(current).label).append('.');
		for (String key : c.getSensors()) {
			if (!isExgSensor(key) || isMode(modes, key)) {
				continue;
			}
			String why = c.sensorUnavailable(key);
			if (why != null) {
				s.append(' ').append(names.apply(key)).append(": ").append(why);
			}
		}
		return s.toString();
	}

	private static boolean isMode(List<Configuration.ExgMode> modes, String key) {
		for (Configuration.ExgMode m : modes) {
			if (m.sensor.equals(key)) {
				return true;
			}
		}
		return false;
	}

	/** The gain and the resolution, as the library lists them, in that order. */
	static List<Configuration.Setting> front(Configuration c) {
		List<Configuration.Setting> out = new ArrayList<Configuration.Setting>();
		List<Configuration.Setting> all = c.getSettings();
		for (String key : FRONT) {
			for (Configuration.Setting s : all) {
				if (s.key.equals(key)) {
					out.add(s);
				}
			}
		}
		return out;
	}

	/** The rest of the library's ExG settings, in its order: under Advanced. */
	static List<Configuration.Setting> advanced(Configuration c) {
		List<Configuration.Setting> out = new ArrayList<Configuration.Setting>();
		for (Configuration.Setting s : c.getSettings()) {
			if (s.key.startsWith("exg_") && !FRONT.contains(s.key)) {
				out.add(s);
			}
		}
		return out;
	}

	/** Chip {@code chip}'s (0 or 1) 10 register bytes, configuration bytes 10-19 or 20-29, as hex. */
	static String bankHex(byte[] bytes, int chip) {
		StringBuilder s = new StringBuilder();
		for (int i = 10 + chip * 10; i < 20 + chip * 10 && i < bytes.length; i++) {
			if (s.length() > 0) {
				s.append(' ');
			}
			s.append(String.format("%02x", bytes[i] & 0xFF));
		}
		return s.toString();
	}

	/**
	 * A bank typed as hex: 10 bytes, separated by anything that is not hex, each with or without 0x.
	 *
	 * @throws IllegalArgumentException with {@link #BANK_FORM}, for anything else
	 */
	static byte[] parseBank(String text) {
		String plain = text.replaceAll("(?i)0x", " ").replaceAll("(?i)[^0-9a-f]", " ").trim();
		String[] hex = plain.isEmpty() ? new String[0] : plain.split("\\s+");
		if (hex.length != 10) {
			throw new IllegalArgumentException(BANK_FORM);
		}
		byte[] bank = new byte[10];
		for (int i = 0; i < hex.length; i++) {
			if (hex[i].length() > 2) {
				throw new IllegalArgumentException(BANK_FORM);
			}
			bank[i] = (byte) Integer.parseInt(hex[i], 16);
		}
		return bank;
	}

	/**
	 * The configuration taken again from its own bytes with chip {@code chip}'s bank replaced by
	 * {@code text}: a new {@link Configuration}, made by {@code taken} (see {@link #taker}), so that the
	 * card and the sensors show what the banks now hold. {@code c} is left as it was; the caller closes
	 * the one it no longer uses.
	 *
	 * @throws IllegalArgumentException for a bank that is not 10 bytes of hex, which changes nothing
	 */
	static Configuration withBank(Configuration c, int chip, String text, Function<byte[], Configuration> taken) {
		byte[] bank = parseBank(text);
		byte[] bytes = c.getBytes();
		if (bytes.length < 30) {
			throw new IllegalArgumentException("the configuration is too short to hold the ExG registers");
		}
		System.arraycopy(bank, 0, bytes, 10 + chip * 10, 10);
		return taken.apply(bytes);
	}

	/**
	 * Configuration bytes taken as the device {@code id}'s, as the library's edit of its own takes them:
	 * the event channel and audio said again where the device has them ({@code eventChannel},
	 * {@code audio}), which bring their settings in.
	 */
	static Function<byte[], Configuration> taker(DeviceIdentity id, Boolean eventChannel, Boolean audio) {
		return bytes -> {
			if (id == null) {
				throw new IllegalArgumentException("the device's identity is not read yet");
			}
			return taken(bytes, id.hardwareVersion, id.firmwareMajor, id.firmwareMinor, id.firmwareInternal, id.expansionBoardId,
					id.expansionBoardRevision, id.expansionBoardSpecial, eventChannel, audio);
		};
	}

	/** Configuration bytes taken for this hardware, firmware and board, the event channel and audio said where they are TRUE. */
	static Configuration taken(byte[] bytes, int hardware, int major, int minor, int internal, int board, int revision, int special,
			Boolean eventChannel, Boolean audio) {
		Configuration next = new Configuration(bytes, hardware, major, minor, internal, board, revision, special);
		if (Boolean.TRUE.equals(eventChannel)) {
			next.setEventChannel(true);
		}
		if (Boolean.TRUE.equals(audio)) {
			next.setAudio(true);
		}
		return next;
	}

	/** A setting's value by its option's label, or the number where it is not among them. */
	static String shownValue(Configuration c, Configuration.Setting s) {
		if (s.isText) {
			return c.getText(s.key);
		}
		long value = c.get(s.key);
		for (Configuration.SettingOption o : s.options) {
			if (o.value == value) {
				return o.label;
			}
		}
		return Long.toString(value);
	}
}
