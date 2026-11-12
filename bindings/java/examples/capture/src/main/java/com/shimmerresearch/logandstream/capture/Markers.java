package com.shimmerresearch.logandstream.capture;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.List;

import com.shimmerresearch.logandstream.EventRecord;

/**
 * The event markers a device has sent (bindings/CAPTURE.md, "Event markers and audio recording"): the
 * last {@value #KEEP} records, the newest first, each with its sequence number, its time on the
 * device's clock and what it is in the library's words; and how many records the link lost, from the
 * gaps in the sequence numbers. Records arrive on the session's thread; the view copies them out.
 */
final class Markers {

	static final int KEEP = 200;
	/** The device's clock ticks this many times a second. */
	static final double TICKS_PER_SECOND = 32768;
	/** A sequence number is 16 bits, and wraps. */
	private static final int SEQUENCES = 0x10000;

	/** One record, as the view lists it. */
	static final class Row {
		final int seq;
		/** Its time on the device's clock, in seconds. */
		final double seconds;
		/** What it is, in the library's words. */
		final String text;

		Row(int seq, double seconds, String text) {
			this.seq = seq;
			this.seconds = seconds;
			this.text = text;
		}

		@Override
		public String toString() {
			return seq + " " + text;
		}
	}

	private final ArrayDeque<Row> rows = new ArrayDeque<Row>();
	private long lost;
	/** The sequence number the next record has if none is lost; -1 before the first. */
	private int next = -1;
	/** How many times the list has changed, for a view to list it again only then. */
	private long changes;

	/** The link has opted in: the device numbers its records from 0 again. */
	synchronized void optedIn() {
		next = 0;
	}

	/** A record as it arrived: a gap from the one before is records the link lost. */
	synchronized void add(EventRecord record) {
		add(record.seq, record.ticks, record.message);
	}

	synchronized void add(int seq, long ticks, String text) {
		if (next >= 0 && seq != next) {
			lost += Math.floorMod(seq - next, SEQUENCES);
		}
		next = (seq + 1) % SEQUENCES;
		rows.addFirst(new Row(seq, ticks / TICKS_PER_SECOND, text));
		while (rows.size() > KEEP) {
			rows.removeLast();
		}
		changes++;
	}

	/** The records kept, the newest first. */
	synchronized List<Row> rows() {
		return new ArrayList<Row>(rows);
	}

	synchronized int size() {
		return rows.size();
	}

	synchronized long changes() {
		return changes;
	}

	/** The records the link lost, by the gaps in the sequence numbers. */
	synchronized long lost() {
		return lost;
	}

	/** Empties the list, and the count of those lost with it. */
	synchronized void clear() {
		rows.clear();
		lost = 0;
		changes++;
	}
}
