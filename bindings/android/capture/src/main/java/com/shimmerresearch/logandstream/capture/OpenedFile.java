package com.shimmerresearch.logandstream.capture;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;

import com.shimmerresearch.logandstream.FileRecords;
import com.shimmerresearch.logandstream.VerisensePayload;

/**
 * A file opened from this phone in the event markers and audio view (bindings/CAPTURE.md, Event
 * markers and audio recording), read whole by the library: a WAV ({@code .WAV}) by its header with
 * the file's length, a fingerprint file ({@code .AFP}), and anything else as an event file; which,
 * by the name's extension in any case. What it shows is the file's name, then each field of its
 * header as the library names it, and for a fingerprint file the count of its CHUNK and LANDMARK
 * records; or the library's refusal. An event file's records go to the list in place of what it
 * held. The SD card view verifies the files written beside a data file with the same readers.
 */
final class OpenedFile {

	/** Which reader a file is for, by its name. */
	enum Kind {
		EVENT_FILE, WAV, FINGERPRINT
	}

	final String name;
	final Kind kind;
	/** Why the library did not read it, or null where it did. */
	final String refusal;
	/** What it shows: the name, then a line a field of the header, {@code key: value}; or the name and the refusal. */
	final List<String> summary;
	/** An event file's records, in the file's order; empty for the others. */
	final List<EventMarkers.Marker> records;
	/** An event file's rtc_offset_ticks, from its header; 0 for the others. */
	final long rtcOffsetTicks;
	/** A fingerprint file's CHUNK and LANDMARK records; 0 for the others. */
	final int chunks;
	final int landmarks;

	private OpenedFile(String name, Kind kind, String refusal, List<String> summary, List<EventMarkers.Marker> records,
			long rtcOffsetTicks, int chunks, int landmarks) {
		this.name = name;
		this.kind = kind;
		this.refusal = refusal;
		this.summary = Collections.unmodifiableList(summary);
		this.records = Collections.unmodifiableList(records);
		this.rtcOffsetTicks = rtcOffsetTicks;
		this.chunks = chunks;
		this.landmarks = landmarks;
	}

	/** The reader for a file's name: .WAV and .AFP in any case, and anything else an event file. */
	static Kind kindOf(String name) {
		String upper = name.toUpperCase(Locale.ROOT);
		return upper.endsWith(".WAV") ? Kind.WAV : upper.endsWith(".AFP") ? Kind.FINGERPRINT : Kind.EVENT_FILE;
	}

	/** Reads a file's bytes, whole, by the library's reader for its name. */
	static OpenedFile read(String name, byte[] bytes) {
		return read(name, bytes, kindOf(name));
	}

	/** Reads a file's bytes, whole, by the library's reader for {@code kind}. */
	static OpenedFile read(String name, byte[] bytes, Kind kind) {
		FileRecords read = kind == Kind.WAV ? FileRecords.parseAudioWavHeader(bytes, bytes.length)
				: kind == Kind.FINGERPRINT ? FileRecords.parseAudioFingerprintFile(bytes) : FileRecords.parseEventFile(bytes);
		List<String> summary = new ArrayList<String>();
		summary.add(name);
		List<EventMarkers.Marker> records = new ArrayList<EventMarkers.Marker>();
		if (read.getRefusal() != null || read.getRecords().isEmpty()) {
			String refusal = read.getRefusal() != null ? read.getRefusal() : "the library read no header";
			summary.add(refusal);
			return new OpenedFile(name, kind, refusal, summary, records, 0, 0, 0);
		}
		VerisensePayload.Record header = read.getRecords().get(0);
		for (String key : header.keys()) {
			summary.add(key + ": " + (header.isText(key) ? header.text(key) : CsvFiles.number(header.number(key))));
		}
		long offset = 0;
		int chunks = 0;
		int landmarks = 0;
		List<VerisensePayload.Record> rest = read.getRecords().subList(1, read.getRecords().size());
		if (kind == Kind.EVENT_FILE) {
			offset = header.has("rtc_offset_ticks") ? (long) header.number("rtc_offset_ticks") : 0;
			for (VerisensePayload.Record r : rest) {
				records.add(new EventMarkers.Marker(whole(r, "seq"), whole(r, "kind"), whole(r, "flags"), (long) number(r, "ticks"),
						whole(r, "channel"), whole(r, "state"), whole(r, "dropped"), r.has("describe") ? r.text("describe") : ""));
			}
		} else if (kind == Kind.FINGERPRINT) {
			for (VerisensePayload.Record r : rest) {
				String what = r.has("kind") && r.isText("kind") ? r.text("kind") : "";
				chunks += what.equals("CHUNK") ? 1 : 0;
				landmarks += what.equals("LANDMARK") ? 1 : 0;
			}
			summary.add("CHUNK records: " + chunks);
			summary.add("LANDMARK records: " + landmarks);
		}
		return new OpenedFile(name, kind, null, summary, records, offset, chunks, landmarks);
	}

	/**
	 * Shows what was read in a list: an event file's records in place of what it held, which then
	 * says it shows this file. A WAV or a fingerprint file, or a file the library refused, leaves it
	 * as it was. Whether the library read the file.
	 */
	boolean showIn(EventMarkers markers) {
		if (refusal != null) {
			return false;
		}
		if (kind == Kind.EVENT_FILE) {
			markers.showFile(name, rtcOffsetTicks, records);
		}
		return true;
	}

	private static double number(VerisensePayload.Record r, String key) {
		return r.has(key) && !r.isText(key) ? r.number(key) : 0;
	}

	private static int whole(VerisensePayload.Record r, String key) {
		return (int) number(r, key);
	}
}
