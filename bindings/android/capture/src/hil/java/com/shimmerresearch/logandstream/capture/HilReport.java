package com.shimmerresearch.logandstream.capture;

import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Date;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.TimeZone;
import java.util.TreeMap;

/**
 * The results of a run, and its report.json in the Python HIL's format
 * ({@code shimmer-logandstream-hil-report/1}, hil/conftest.py): an item's status is the worst of its
 * runs, fail, then not_covered, then pass. Plain Java, with its own small JSON writer (Android's
 * org.json is a stub in JVM unit tests), so the JVM unit tests check it without a phone.
 */
final class HilReport {

	static final String SCHEMA = "shimmer-logandstream-hil-report/1";
	static final String PASS = "pass";
	static final String NOT_COVERED = "not_covered";
	static final String FAIL = "fail";

	private static int rank(String status) {
		switch (status) {
		case PASS:
			return 0;
		case NOT_COVERED:
			return 1;
		case FAIL:
			return 2;
		default:
			throw new IllegalArgumentException("status is pass, not_covered or fail, not " + status);
		}
	}

	private static final class Result {
		String status = PASS;
		final List<String> notes = new ArrayList<String>();
		int runs;
	}

	/** One unit, as the report lists it. */
	static final class UnitEntry {
		final String name;
		String platform;
		String mac;
		String identity;
		String firmware;

		UnitEntry(String name) {
			this.name = name;
		}
	}

	private final Map<String, Result> mResults = new TreeMap<String, Result>();
	private final Map<String, UnitEntry> mUnits = new LinkedHashMap<String, UnitEntry>();

	/** One run of an item. */
	synchronized void record(String item, String status, String note) {
		rank(status);
		Result r = mResults.get(item);
		if (r == null) {
			r = new Result();
			mResults.put(item, r);
		}
		r.runs++;
		if (rank(status) > rank(r.status)) {
			r.status = status;
		}
		r.notes.add(note);
	}

	synchronized UnitEntry unit(String name) {
		UnitEntry u = mUnits.get(name);
		if (u == null) {
			u = new UnitEntry(name);
			mUnits.put(name, u);
		}
		return u;
	}

	synchronized String status(String item) {
		Result r = mResults.get(item);
		return r == null ? null : r.status;
	}

	synchronized boolean anyFailed() {
		for (Result r : mResults.values()) {
			if (FAIL.equals(r.status)) {
				return true;
			}
		}
		return false;
	}

	/** One line per item: its status and id, as the Python suite prints them. */
	synchronized String summary() {
		StringBuilder b = new StringBuilder();
		for (Map.Entry<String, Result> e : mResults.entrySet()) {
			b.append(String.format(Locale.ROOT, "%-12s %s (%d run(s))%n", e.getValue().status.toUpperCase(Locale.ROOT),
					e.getKey(), e.getValue().runs));
		}
		return b.toString();
	}

	/**
	 * The report as JSON.
	 *
	 * @param os the phone's Android release, as "Android 14". The bench is "unnamed" and the operator
	 *            empty: never the phone's or the user's name (hil/SPEC.md)
	 */
	synchronized String toJson(String commit, String libraryVersion, Integer abi, String os, long createdMs,
			long durationS) {
		Map<String, Object> library = new LinkedHashMap<String, Object>();
		library.put("version", libraryVersion);
		library.put("abi", abi);
		library.put("binding", "android");

		List<Object> units = new ArrayList<Object>();
		for (UnitEntry u : mUnits.values()) {
			Map<String, Object> m = new LinkedHashMap<String, Object>();
			m.put("name", u.name);
			m.put("platform", u.platform);
			m.put("mac", u.mac);
			m.put("radio", "");
			List<Object> transports = new ArrayList<Object>();
			transports.add("ble");
			m.put("transports", transports);
			m.put("identity", u.identity);
			m.put("firmware", u.firmware);
			units.add(m);
		}

		List<Object> results = new ArrayList<Object>();
		for (Map.Entry<String, Result> e : mResults.entrySet()) {
			Map<String, Object> m = new LinkedHashMap<String, Object>();
			m.put("id", e.getKey());
			m.put("status", e.getValue().status);
			m.put("runs", e.getValue().runs);
			String note = String.join("; ", e.getValue().notes);
			m.put("note", note.length() > 2000 ? note.substring(0, 2000) : note);
			results.add(m);
		}

		Map<String, Object> report = new LinkedHashMap<String, Object>();
		report.put("schema", SCHEMA);
		report.put("kind", "automated");
		report.put("binding", "android");
		report.put("subject", "shimmer-logandstream: the Android binding over BLE, in LogAndStream Capture");
		report.put("commit", commit);
		report.put("library", library);
		report.put("os", os);
		report.put("bench", "unnamed");
		report.put("operator", "");
		report.put("created", iso(createdMs));
		report.put("duration_s", durationS);
		report.put("units", units);
		report.put("results", results);
		StringBuilder b = new StringBuilder();
		write(b, report, "");
		return b.append('\n').toString();
	}

	/** UTC, to the second, as the Python suite writes it: 2026-11-06T12:00:00Z. */
	static String iso(long ms) {
		SimpleDateFormat f = new SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ss'Z'", Locale.ROOT);
		f.setTimeZone(TimeZone.getTimeZone("UTC"));
		return f.format(new Date(ms));
	}

	// --- JSON: maps, lists, strings, numbers, booleans and null, indented by two -------------------

	static void write(StringBuilder b, Object value, String indent) {
		if (value == null) {
			b.append("null");
		} else if (value instanceof String) {
			quote(b, (String) value);
		} else if (value instanceof Boolean || value instanceof Integer || value instanceof Long) {
			b.append(value);
		} else if (value instanceof Number) {
			double d = ((Number) value).doubleValue();
			b.append(Double.isNaN(d) || Double.isInfinite(d) ? "null" : String.valueOf(d));
		} else if (value instanceof Map) {
			Map<?, ?> map = (Map<?, ?>) value;
			if (map.isEmpty()) {
				b.append("{}");
				return;
			}
			String inner = indent + "  ";
			b.append("{\n");
			int i = 0;
			for (Map.Entry<?, ?> e : map.entrySet()) {
				b.append(inner);
				quote(b, String.valueOf(e.getKey()));
				b.append(": ");
				write(b, e.getValue(), inner);
				b.append(++i < map.size() ? ",\n" : "\n");
			}
			b.append(indent).append('}');
		} else if (value instanceof List) {
			List<?> list = (List<?>) value;
			if (list.isEmpty()) {
				b.append("[]");
				return;
			}
			String inner = indent + "  ";
			b.append("[\n");
			for (int i = 0; i < list.size(); i++) {
				b.append(inner);
				write(b, list.get(i), inner);
				b.append(i + 1 < list.size() ? ",\n" : "\n");
			}
			b.append(indent).append(']');
		} else {
			throw new IllegalArgumentException("no JSON for " + value.getClass());
		}
	}

	static void quote(StringBuilder b, String s) {
		b.append('"');
		for (int i = 0; i < s.length(); i++) {
			char c = s.charAt(i);
			switch (c) {
			case '"':
				b.append("\\\"");
				break;
			case '\\':
				b.append("\\\\");
				break;
			case '\n':
				b.append("\\n");
				break;
			case '\r':
				b.append("\\r");
				break;
			case '\t':
				b.append("\\t");
				break;
			default:
				if (c < 0x20) {
					b.append(String.format(Locale.ROOT, "\\u%04x", (int) c));
				} else {
					b.append(c);
				}
			}
		}
		b.append('"');
	}
}
