package com.shimmerresearch.logandstream.capture;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.List;

/**
 * The samples the plot can show: the last {@value #KEEP_MS} ms of them (the longest window), each
 * with when it arrived. Samples arrive on the session's event thread; the plot copies them out.
 */
final class PlotBuffer {

	static final long KEEP_MS = 30_000;

	/** One sample: when it arrived (ms) and its values, one per channel. */
	static final class Point {
		final double timeMs;
		final double[] values;

		Point(double timeMs, double[] values) {
			this.timeMs = timeMs;
			this.values = values;
		}
	}

	private final ArrayDeque<Point> points = new ArrayDeque<Point>();

	synchronized void add(double timeMs, double[] values) {
		points.addLast(new Point(timeMs, values));
		while (!points.isEmpty() && points.peekFirst().timeMs < timeMs - KEEP_MS) {
			points.removeFirst();
		}
	}

	synchronized void clear() {
		points.clear();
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
}
