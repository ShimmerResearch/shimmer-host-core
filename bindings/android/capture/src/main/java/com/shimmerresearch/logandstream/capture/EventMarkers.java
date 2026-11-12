package com.shimmerresearch.logandstream.capture;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.List;

/**
 * The event markers a device sent (bindings/CAPTURE.md, Event markers and audio recording): each
 * record listed as it arrives, the newest first, at most the last 200, and the count of the records
 * the link lost, by the gaps in their sequence numbers. The records are the library's; this only
 * keeps them. Behind its own lock: they arrive on the session's event thread, and the screen reads
 * them.
 */
final class EventMarkers {

	/** The most records listed. */
	static final int KEEP = 200;
	/** A record's sequence number is 16 bits: after 65535 comes 0. */
	static final int SEQUENCE_NUMBERS = 65536;
	/** The device's clock ticks this many times a second. */
	static final double TICKS_PER_SECOND = 32768;

	/** One record: its sequence number, its time on the device's clock in ticks, and the library's words for it. */
	static final class Marker {
		final int seq;
		final long ticks;
		final String text;

		Marker(int seq, long ticks, String text) {
			this.seq = seq;
			this.ticks = ticks;
			this.text = text;
		}

		/** Its time on the device's clock, in seconds. */
		double seconds() {
			return ticks / TICKS_PER_SECOND;
		}

		/** As the list shows it: "#2  1790960005.242 s  Button released". */
		String line() {
			return "#" + seq + "  " + Text.number(seconds(), 3) + " s  " + text;
		}
	}

	private final ArrayDeque<Marker> mListed = new ArrayDeque<Marker>();
	private long mLost;
	/** The sequence number the next record should have; -1 when none is expected. */
	private int mNext = -1;
	private int mChanges;

	/** The device numbers its records from 0 each time the markers are turned on. */
	synchronized void turnedOn() {
		mNext = 0;
	}

	/**
	 * A record arrived: listed first, the oldest dropped past 200; a step over sequence numbers
	 * counts those stepped over as lost, also across the wrap from 65535 to 0.
	 */
	synchronized void add(int seq, long ticks, String text) {
		if (mNext >= 0) {
			mLost += Math.floorMod(seq - mNext, SEQUENCE_NUMBERS);
		}
		mNext = (seq + 1) % SEQUENCE_NUMBERS;
		mListed.addFirst(new Marker(seq, ticks, text == null ? "" : text));
		while (mListed.size() > KEEP) {
			mListed.removeLast();
		}
		mChanges++;
	}

	/** Empties the list, and its count of lost records with it. */
	synchronized void clear() {
		mListed.clear();
		mLost = 0;
		mChanges++;
	}

	/** The records listed, the newest first. */
	synchronized List<Marker> listed() {
		return new ArrayList<Marker>(mListed);
	}

	/** The records the link lost, by the gaps in the sequence numbers. */
	synchronized long lost() {
		return mLost;
	}

	/** Moves whenever the list does, so that the screen writes it again only then. */
	synchronized int changes() {
		return mChanges;
	}

	/** The list as the screen shows it: the count and the lost, then a line a record. */
	synchronized String describe() {
		StringBuilder s = new StringBuilder();
		s.append(mListed.size()).append(mListed.size() == 1 ? " record, " : " records, ").append(mLost).append(" lost by the link");
		for (Marker m : mListed) {
			s.append('\n').append(m.line());
		}
		return s.toString();
	}
}
