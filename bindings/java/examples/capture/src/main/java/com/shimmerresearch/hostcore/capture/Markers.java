package com.shimmerresearch.hostcore.capture;

import java.io.BufferedWriter;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.OutputStreamWriter;
import java.io.Writer;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.Date;
import java.util.List;
import java.util.Locale;
import java.util.TimeZone;

import com.shimmerresearch.hostcore.logandstream.EventRecord;

/**
 * The event markers a device has sent (bindings/CAPTURE.md, "Event markers and audio recording"): the
 * last {@value #KEEP} records listed, the newest first, each with its sequence number, its time on the
 * device's clock and what it is in the library's words; how many records the link lost, from the gaps
 * in the sequence numbers; and every record since the list was last cleared, for its CSV. Or, in
 * their place, an event file's records, opened from disk, until a live record arrives. Records arrive
 * on the session's thread; the view copies them out.
 */
final class Markers {

	static final int KEEP = 200;
	/** The device's clock ticks this many times a second. */
	static final double TICKS_PER_SECOND = 32768;
	/** A sequence number is 16 bits, and wraps. */
	private static final int SEQUENCES = 0x10000;
	/** A packet's raw Timestamp is the low 24 bits of the device's clock. */
	private static final long TIMESTAMP_MASK = 0xFFFFFF;
	private static final long TIMESTAMP_HALF = 0x800000;

	/** The CSV's row of names, as every Capture app writes it. */
	static final List<String> CSV_NAMES = Collections.unmodifiableList(Arrays.asList("source", "seq", "type", "event",
			"channel", "button", "ttl", "flags", "ticks", "unix_ms", "time_utc", "dropped"));
	/** Where the list's records came from: live from the device, or from an event file. */
	static final String LIVE = "live";
	static final String FILE = "file";

	/** One record, as the view lists it and the CSV writes it: the library's fields and words. */
	static final class Row {
		final int seq;
		/** {@link EventRecord#EDGE} and the others; 0 for one made with only a time and words. */
		final int kind;
		final int flags;
		/** Its time on the device's clock, in ticks. */
		final long ticks;
		/** {@link EventRecord#CHANNEL_BUTTON}, {@link EventRecord#CHANNEL_TTL} or {@link EventRecord#CHANNEL_NONE}. */
		final int channel;
		/** Every input's state after it: {@link EventRecord#INPUT_BUTTON} and {@link EventRecord#INPUT_TTL}. */
		final int state;
		final int dropped;
		/** Its time on the device's clock, in seconds. */
		final double seconds;
		/** What it is, in the library's words. */
		final String text;

		Row(int seq, int kind, int flags, long ticks, int channel, int state, int dropped, String text) {
			this.seq = seq;
			this.kind = kind;
			this.flags = flags;
			this.ticks = ticks;
			this.channel = channel;
			this.state = state;
			this.dropped = dropped;
			this.seconds = ticks / TICKS_PER_SECOND;
			this.text = text == null ? "" : text;
		}

		Row(EventRecord r) {
			this(r.seq, r.kind, r.flags, r.ticks, r.channel, r.state, r.dropped, r.message);
		}

		/** Whether the plot draws it: an edge, or a loss of edges; not the inputs' state, nor a heartbeat. */
		boolean drawn() {
			return kind == EventRecord.EDGE || kind == EventRecord.OVERFLOW;
		}

		@Override
		public String toString() {
			return seq + " " + text;
		}
	}

	/** Every record since the list was last cleared, the oldest first. */
	private final List<Row> all = new ArrayList<Row>();
	private String source = LIVE;
	/** The event file shown, or null for the live records. */
	private String file;
	/** The event file's rtc_offset_ticks; 0 for live records. */
	private long offsetTicks;
	private long lost;
	/** The sequence number the next record has if none is lost; -1 before the first. */
	private int next = -1;
	/** How many times the list has changed, for a view to list it again only then. */
	private long changes;

	/** The link has opted in: the device numbers its records from 0 again. */
	synchronized void optedIn() {
		next = 0;
	}

	/**
	 * A record as it arrived: a gap from the one before is records the link lost. Where the list shows
	 * an event file, it is cleared first and starts afresh.
	 */
	synchronized void add(EventRecord record) {
		add(new Row(record));
	}

	/** A record with only its sequence number, time and words, as the tests make one. */
	synchronized void add(int seq, long ticks, String text) {
		add(new Row(seq, 0, 0, ticks, EventRecord.CHANNEL_NONE, 0, 0, text));
	}

	synchronized void add(Row row) {
		if (file != null) {
			clear();
		}
		if (next >= 0 && row.seq != next) {
			lost += Math.floorMod(row.seq - next, SEQUENCES);
		}
		next = (row.seq + 1) % SEQUENCES;
		all.add(row);
		changes++;
	}

	/**
	 * An event file's records in place of the list: the list then says it shows that file, and its
	 * CSV is the file's. The link's sequence numbers are not the file's: nothing is counted lost.
	 */
	synchronized void showFile(String name, long rtcOffsetTicks, List<Row> rows) {
		clear();
		source = FILE;
		file = name;
		offsetTicks = rtcOffsetTicks;
		all.addAll(rows);
	}

	/** The records listed, the newest first: the last {@value #KEEP}. */
	synchronized List<Row> rows() {
		List<Row> rows = new ArrayList<Row>();
		for (int i = all.size() - 1; i >= 0 && rows.size() < KEEP; i--) {
			rows.add(all.get(i));
		}
		return rows;
	}

