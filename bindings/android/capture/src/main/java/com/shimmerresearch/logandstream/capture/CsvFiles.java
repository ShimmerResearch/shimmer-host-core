package com.shimmerresearch.logandstream.capture;

import java.io.File;
import java.io.IOException;
import java.math.BigDecimal;
import java.math.MathContext;
import java.math.RoundingMode;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Date;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import java.util.TimeZone;

import com.shimmerresearch.logandstream.Channel;

/**
 * The app's files as every Capture app names and writes them (bindings/CAPTURE.md, Files): a
 * recording's CSV, as shimmer-capture-web writes it, so that one script reads either's files; and the
 * names of a factory test's report and a clock drift.
 */
final class CsvFiles {

	/** A recording's columns: the raw device timestamp's index (-1 if none), then each column's channel index, name and units. */
	static final class Columns {
		final int ticks;
		final int[] indexes;
		final String[] headers;
		final String[] units;

		Columns(int ticks, int[] indexes, String[] headers, String[] units) {
			this.ticks = ticks;
			this.indexes = indexes;
			this.headers = headers;
			this.units = units;
		}
	}

	private CsvFiles() {
	}

	/**
	 * A value as the CSV writes it, as JavaScript writes a number: the shortest digits that read back
	 * to the same double, plainly from 1e-6 up to 1e21 and with an exponent outside ({@code 1e-7},
	 * {@code 1.5e+21}), a whole number with no decimal point; NaN as {@code NaN}, infinities as
	 * {@code Infinity} and {@code -Infinity}.
	 */
	static String number(double value) {
		if (Double.isNaN(value)) {
			return "NaN";
		}
		if (Double.isInfinite(value)) {
			return value < 0 ? "-Infinity" : "Infinity";
		}
		if (value == Math.rint(value) && Math.abs(value) < 1e15) {
			return Long.toString((long) value);
		}
		// The fewest significant digits that read back to the same double, correctly rounded from the
		// double's exact value: if p digits read back, so do p + 1, so a binary search finds the least.
		BigDecimal exact = new BigDecimal(Math.abs(value));
		int low = 1;
		int high = 17;
		while (low < high) {
			int p = (low + high) / 2;
			if (exact.round(new MathContext(p, RoundingMode.HALF_EVEN)).doubleValue() == Math.abs(value)) {
				high = p;
			} else {
				low = p + 1;
			}
		}
		BigDecimal best = exact.round(new MathContext(low, RoundingMode.HALF_EVEN)).stripTrailingZeros();
		String digits = best.unscaledValue().toString();
		int k = digits.length();
		// n: where the point goes, counted from the first digit.
		int n = k - best.scale();
		String sign = value < 0 ? "-" : "";
		if (k <= n && n <= 21) {
			return sign + digits + zeros(n - k);
		}
		if (0 < n && n <= 21) {
			return sign + digits.substring(0, n) + "." + digits.substring(n);
		}
		if (-6 < n && n <= 0) {
			return sign + "0." + zeros(-n) + digits;
		}
		String point = k > 1 ? "." + digits.substring(1) : "";
		return sign + digits.charAt(0) + point + (n > 0 ? "e+" : "e-") + Math.abs(n - 1);
	}

	/** A file's bytes (java.nio.file.Files is Android 8 on; the app runs from Android 7). */
	static byte[] readAll(File file) throws IOException {
		try (java.io.InputStream in = new java.io.FileInputStream(file)) {
			java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream((int) Math.min(file.length(), 1 << 24));
			byte[] buffer = new byte[64 * 1024];
			for (int n = in.read(buffer); n >= 0; n = in.read(buffer)) {
				out.write(buffer, 0, n);
			}
			return out.toByteArray();
		}
	}

	private static String zeros(int n) {
		StringBuilder s = new StringBuilder();
		for (int i = 0; i < n; i++) {
			s.append('0');
		}
		return s.toString();
	}

	/** A cell as RFC 4180 has it: runs of white space made one space, then quoted, its quotes doubled, if it holds a comma or a quote. */
	static String cell(String text) {
		String one = text.trim().replaceAll("\\s+", " ");
		return one.contains(",") || one.contains("\"") ? "\"" + one.replace("\"", "\"\"") + "\"" : one;
	}

