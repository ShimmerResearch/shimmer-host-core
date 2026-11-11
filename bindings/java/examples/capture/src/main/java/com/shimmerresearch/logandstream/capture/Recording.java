package com.shimmerresearch.logandstream.capture;

import java.io.BufferedWriter;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.OutputStreamWriter;
import java.io.Writer;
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
 * One recording of one device's stream, as bindings/CAPTURE.md ("Files") has every Capture app
 * write it, so that one script reads any app's files: a CSV file named for the platform, the MAC
 * and the local start time; a row of names ({@code HostTime_ms}, {@code TIMESTAMP}, then every
 * channel the library decodes, in its order, as {@code <channel>_CAL} or {@code <channel>_RAW}); a
 * row of units; then a row per sample. RFC 4180 cells, CRLF line ends. Written as it records, and
 * on disk a second at a time.
 */
final class Recording implements AutoCloseable {

	private static final String CRLF = "\r\n";
	private static final long FLUSH_MS = 1000;

	/** A recording's columns after HostTime_ms: where the raw Timestamp is, and every other channel once per format. */
	static final class Columns {
		/** The raw {@code Timestamp}'s index, written as TIMESTAMP; -1 if there is none. */
		final int ticks;
		final List<Integer> indexes = new ArrayList<Integer>();
		final List<String> names = new ArrayList<String>();
		final List<String> units = new ArrayList<String>();

		Columns(List<Channel> channels) {
			int t = -1;
			for (int i = 0; i < channels.size(); i++) {
				if (channels.get(i).name.equals("Timestamp") && channels.get(i).format == Channel.Format.RAW) {
					t = i;
					break;
				}
			}
			ticks = t;
			Set<String> seen = new HashSet<String>();
			for (int i = 0; i < channels.size(); i++) {
				Channel c = channels.get(i);
				String name = c.name + (c.format == Channel.Format.CALIBRATED ? "_CAL" : "_RAW");
				if (i != ticks && seen.add(name)) {
					indexes.add(i);
					names.add(name);
					units.add(c.units);
				}
			}
		}
	}

	final File file;
	private final Writer out;
	private final Columns columns;
	private long rows;
	private long flushedAt;

	/** Creates the file in {@code folder} and writes its two header rows. */
	Recording(File folder, String platform, String macAddress, List<Channel> channels, long startedMs, long nowMs)
			throws IOException {
		if (!folder.isDirectory() && !folder.mkdirs()) {
			throw new IOException("cannot make " + folder);
		}
		file = new File(folder, fileName(platform, macAddress, startedMs, TimeZone.getDefault()));
		columns = new Columns(channels);
		out = new BufferedWriter(new OutputStreamWriter(new FileOutputStream(file), StandardCharsets.UTF_8));
		List<String> names = new ArrayList<String>();
		names.add("HostTime_ms");
		names.add("TIMESTAMP");
		names.addAll(columns.names);
		List<String> units = new ArrayList<String>();
		units.add("ms");
		units.add("ticks");
		units.addAll(columns.units);
		writeRow(names);
		writeRow(units);
		out.flush();
		flushedAt = nowMs;
	}

	/** One sample: when this host received it (ms since the Unix epoch, written whole), then its values. */
	void append(double[] values, double hostMs, long nowMs) throws IOException {
		StringBuilder row = new StringBuilder();
		row.append(number(Math.floor(hostMs + 0.5))).append(',');
		if (columns.ticks >= 0) {
			row.append(number(values[columns.ticks]));
		}
		for (int i : columns.indexes) {
			row.append(',').append(number(values[i]));
		}
		out.write(row.append(CRLF).toString());
		rows++;
		if (nowMs - flushedAt >= FLUSH_MS) {
			out.flush();
			flushedAt = nowMs;
		}
	}

	long rows() {
		return rows;
	}

	@Override
	public void close() throws IOException {
		out.close();
	}

	private void writeRow(List<String> cells) throws IOException {
		StringBuilder row = new StringBuilder();
		for (int i = 0; i < cells.size(); i++) {
			row.append(i == 0 ? "" : ",").append(cell(cells.get(i)));
		}
		out.write(row.append(CRLF).toString());
	}

