package com.shimmerresearch.hostcore.capture;

import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;
import java.util.TimeZone;

import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.logandstream.NamePlatform;

/** Words and numbers as every Capture app shows them, and the names of the app's files. */
final class Text {

	/** The factory test's suites, as the firmware numbers them. */
	static final String[] FACTORY_TEST_SUITES = { "Everything", "LEDs only", "Chips only", "LED operating states" };

	private Text() {
	}

	static String number(double value, int decimals) {
		return Double.isNaN(value) ? "-" : String.format(Locale.ROOT, "%." + decimals + "f", value);
	}

	/** What a probe said of the firmware: yes, no, or not asked yet. */
	static String asked(Boolean answer) {
		return answer == null ? "not asked yet" : answer ? "yes" : "no";
	}

	/** Bytes as the app shows them: 512 B, 2.9 KB, 1.4 MB, 14.84 GB. */
	static String bytes(long n) {
		double d = n;
		if (n < 1024) {
			return n + " B";
		}
		if (d < 1024 * 1024) {
			return number(d / 1024, 1) + " KB";
		}
		if (d < 1024.0 * 1024 * 1024) {
			return number(d / 1024 / 1024, 1) + " MB";
		}
		return number(d / 1024 / 1024 / 1024, 2) + " GB";
	}

	/**
	 * The Bluetooth module as the app shows it: the library's label for the text read
	 * ({@code bluetoothModuleLabel}, C ABI 48), or "not reported" for a module that gave no text.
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
	 * The platform that wrote a name record, as the names view shows it ({@code getNamesPlatform},
	 * C ABI 47): "Shimmer3", "Shimmer3R", "Shimmer4 SDK" or "unknown"; null before a record is read.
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
	 * A factory test's result in a few words, from its FACTORY_TEST_RESULT: the suite, then PASS,
	 * FAIL and its mask, or how it ended.
	 */
	static String factoryTestSummary(Event result) {
		double[] v = result.values;
		int outcome = (int) v[1];
		int suite = (int) v[2];
		int verdict = (int) v[3];
		long mask = (long) v[4];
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

	/** Whether a factory test completed (its TEST END came) and did not fail. */
	static boolean factoryTestPassed(Event result) {
		return (int) result.values[1] == Event.FACTORY_TEST_COMPLETE
				&& (int) result.values[3] != Event.FACTORY_TEST_VERDICT_FAIL;
	}

	/** A clock difference: "+1.234 s", or past a minute "-31 d 14:16:14.931". */
	static String difference(double ms) {
		String sign = ms >= 0 ? "+" : "-";
		double a = Math.abs(ms) / 1000;
		if (a < 60) {
			return sign + number(a, 3) + " s";
		}
		int d = (int) (a / 86400);
		int h = (int) (a % 86400 / 3600);
		int m = (int) (a % 3600 / 60);
		double s = a % 60;
		return sign + (d > 0 ? d + " d " : "") + h + ":" + String.format(Locale.ROOT, "%02d:%06.3f", m, s);
	}

	/** A time in this host's local time, to the millisecond. */
	static String localTime(double ms) {
		return new SimpleDateFormat("yyyy-MM-dd HH:mm:ss.SSS", Locale.ROOT).format(new Date((long) ms));
	}

	/**
	 * {@code <prefix>-<device>-<yyyy-mm-ddThh-mm-ss>.<extension>}, for a factory test's report or a
	 * clock drift: anything in the name but letters, digits, {@code -} and {@code _} made {@code _}; in UTC.
	 */
	static String deviceFileName(String prefix, String device, long atMs, String extension) {
		StringBuilder safe = new StringBuilder();
		for (char c : device.toCharArray()) {
			safe.append(c < 128 && (Character.isLetterOrDigit(c) || c == '-' || c == '_') ? c : '_');
		}
		SimpleDateFormat stamp = new SimpleDateFormat("yyyy-MM-dd'T'HH-mm-ss", Locale.ROOT);
		stamp.setTimeZone(TimeZone.getTimeZone("UTC"));
		return prefix + "-" + safe + "-" + stamp.format(new Date(atMs)) + "." + extension;
	}
}