	/**
	 * {@code Shimmer3R_2F31_20261103_142501.csv}: the platform, the MAC's last four hex digits in upper
	 * case ({@code 0000} for none), and when the recording started, in this host's local time.
	 */
	static String recordingFileName(String platform, String macAddress, long startedMs, TimeZone zone) {
		String hex = macAddress == null ? "" : macAddress.replaceAll("[^0-9A-Fa-f]", "").toUpperCase(Locale.ROOT);
		SimpleDateFormat at = new SimpleDateFormat("yyyyMMdd_HHmmss", Locale.ROOT);
		at.setTimeZone(zone);
		return platform + "_" + (hex.isEmpty() ? "0000" : hex.substring(Math.max(0, hex.length() - 4))) + "_"
				+ at.format(new Date(startedMs)) + ".csv";
	}

	/**
	 * {@code <prefix>-<device>-<yyyy-mm-ddThh-mm-ss>.<extension>}, for a factory test's report or a
	 * clock drift: anything in the device's name but letters, digits, {@code -} and {@code _} made
	 * {@code _}; the time in UTC.
	 */
	static String deviceFileName(String prefix, String device, long atMs, String extension) {
		StringBuilder safe = new StringBuilder();
		for (char c : device.toCharArray()) {
			safe.append(c < 128 && (Character.isLetterOrDigit(c) || c == '-' || c == '_') ? c : '_');
		}
		SimpleDateFormat at = new SimpleDateFormat("yyyy-MM-dd'T'HH-mm-ss", Locale.ROOT);
		at.setTimeZone(TimeZone.getTimeZone("UTC"));
		return prefix + "-" + safe + "-" + at.format(new Date(atMs)) + "." + extension;
	}

	/** The columns: the raw device timestamp leads as TIMESTAMP, then every other channel once per format, in the library's order. */
	static Columns columns(List<Channel> channels) {
		int ticks = -1;
		for (int i = 0; i < channels.size(); i++) {
			if (channels.get(i).name.equals("Timestamp") && channels.get(i).format == Channel.Format.RAW) {
				ticks = i;
				break;
			}
		}
		Set<String> seen = new HashSet<String>();
		List<Integer> indexes = new ArrayList<Integer>();
		List<String> headers = new ArrayList<String>();
		List<String> units = new ArrayList<String>();
		for (int i = 0; i < channels.size(); i++) {
			if (i == ticks) {
				continue;
			}
			Channel c = channels.get(i);
			String header = c.name + (c.format == Channel.Format.CALIBRATED ? "_CAL" : "_RAW");
			if (seen.add(header)) {
				indexes.add(i);
				headers.add(header);
				units.add(c.units);
			}
		}
		int[] at = new int[indexes.size()];
		for (int i = 0; i < at.length; i++) {
			at[i] = indexes.get(i);
		}
		return new Columns(ticks, at, headers.toArray(new String[0]), units.toArray(new String[0]));
	}

	/**
	 * Whether a file is shimmer-capture-web's: names led by HostTime_ms and TIMESTAMP, then each
	 * _CAL or _RAW, units led by ms and ticks, then {@code rows} rows of as many cells; CRLF throughout.
	 */
	static boolean isWhole(File file, int rows) {
		String text;
		try {
			text = new String(readAll(file), StandardCharsets.UTF_8);
		} catch (IOException e) {
			return false;
		}
		if (rows <= 0 || !text.endsWith("\r\n") || text.replace("\r\n", "").contains("\n")) {
			return false;
		}
		String[] lines = text.split("\r\n", -1);
		if (lines.length != 2 + rows + 1) {
			return false;
		}
		String[] names = lines[0].split(",", -1);
		String[] units = lines[1].split(",", -1);
		if (names.length < 2 || !names[0].equals("HostTime_ms") || !names[1].equals("TIMESTAMP") || units.length != names.length
				|| !units[0].equals("ms") || !units[1].equals("ticks")) {
			return false;
		}
		for (int i = 2; i < names.length; i++) {
			if (!names[i].endsWith("_CAL") && !names[i].endsWith("_RAW")) {
				return false;
			}
		}
		for (int r = 2; r < 2 + rows; r++) {
			if (lines[r].split(",", -1).length != names.length) {
				return false;
			}
		}
		return true;
	}
}
