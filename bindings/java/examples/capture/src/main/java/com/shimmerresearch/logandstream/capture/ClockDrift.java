package com.shimmerresearch.logandstream.capture;

import java.util.ArrayList;
import java.util.List;

/**
 * How fast the device's clock runs against this host's (bindings/CAPTURE.md, Clock drift): readings
 * over time, and the least-squares slope of their offsets. A step in this host's own clock (NTP
 * setting it) starts a new fit.
 */
final class ClockDrift {

	/** The device's clock read once, with this host's at the middle of the round trip. */
	static final class Reading {
		/** The device's clock, in milliseconds since the Unix epoch (UTC). */
		final double deviceMs;
		/** This host's, at the middle of the round trip. */
		final double hostMs;
		final double roundTripMs;

		Reading(double deviceMs, double sentMs, double backMs) {
			this.deviceMs = deviceMs;
			this.hostMs = (sentMs + backMs) / 2;
			this.roundTripMs = backMs - sentMs;
		}

		/** The device's clock less this host's. */
		double offsetMs() {
			return deviceMs - hostMs;
		}
	}

	final long startedAtMs;
	private final List<Reading> readings = new ArrayList<Reading>();
	private final List<Integer> fits = new ArrayList<Integer>();
	private int fit;
	private Double base;

	ClockDrift(long startedAtMs) {
		this.startedAtMs = startedAtMs;
	}

	/**
	 * Adds a reading. {@code wallMinusMonotonicMs} is this host's wall clock less its monotonic clock
	 * now: when it moves by more than a second, the wall clock was set, and a new fit starts. Returns
	 * the step, if there was one.
	 */
	synchronized Double add(Reading reading, double wallMinusMonotonicMs) {
		Double step = null;
		if (base != null && Math.abs(wallMinusMonotonicMs - base) > 1000) {
			step = wallMinusMonotonicMs - base;
			fit++;
		}
		base = wallMinusMonotonicMs;
		readings.add(reading);
		fits.add(fit);
		return step;
	}

	synchronized int samples() {
		return readings.size();
	}

	/** The fit under way, counted from 0. */
	synchronized int fit() {
		return fit;
	}

	/** The samples of the fit under way. */
	synchronized List<Reading> current() {
		List<Reading> c = new ArrayList<Reading>();
		for (int i = 0; i < readings.size(); i++) {
			if (fits.get(i) == fit) {
				c.add(readings.get(i));
			}
		}
		return c;
	}

	/** The slope of offset against this host's time, a fraction (1e-6 is 1 ppm); NaN under 3 samples. */
	double slope() {
		List<Reading> c = current();
		if (c.size() < 3) {
			return Double.NaN;
		}
		double mx = 0;
		double my = 0;
		for (Reading r : c) {
			mx += r.hostMs;
			my += r.offsetMs();
		}
		mx /= c.size();
		my /= c.size();
		double sxx = 0;
		double sxy = 0;
		for (Reading r : c) {
			sxx += (r.hostMs - mx) * (r.hostMs - mx);
			sxy += (r.hostMs - mx) * (r.offsetMs() - my);
		}
		return sxx > 0 ? sxy / sxx : Double.NaN;
	}

	/** Over how long the fit under way has measured, in seconds. */
	double seconds() {
		List<Reading> c = current();
		return c.isEmpty() ? 0 : (c.get(c.size() - 1).hostMs - c.get(0).hostMs) / 1000;
	}

	/** The file of bindings/CAPTURE.md: a row of names, then a row per sample, the fit counted from 1. */
	synchronized String csv() {
		StringBuilder s = new StringBuilder("host_ms,device_ms,round_trip_ms,offset_ms,fit\n");
		for (int i = 0; i < readings.size(); i++) {
			Reading r = readings.get(i);
			s.append(Recording.number(r.hostMs)).append(',').append(Recording.number(r.deviceMs)).append(',')
					.append(Recording.number(r.roundTripMs)).append(',').append(Recording.number(r.offsetMs())).append(',')
					.append(fits.get(i) + 1).append('\n');
		}
		return s.toString();
	}
}
