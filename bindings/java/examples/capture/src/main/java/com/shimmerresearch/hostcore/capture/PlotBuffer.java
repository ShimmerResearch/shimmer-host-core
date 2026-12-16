package com.shimmerresearch.hostcore.capture;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.List;

/**
 * The samples the plot can show: the last {@value #KEEP_MS} ms of them (the longest window), each
 * with where it is on the plot's time axis; and the event markers drawn on it, the last
 * {@value #KEEP_MARKERS}, each placed by its distance from the latest sample (bindings/CAPTURE.md,
 * "Event markers and audio recording"). Samples and records arrive on the session's event thread;
 * the plot copies them out.
 */
final class PlotBuffer {

	static final long KEEP_MS = 30_000;
	/** The most markers kept; the oldest go first. */
	static final int KEEP_MARKERS = 500;

	/** One sample: when it arrived (ms) and its values, one per channel. */
	static final class Point {
		final double timeMs;
		final double[] values;

		Point(double timeMs, double[] values) {
			this.timeMs = timeMs;
			this.values = values;
		}
	}

	/** An event marker: where it is on the time axis (ms), the library's words for it, and its input. */
	static final class Marker {
		final double timeMs;
		final String label;
		/** {@link com.shimmerresearch.hostcore.logandstream.EventRecord#CHANNEL_BUTTON} and the others: its colour. */
		final int channel;

		Marker(double timeMs, String label, int channel) {
			this.timeMs = timeMs;
			this.label = label;
			this.channel = channel;
		}
	}

	private final ArrayDeque<Point> points = new ArrayDeque<Point>();
	/** The markers, in time order. */
	private final List<Marker> markers = new ArrayList<Marker>();
	/** The latest sample's raw Timestamp, or -1 before the first sample since the plot was cleared. */
	private long latestTimestamp = -1;

	synchronized void add(double timeMs, double[] values) {
		add(timeMs, values, -1);
	}

	/** A sample, and its raw Timestamp (ticks; -1 where the stream has none), which the markers are placed from. */
	synchronized void add(double timeMs, double[] values, long timestamp) {
		points.addLast(new Point(timeMs, values));
		latestTimestamp = timestamp;
		while (!points.isEmpty() && points.peekFirst().timeMs < timeMs - KEEP_MS) {
			points.removeFirst();
		}
	}

	/**
	 * An event record drawn at its time: where the latest sample is, plus the record's distance from
	 * it ({@link Markers#placed}). Not drawn, and false, before the first sample since the plot was
	 * cleared, or where the samples have no raw Timestamp.
	 */
	synchronized boolean mark(long ticks, String label, int channel) {
		if (latestTimestamp < 0 || points.isEmpty()) {
			return false;
		}
		double at = Markers.placed(ticks, latestTimestamp, points.peekLast().timeMs / 1000) * 1000;
		// Records can arrive after later samples: kept in time order.
		int i = markers.size();
		while (i > 0 && markers.get(i - 1).timeMs > at) {
			i--;
		}
		markers.add(i, new Marker(at, label, channel));
		while (markers.size() > KEEP_MARKERS) {
			markers.remove(0);
		}
		return true;
	}

	/** Empties the samples and the markers with them. */
	synchronized void clear() {
		points.clear();
		markers.clear();
		latestTimestamp = -1;
	}

	/** The samples of the last {@code windowMs} before the newest, oldest first. */
	synchronized List<Point> window(long windowMs) {
		List<Point> out = new ArrayList<Point>();
		if (points.isEmpty()) {
			return out;
		}
		double from = points.peekLast().timeMs - windowMs;
		for (Point p : points) {
			if (p.timeMs >= from) {
				out.add(p);
			}
		}
		return out;
	}

	/** Every marker kept, in time order. */
	synchronized List<Marker> markers() {
		return new ArrayList<Marker>(markers);
	}
}
