package com.shimmerresearch.hostcore.capture;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.OutputStream;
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
 * The event markers a device sent (bindings/CAPTURE.md, Event markers and audio recording): each
 * record listed as it arrives, the newest first, at most the last 200, and the count of the records
 * the link lost, by the gaps in their sequence numbers; and every record since the list was last
 * cleared, for its CSV. Or, in their place, an event file's records, opened from this phone, until
 * a live record arrives. The records are the library's; this only keeps them. Behind its own lock:
 * they arrive on the session's event thread, and the screen reads them.
 */
final class EventMarkers {

	/** The most records listed. */
	static final int KEEP = 200;
	/** A record's sequence number is 16 bits: after 65535 comes 0. */
	static final int SEQUENCE_NUMBERS = 65536;
	/** The device's clock ticks this many times a second. */
	static final double TICKS_PER_SECOND = 32768;
	/** A packet's raw Timestamp is the low 24 bits of the device's clock. */
	private static final long TIMESTAMP_MASK = 0xFFFFFF;
	private static final long TIMESTAMP_HALF = 0x800000;

	/** The CSV's row of names, as every Capture app writes it. */
	static final List<String> CSV_NAMES = Collections.unmodifiableList(Arrays.asList("source", "seq", "type", "event",
			"channel", "button", "ttl", "flags", "ticks", "unix_ms", "time_utc", "dropped"));
	/** Where the list's records came from: live from the device, or from an event file. */
	static final String LIVE = "live";
	static final String FILE = "file";

	/** One record: the library's fields, and its words for it. */
	static final class Marker {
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
		final String text;

		Marker(int seq, long ticks, String text) {
			this(seq, 0, 0, ticks, EventRecord.CHANNEL_NONE, 0, 0, text);
		}

		Marker(int seq, int kind, int flags, long ticks, int channel, int state, int dropped, String text) {
			this.seq = seq;
			this.kind = kind;
			this.flags = flags;
			this.ticks = ticks;
			this.channel = channel;
			this.state = state;
			this.dropped = dropped;
			this.text = text == null ? "" : text;
		}

		Marker(EventRecord r) {
			this(r.seq, r.kind, r.flags, r.ticks, r.channel, r.state, r.dropped, r.message);
		}

		/** Its time on the device's clock, in seconds. */
		double seconds() {
			return ticks / TICKS_PER_SECOND;
		}

		/** Whether the plot draws it: an edge, or a loss of edges; not the inputs' state, nor a heartbeat. */
		boolean drawn() {
			return kind == EventRecord.EDGE || kind == EventRecord.OVERFLOW;
		}

		/** As the list shows it: "#2  1790960005.242 s  Button released". */
		String line() {
			return "#" + seq + "  " + Text.number(seconds(), 3) + " s  " + text;
		}
	}

	/** Every record since the list was last cleared, the oldest first. */
	private final List<Marker> mAll = new ArrayList<Marker>();
	private String mSource = LIVE;
	/** The event file shown, or null for the live records. */
	private String mFile;
	/** The event file's rtc_offset_ticks; 0 for live records. */
	private long mOffsetTicks;
	private long mLost;
	/** The sequence number the next record should have; -1 when none is expected. */
	private int mNext = -1;
	private int mChanges;

	/** The device numbers its records from 0 each time the markers are turned on. */
	synchronized void turnedOn() {
		mNext = 0;
	}

	/** A record with only its sequence number, time and words, as the tests make one. */
	synchronized void add(int seq, long ticks, String text) {
		add(new Marker(seq, ticks, text));
	}

	/**
	 * A record arrived: listed first, the oldest dropped past 200; a step over sequence numbers
	 * counts those stepped over as lost, also across the wrap from 65535 to 0. Where the list shows
	 * an event file, it is cleared first and starts afresh.
	 */
	synchronized void add(Marker m) {
		if (mFile != null) {
			clear();
		}
		if (mNext >= 0) {
			mLost += Math.floorMod(m.seq - mNext, SEQUENCE_NUMBERS);
		}
		mNext = (m.seq + 1) % SEQUENCE_NUMBERS;
		mAll.add(m);
		mChanges++;
	}

	/**
	 * An event file's records in place of the list: the list then says it shows that file, and its
	 * CSV is the file's. The link's sequence numbers are not the file's: nothing is counted lost.
	 */
	synchronized void showFile(String name, long rtcOffsetTicks, List<Marker> records) {
		clear();
		mSource = FILE;
		mFile = name;
		mOffsetTicks = rtcOffsetTicks;
		mAll.addAll(records);
	}

