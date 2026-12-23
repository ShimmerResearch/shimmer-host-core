package com.shimmerresearch.hostcore;

import com.shimmerresearch.hostcore.internal.NativeLibrary;
import com.sun.jna.Pointer;

/**
 * A stream's clock (C ABI 51): each sample's time on the device's clock, in seconds (the calibrated
 * {@code Timestamp} channel is in milliseconds: divide by 1000) mapped to the host's, from when it arrived. The lower envelope of
 * the arrival delays gives the line, and the device's drift against the host is fitted from blocks at
 * least 10 s apart once they span 30 s. A stamp is never after its sample arrived (to within
 * floating-point rounding). The one delay it cannot see is the link's shortest: every stamp is late by
 * it, so two links differ by a constant.
 * <p>
 * One per stream. Its methods take turns (one thread at a time, and {@link #close} waits for a call
 * in progress), so a callback and a shutdown may share it. All times are seconds. Close it when done.
 */
public final class StreamClock implements AutoCloseable {

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mClock;

	/**
	 * The defaults, which the bench runs used: blocks of 1 s, a window of 60 s, a drift fitted from
	 * blocks 10 s apart once they span 30 s and never beyond 500 ppm, a line rising at most 1 ms a
	 * second.
	 */
	public StreamClock() {
		mClock = mLib.shimmer_host_core_stream_clock_new();
	}

	/**
	 * The host's own settings. {@code maxDrift} is a fraction (500e-6 is 500 ppm) and {@code slew}
	 * seconds per second, {@code warmupS} the device time a host holds a stream's first samples for
	 * ({@link #isWarmedUp()}); those three may be 0, the others must be positive.
	 *
	 * @throws IllegalArgumentException for a setting that is not
	 */
	public StreamClock(double windowS, double blockS, double minBaselineS, double fitSpanS, double maxDrift,
			double slew, double warmupS) {
		mClock = mLib.shimmer_host_core_stream_clock_new_with_params(windowS, blockS, minBaselineS, fitSpanS,
				maxDrift, slew, warmupS);
		if (mClock == null) {
			throw new IllegalArgumentException(
					"a clock's settings are positive numbers (drift, slew and warm-up may be 0) that can fit: a block no longer than the window and at most 1000 to it, a fit span and two blocks no longer than the window, a baseline no longer than the span, a drift below 1");
		}
	}

	/**
	 * A sample's time on the host's clock: {@code deviceS} its time on the device's clock,
	 * {@code arrivalS} when it arrived, on the host's. Never after {@code arrivalS}, to within
	 * rounding. A device time more than a second before the highest stamped since the last reset (small steps back add up) starts the clock afresh. NaN if either time is not
	 * finite, or the two are too far apart to keep the delay between them (nothing is learned from it).
	 */
	public synchronized double stamp(double deviceS, double arrivalS) {
		return mLib.shimmer_host_core_stream_clock_stamp(clock(), deviceS, arrivalS);
	}

	/**
	 * The LSL clock offset in milliseconds, 0 by default: taken off every stamp, to remove a link's
	 * constant delay (the device's own latency, which the clock cannot see), measured against a
	 * reference. It
	 * moves stamps earlier only, so a stamp is still never after its sample arrived; the fit is
	 * untouched and a reset keeps it.
	 */
	public synchronized double getClockOffsetMs() {
		return mLib.shimmer_host_core_stream_clock_latency(clock()) * 1000.0;
	}

	/** @throws IllegalArgumentException unless the offset is finite and from 0 to 10000 */
	public synchronized void setClockOffsetMs(double ms) {
		if (mLib.shimmer_host_core_stream_clock_set_latency(clock(), ms / 1000.0) != 0) {
			throw new IllegalArgumentException("an LSL clock offset is a finite number of milliseconds from 0 to 10000");
		}
	}

	/** What the last stamp added to the device's time (the clock offset taken off), in seconds; NaN before the first. */
	public synchronized double getOffset() {
		return mLib.shimmer_host_core_stream_clock_offset(clock());
	}

	/** The device's clock against the host's, as fitted, in ppm (positive when the device's runs slow); 0 until the fit. */
	public synchronized double getDriftPpm() {
		return mLib.shimmer_host_core_stream_clock_drift_ppm(clock());
	}

	/**
	 * The warm-up rule for an outlet: while this is false after a {@link #stamp}, hold the sample (its
	 * values, device time and arrival) instead of pushing it. The stamp that makes it true releases
	 * every sample held, that one included, each at its device time plus {@link #getOffset()} as it is
	 * then, or at its arrival if that is sooner (the offset can have risen since: after a long gap, or
	 * with a warm-up of about five seconds or more). After that, push each at its own stamp. True once the
	 * warm-up (1 s of device time by default) has been stamped since the first sample or the last
	 * reset, always for a warm-up of 0. A device clock that goes back by more than a second from the highest time stamped since the last reset starts the clock afresh, and
	 * the warm-up with it.
	 */
	public synchronized boolean isWarmedUp() {
		return mLib.shimmer_host_core_stream_clock_warmed_up(clock()) == 1;
	}

	/** Forgets every sample: the next starts the clock. */
	public synchronized void reset() {
		mLib.shimmer_host_core_stream_clock_reset(clock());
	}

	@Override
	public synchronized void close() {
		if (mClock != null) {
			mLib.shimmer_host_core_stream_clock_free(mClock);
			mClock = null;
		}
	}

	private Pointer clock() {
		if (mClock == null) {
			throw new IllegalStateException("this StreamClock is closed");
		}
		return mClock;
	}
}
