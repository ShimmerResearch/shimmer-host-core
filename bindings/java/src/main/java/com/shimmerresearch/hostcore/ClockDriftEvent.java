package com.shimmerresearch.hostcore;

import java.util.Arrays;
import java.util.Locale;

/**
 * What {@link ClockDriftMonitor#add} found (C ABI 50): its {@link #kind}, and the step's size.
 * Immutable.
 */
public final class ClockDriftEvent {

	public final ClockDriftEventKind kind;
	/**
	 * How far the host's clock was set ({@link ClockDriftEventKind#HOST_STEP}) or the device's stepped
	 * ({@link ClockDriftEventKind#DEVICE_STEP}), in seconds; 0 for a {@link ClockDriftEventKind#READING}.
	 */
	public final double stepS;

	public ClockDriftEvent(ClockDriftEventKind kind, double stepS) {
		if (kind == null) {
			throw new IllegalArgumentException("no kind");
		}
		this.kind = kind;
		this.stepS = stepS;
	}

	/** An event with no step: a {@link ClockDriftEventKind#READING}'s. */
	public ClockDriftEvent(ClockDriftEventKind kind) {
		this(kind, 0.0);
	}

	private Object[] fields() {
		return new Object[] { kind, stepS };
	}

	/** Equal when every field is. */
	@Override
	public boolean equals(Object o) {
		return o instanceof ClockDriftEvent && Arrays.equals(fields(), ((ClockDriftEvent) o).fields());
	}

	@Override
	public int hashCode() {
		return Arrays.hashCode(fields());
	}

	@Override
	public String toString() {
		String name = kind.name().toLowerCase(Locale.ROOT).replace('_', ' ');
		return kind == ClockDriftEventKind.READING ? name : name + " of " + stepS + " s";
	}
}
