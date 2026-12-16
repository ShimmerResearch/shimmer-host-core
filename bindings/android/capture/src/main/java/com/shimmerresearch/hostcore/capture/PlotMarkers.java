package com.shimmerresearch.hostcore.capture;

import java.util.ArrayList;
import java.util.List;

/**
 * The event markers on the plot (bindings/CAPTURE.md, Event markers and audio recording): each
 * button or TTL edge and each loss of edges the device sent while streaming, at its time on the
 * plot's time axis, the last {@value #KEEP} kept in time order; where each falls among the samples
 * drawn; and which have room for their label. No Android here, so that the JVM tests reach it.
 */
final class PlotMarkers {

	/** The most markers kept; the oldest go first. */
	static final int KEEP = 500;
	/** A label closer than this, in dp, to the one before it is left out; its line is drawn. */
	static final float LABEL_GAP_DP = 40;

	/** A marker: where it is on the time axis (ms), the library's words for it, and its input. */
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

	private final List<Marker> mMarkers = new ArrayList<Marker>();

	/** A marker at its time; one that arrives after later ones is kept in time order. */
	synchronized void add(double timeMs, String label, int channel) {
		int i = mMarkers.size();
		while (i > 0 && mMarkers.get(i - 1).timeMs > timeMs) {
			i--;
		}
		mMarkers.add(i, new Marker(timeMs, label, channel));
		while (mMarkers.size() > KEEP) {
			mMarkers.remove(0);
		}
	}

	synchronized void clear() {
		mMarkers.clear();
	}

	/** Every marker kept, in time order. */
	synchronized List<Marker> all() {
		return new ArrayList<Marker>(mMarkers);
	}

	/**
	 * Where a time falls among the samples drawn, as a fractional index into them: between the two
	 * samples either side, in proportion; NaN before the first or after the last.
	 *
	 * @param times each sample's time on the time axis, oldest first, increasing
	 * @param n     how many of {@code times} are samples
	 */
	static double position(double[] times, int n, double timeMs) {
		// Written so that a sample with no time (NaN) places nothing.
		if (n < 1 || !(timeMs >= times[0] && timeMs <= times[n - 1])) {
			return Double.NaN;
		}
		int lo = 0;
		int hi = n - 1;
		while (hi - lo > 1) {
			int mid = (lo + hi) >>> 1;
			if (times[mid] <= timeMs) {
				lo = mid;
			} else {
				hi = mid;
			}
		}
		double span = times[hi] - times[lo];
		return span <= 0 ? lo : lo + (timeMs - times[lo]) / span;
	}

	/**
	 * Which markers, at these x positions in time order, have their label: each but one closer than
	 * {@code gap} to the last labelled before it.
	 */
	static boolean[] labelled(float[] px, float gap) {
		boolean[] out = new boolean[px.length];
		float last = Float.NEGATIVE_INFINITY;
		for (int i = 0; i < px.length; i++) {
			if (px[i] - last >= gap) {
				out[i] = true;
				last = px[i];
			}
		}
		return out;
	}
}