	/**
	 * Why a recording's file is not whole, or null if it is: names led by HostTime_ms and TIMESTAMP,
	 * each other a channel's _CAL or _RAW, units led by ms and ticks, then {@code rows} rows of as
	 * many cells, every line ended CRLF.
	 */
	static String problem(File file, long rows) {
		String text;
		try {
			text = new String(java.nio.file.Files.readAllBytes(file.toPath()), StandardCharsets.UTF_8);
		} catch (IOException e) {
			return "cannot be read back";
		}
		if (!text.endsWith(CRLF)) {
			return "its last line does not end CRLF";
		}
		String[] lines = text.split(CRLF, -1);
		if (rows <= 0 || lines.length != 2 + rows + 1) {
			return (lines.length - 3) + " rows where " + rows + " were recorded";
		}
		String[] names = lines[0].split(",", -1);
		String[] units = lines[1].split(",", -1);
		if (names.length < 2 || !names[0].equals("HostTime_ms") || !names[1].equals("TIMESTAMP") || units.length != names.length
				|| !units[0].equals("ms") || !units[1].equals("ticks")) {
			return "its header rows are not HostTime_ms, TIMESTAMP and ms, ticks";
		}
		for (int i = 2; i < names.length; i++) {
			if (!names[i].endsWith("_CAL") && !names[i].endsWith("_RAW")) {
				return "a column is neither _CAL nor _RAW: " + names[i];
			}
		}
		for (int i = 2; i < 2 + rows; i++) {
			if (lines[i].split(",", -1).length != names.length) {
				return "row " + (i - 1) + " has another number of cells";
			}
		}
		return null;
	}

	/**
	 * {@code Shimmer3R_2F31_20261103_142501.csv}: the platform, the MAC's last four hex digits in
	 * upper case ({@code 0000} for none), and when the recording started, in local time.
	 */
	static String fileName(String platform, String macAddress, long startedMs, TimeZone zone) {
		String hex = (macAddress == null ? "" : macAddress).replaceAll("[^0-9A-Fa-f]", "").toUpperCase(Locale.ROOT);
		SimpleDateFormat stamp = new SimpleDateFormat("yyyyMMdd_HHmmss", Locale.ROOT);
		stamp.setTimeZone(zone);
		return platform + "_" + (hex.isEmpty() ? "0000" : hex.substring(Math.max(0, hex.length() - 4))) + "_"
				+ stamp.format(new Date(startedMs)) + ".csv";
	}

	/**
	 * A value as the recording writes it, as JavaScript writes a number: the shortest digits that
	 * read back to the same double, plainly from 1e-7 up to 1e21 and with an exponent outside
	 * ({@code 1.5e-7}, {@code 1.5e+21}), a whole number with no decimal point; NaN as {@code NaN},
	 * infinities as {@code Infinity} and {@code -Infinity}. Java's own Double.toString is not always
	 * the shortest before Java 19, so the digits are found here.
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
		double magnitude = Math.abs(value);
		BigDecimal exact = new BigDecimal(magnitude);
		BigDecimal shortest = exact;
		for (int precision = 1; precision <= 17; precision++) {
			BigDecimal rounded = exact.round(new MathContext(precision, RoundingMode.HALF_EVEN));
			if (rounded.doubleValue() == magnitude) {
				shortest = rounded;
				break;
			}
		}
		shortest = shortest.stripTrailingZeros();
		String digits = shortest.unscaledValue().toString();
		int k = digits.length();
		// n: where the point goes, counted from the first digit.
		int n = k - shortest.scale();
		String sign = value < 0 ? "-" : "";
		if (k <= n && n <= 21) {
			return sign + digits + repeat('0', n - k);
		}
		if (0 < n && n <= 21) {
			return sign + digits.substring(0, n) + "." + digits.substring(n);
		}
		if (-6 < n && n <= 0) {
			return sign + "0." + repeat('0', -n) + digits;
		}
		String point = k > 1 ? "." + digits.substring(1) : "";
		return sign + digits.charAt(0) + point + (n > 0 ? "e+" : "e-") + Math.abs(n - 1);
	}

	/** A cell as RFC 4180 has it: runs of white space made one space, then quoted, its quotes doubled, if it holds a comma or a quote. */
	static String cell(String text) {
		String one = text.trim().replaceAll("\\s+", " ");
		return one.contains(",") || one.contains("\"") ? "\"" + one.replace("\"", "\"\"") + "\"" : one;
	}

	private static String repeat(char c, int times) {
		StringBuilder b = new StringBuilder();
		for (int i = 0; i < times; i++) {
			b.append(c);
		}
		return b.toString();
	}
}
