package com.shimmerresearch.hostcore.neurolynq;

import com.shimmerresearch.hostcore.Event;

/**
 * A NeuroLynQ Span's radio settings (C ABI 41, SPAN_SETTINGS and neurolynq_span_settings): its 802.15.4
 * channel (11 to 26), its group (the PAN identifier), its own address (0 for a Span), and the window
 * each node's slot lasts, in ticks of 32768 Hz. The firmware holds them so (SR9_SPAN
 * shimmer_span.h); a Span sends them as seven bytes, the words big-endian.
 */
public final class SpanSettings {

	public final int channel;
	public final int group;
	public final int address;
	public final int windowTicks;

	/** A SPAN_SETTINGS event's settings; null for any other event. */
	public static SpanSettings of(Event event) {
		return event.type == Event.Type.SPAN_SETTINGS ? of(event.values) : null;
	}

	/**
	 * Settings to write ({@link SpanProtocol#writeSettings}). The channel goes in one byte and the
	 * rest in two each; a value past that is refused by the library, and a channel outside 11 to 26
	 * is not sent.
	 */
	public SpanSettings(int channel, int group, int address, int windowTicks) {
		this.channel = channel;
		this.group = group;
		this.address = address;
		this.windowTicks = windowTicks;
	}

	/** From SPAN_SETTINGS's four values, in the C ABI's order. */
	static SpanSettings of(double[] values) {
		return new SpanSettings((int) values[0], (int) values[1], (int) values[2], (int) values[3]);
	}

	/** The channel, group, address and window as the C ABI gives them, as doubles. */
	public double[] values() {
		return new double[] { channel, group, address, windowTicks };
	}

	/** The window in milliseconds. */
	public double getWindowMs() {
		return windowTicks * 1000.0 / 32768;
	}

	@Override
	public boolean equals(Object o) {
		if (!(o instanceof SpanSettings)) {
			return false;
		}
		SpanSettings s = (SpanSettings) o;
		return s.channel == channel && s.group == group && s.address == address && s.windowTicks == windowTicks;
	}

	@Override
	public int hashCode() {
		return ((channel * 31 + group) * 31 + address) * 31 + windowTicks;
	}

	@Override
	public String toString() {
		return String.format("channel %d, group 0x%04X, address 0x%04X, window %d ticks", channel, group, address,
				windowTicks);
	}
}
