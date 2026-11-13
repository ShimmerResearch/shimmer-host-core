package com.shimmerresearch.logandstream.capture;

import java.util.ArrayList;
import java.util.List;

/**
 * How fast the device's clock runs against this host's (bindings/CAPTURE.md, the clock drift):
 * readings over time, and the least-squares slope of their offsets. A step in this host's own clock
 * (NTP setting it), seen as its wall clock moving against its monotonic one by more than a second,
 * starts a new fit. Not thread-safe: its device holds it under a lock.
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
			hostMs = (sentMs + backMs) / 2;
			roundTripMs = backMs - sentMs;
		}

		/** The device's clock less this host's. */
		double offsetMs() {
			return deviceMs - hostMs;
		}
	}

	/** When the measurement started, in ms since the Unix epoch, for its file's name. */
	final long startedAtMs;
	private final List<Reading> mReadings = new ArrayList<Reading>();
	private final List<Integer> mFits = new ArrayList<Integer>();
	private double mBase = Double.NaN;
	private int mFit;

	ClockDrift(long startedAtMs) {
		this.startedAtMs = startedAtMs;
	}

	/**
	 * Adds a reading. {@code wallMinusMonotonicMs} is this host's wall clock less its monotonic clock
	 * now: when it moves by more than a second, the wall clock was set, and a new fit starts. The step,
	 * or NaN if there was none.
	 */
	double add(Reading reading, double wallMinusMonotonicMs) {
		double step = Double.NaN;
		if (!Double.isNaN(mBase) && Math.abs(wallMinusMonotonicMs - mBase) > 1000) {
			step = wallMinusMonotonicMs - mBase;
			mFit++;
		}
		mBase = wallMinusMonotonicMs;
		mReadings.add(reading);
		mFits.add(mFit);
		return step;
	}

	int count() {
		return mReadings.size();
	}

	/** The readings of the fit under way. */
	List<Reading> current() {
		List<Reading> current = new ArrayList<Reading>();
		for (int i = 0; i < mReadings.size(); i++) {
			if (mFits.get(i) == mFit) {
				current.add(mReadings.get(i));
			}
		}
		return current;
	}

	/** The slope of offset against this host's time, a fraction (1e-6 is 1 ppm); NaN under 3 readings. */
	double slope() {
		List<Reading> points = current();
		if (points.size() < 3) {
			return Double.NaN;
		}
		double mx = 0;
		double my = 0;
		for (Reading r : points) {
			mx += r.hostMs;
			my += r.offsetMs();
		}
		mx /= points.size();
		my /= points.size();
		double sxx = 0;
		double sxy = 0;
		for (Reading r : points) {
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

	/** The drift in ppm and seconds a day, with the readings and the time they span; "-" under 3. */
	String describe() {
		double slope = slope();
		if (Double.isNaN(slope)) {
			return "- (" + current().size() + " samples)";
		}
		return Text.number(slope * 1e6, 2) + " ppm, " + Text.number(slope * 86400, 3) + " s a day (" + current().size()
				+ " samples over " + Text.number(seconds(), 0) + " s)";
	}

	/** A row of names, {@code host_ms,device_ms,round_trip_ms,offset_ms,fit}, then a row per reading, the fit counted from 1. */
	String csv() {
		StringBuilder s = new StringBuilder("host_ms,device_ms,round_trip_ms,offset_ms,fit\n");
		for (int i = 0; i < mReadings.size(); i++) {
			Reading r = mReadings.get(i);
			s.append(CsvFiles.number(r.hostMs)).append(',').append(CsvFiles.number(r.deviceMs)).append(',')
					.append(CsvFiles.number(r.roundTripMs)).append(',').append(CsvFiles.number(r.offsetMs())).append(',')
					.append(mFits.get(i) + 1).append('\n');
		}
		return s.toString();
	}
}