	/** How many are listed: at most {@value #KEEP}. */
	synchronized int size() {
		return Math.min(all.size(), KEEP);
	}

	/** Every record since the list was last cleared: what Save as CSV writes. */
	synchronized int count() {
		return all.size();
	}

	/** The event file the list shows, or null where it lists the live records. */
	synchronized String file() {
		return file;
	}

	synchronized long changes() {
		return changes;
	}

	/** The records the link lost, by the gaps in the sequence numbers. */
	synchronized long lost() {
		return lost;
	}

	/** Empties the list, and the count of those lost with it; the next record is a live one. */
	synchronized void clear() {
		all.clear();
		lost = 0;
		source = LIVE;
		file = null;
		offsetTicks = 0;
		changes++;
	}

	// --- Placing a record on the plot ---------------------------------------------------------------

	/**
	 * The ticks from a sample to a record: the low 24 bits of the record's ticks less the sample's raw
	 * Timestamp, as a signed 24-bit difference (-8388608 to 8388607). The records and the packets'
	 * timestamps are the one clock, so this holds across the timestamp's wrap, and for a record that
	 * arrives after packets sampled later than its edge.
	 */
	static long ticksFrom(long timestamp, long ticks) {
		long d = ((ticks & TIMESTAMP_MASK) - (timestamp & TIMESTAMP_MASK)) & TIMESTAMP_MASK;
		return d >= TIMESTAMP_HALF ? d - (TIMESTAMP_MASK + 1) : d;
	}

	/**
	 * Where a record is drawn on the plot's time axis, in seconds: where the latest sample is
	 * ({@code at}), plus the record's distance from it at 32768 ticks a second.
	 *
	 * @param ticks     the record's ticks
	 * @param timestamp the latest sample's raw Timestamp
	 * @param at        where that sample is on the plot, in seconds
	 */
	static double placed(long ticks, long timestamp, double at) {
		return at + ticksFrom(timestamp, ticks) / TICKS_PER_SECOND;
	}

	// --- The CSV -----------------------------------------------------------------------------------

	/** A record's time in ms since the Unix epoch: its ticks plus the event file's offset (0 live), over 32.768. */
	static double unixMs(long ticks, long offsetTicks) {
		return (ticks + offsetTicks) / 32.768;
	}

	/** {@link #unixMs} with three decimals, as the CSV writes it: 1794821400125.031. */
	static String unixMsText(double unixMs) {
		return String.format(Locale.ROOT, "%.3f", unixMs);
	}

	/** {@link #unixMs} in UTC, ISO 8601 with milliseconds, the fraction of a millisecond cut: 2026-11-16T09:30:00.125Z. */
	static String timeUtc(double unixMs) {
		return utc("yyyy-MM-dd'T'HH:mm:ss.SSS'Z'", (long) unixMs);
	}

	/** The CSV's name: events_live_2026-11-16T09-30-00-125Z.csv, the time it is saved in UTC, with - for : and . */
	static String csvName(String source, long nowMs) {
		return "events_" + source + "_" + utc("yyyy-MM-dd'T'HH-mm-ss-SSS'Z'", nowMs) + ".csv";
	}

	/**
	 * A record's row of the CSV, a cell a name of {@link #CSV_NAMES}: the source; the sequence
	 * number; the type; the library's words; the channel (0 the button, 1 the TTL input, empty for
	 * none); the button held and the TTL input high, 1 or 0; the flags as 0x and two hex digits; the
	 * ticks; the time in ms since the Unix epoch with three decimals; that time in UTC; the edges
	 * dropped. Each cell as the recording's.
	 */
	static List<String> csvRow(String source, Row r, long offsetTicks) {
		double ms = unixMs(r.ticks, offsetTicks);
		return Arrays.asList(source, Integer.toString(r.seq), Integer.toString(r.kind), Recording.cell(r.text),
				r.channel == EventRecord.CHANNEL_NONE ? "" : Integer.toString(r.channel),
				(r.state & EventRecord.INPUT_BUTTON) != 0 ? "1" : "0", (r.state & EventRecord.INPUT_TTL) != 0 ? "1" : "0",
				String.format(Locale.ROOT, "0x%02x", r.flags & 0xFF), Long.toString(r.ticks), unixMsText(ms), timeUtc(ms),
				Integer.toString(r.dropped));
	}

	/**
	 * Saves every record since the list was last cleared, the oldest first, into {@code folder} as
	 * {@link #csvName}: the row of names, then a row a record; lines end CRLF.
	 */
	File saveCsv(File folder, long nowMs) throws IOException {
		String from;
		long offset;
		List<Row> rows;
		synchronized (this) {
			from = source;
			offset = offsetTicks;
			rows = new ArrayList<Row>(all);
		}
		if (rows.isEmpty()) {
			throw new IOException("no records to save");
		}
		if (!folder.isDirectory() && !folder.mkdirs()) {
			throw new IOException("cannot make " + folder);
		}
		File out = new File(folder, csvName(from, nowMs));
		try (Writer w = new BufferedWriter(new OutputStreamWriter(new FileOutputStream(out), StandardCharsets.UTF_8))) {
			w.write(String.join(",", CSV_NAMES) + "\r\n");
			for (Row r : rows) {
				w.write(String.join(",", csvRow(from, r, offset)) + "\r\n");
			}
		}
		return out;
	}

	private static String utc(String pattern, long ms) {
		SimpleDateFormat format = new SimpleDateFormat(pattern, Locale.ROOT);
		format.setTimeZone(TimeZone.getTimeZone("UTC"));
		return format.format(new Date(ms));
	}
}