	/** Empties the list, and its count of lost records with it; the next record is a live one. */
	synchronized void clear() {
		mAll.clear();
		mLost = 0;
		mSource = LIVE;
		mFile = null;
		mOffsetTicks = 0;
		mChanges++;
	}

	/** The records listed, the newest first: the last {@value #KEEP}. */
	synchronized List<Marker> listed() {
		List<Marker> listed = new ArrayList<Marker>();
		for (int i = mAll.size() - 1; i >= 0 && listed.size() < KEEP; i--) {
			listed.add(mAll.get(i));
		}
		return listed;
	}

	/** Every record since the list was last cleared: what Save as CSV writes. */
	synchronized int count() {
		return mAll.size();
	}

	/** The event file the list shows, or null where it lists the live records. */
	synchronized String file() {
		return mFile;
	}

	/** The records the link lost, by the gaps in the sequence numbers. */
	synchronized long lost() {
		return mLost;
	}

	/** Moves whenever the list does, so that the screen writes it again only then. */
	synchronized int changes() {
		return mChanges;
	}

	/** The list as the screen shows it: the count and the lost, or the file shown, then a line a record. */
	synchronized String describe() {
		List<Marker> listed = listed();
		StringBuilder s = new StringBuilder();
		if (mFile != null) {
			s.append("The event file ").append(mFile).append(": ").append(mAll.size())
					.append(mAll.size() == 1 ? " record" : " records").append("; a live record clears it");
		} else {
			s.append(listed.size()).append(listed.size() == 1 ? " record, " : " records, ").append(mLost).append(" lost by the link");
		}
		for (Marker m : listed) {
			s.append('\n').append(m.line());
		}
		return s.toString();
	}

	// --- Placing a record on the plot -------------------------------------------------------------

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

	// --- The CSV ----------------------------------------------------------------------------------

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
	static List<String> csvRow(String source, Marker m, long offsetTicks) {
		double ms = unixMs(m.ticks, offsetTicks);
		return Arrays.asList(source, Integer.toString(m.seq), Integer.toString(m.kind), CsvFiles.cell(m.text),
				m.channel == EventRecord.CHANNEL_NONE ? "" : Integer.toString(m.channel),
				(m.state & EventRecord.INPUT_BUTTON) != 0 ? "1" : "0", (m.state & EventRecord.INPUT_TTL) != 0 ? "1" : "0",
				String.format(Locale.ROOT, "0x%02x", m.flags & 0xFF), Long.toString(m.ticks), unixMsText(ms), timeUtc(ms),
				Integer.toString(m.dropped));
	}

	/**
	 * Saves every record since the list was last cleared, the oldest first, into {@code folder} as
	 * {@link #csvName}: the row of names, then a row a record; lines end CRLF.
	 */
	File saveCsv(File folder, long nowMs) throws IOException {
		String source;
		long offset;
		List<Marker> all;
		synchronized (this) {
			source = mSource;
			offset = mOffsetTicks;
			all = new ArrayList<Marker>(mAll);
		}
		if (all.isEmpty()) {
			throw new IOException("no records to save");
		}
		if (!folder.isDirectory() && !folder.mkdirs()) {
			throw new IOException("cannot make " + folder);
		}
		StringBuilder csv = new StringBuilder();
		csv.append(join(CSV_NAMES)).append("\r\n");
		for (Marker m : all) {
			csv.append(join(csvRow(source, m, offset))).append("\r\n");
		}
		File file = new File(folder, csvName(source, nowMs));
		try (OutputStream out = new FileOutputStream(file)) {
			out.write(csv.toString().getBytes(StandardCharsets.UTF_8));
		}
		return file;
	}

	private static String join(List<String> cells) {
		StringBuilder s = new StringBuilder();
		for (int i = 0; i < cells.size(); i++) {
			s.append(i == 0 ? "" : ",").append(cells.get(i));
		}
		return s.toString();
	}

	private static String utc(String pattern, long ms) {
		SimpleDateFormat format = new SimpleDateFormat(pattern, Locale.ROOT);
		format.setTimeZone(TimeZone.getTimeZone("UTC"));
		return format.format(new Date(ms));
	}
}
