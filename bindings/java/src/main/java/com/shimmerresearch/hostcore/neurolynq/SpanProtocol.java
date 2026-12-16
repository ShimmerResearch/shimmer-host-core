package com.shimmerresearch.hostcore.neurolynq;

import java.util.ArrayList;
import java.util.List;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.Output;
import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * The NeuroLynQ Span (C ABI 41): the USB dongle that polls NeuroLynQ's nodes (ShimmerGQ and
 * Verisense NeuroLynQ) over an 802.15.4 radio, as the Java Span driver the NeuroLynQ desktop
 * application runs speaks to it, and the Span's firmware (shimmerGQ-firmware SR9_SPAN) where that
 * driver is silent or wrong. The dock protocol's '$' frames, at 230400 baud, 8N1, RTS on and DTR off:
 * on an SR9 the FT2232H's second port (the first is its bootloader's), on the nRF52840 Span its one
 * port.
 * <p>
 * Driven as {@link com.shimmerresearch.hostcore.logandstream.DockProtocol} is: the host opens the Span's port, calls {@link #connect}, passes
 * every chunk it reads to {@link #receive}, calls {@link #tick} at {@link #nextDeadline()}, writes
 * each of {@link Output#getWrites()} as one write, and calls {@link #linkLost} when the port goes.
 * <p>
 * Each request, {@link #readSettings} to {@link #sync}, ends with exactly one
 * {@link Event.Type#SPAN_RESULT} ({@link SpanResult#of}), in the order made; requests made while one is
 * under way wait their turn. A call before READY, or with an argument the Span or the nodes do not
 * take, ends at once {@link SpanResult.Outcome#NOT_SENT} and sends nothing; the session goes on. A
 * value that does not fit its field on the wire throws IllegalArgumentException, and nothing is
 * sent.
 * <p>
 * A request to the Span itself ({@link #readSettings}, {@link #writeSettings},
 * {@link #spectrumScan}) waits {@link #REPLY_TIMEOUT_MS} for its reply and is sent again up to
 * {@link #RETRIES} times, as the Java Span driver does. The rest are radio commands, which the Span
 * answers on its port only to refuse one. Each goes to one node (its address) or to every node
 * ({@link #BROADCAST}); 0x0000, the Span's own address, is not sent. To one node, a command ends with
 * the node's answer, or {@link SpanResult.Outcome#UNANSWERED} {@link #REPLY_TIMEOUT_MS} on, and is
 * never sent again; to every node, it ends once the nodes' slots are over ({@link #setSweep}), its
 * message counting the nodes that answered meanwhile.
 * <p>
 * The nodes' answers, and every radio frame the Span receives addressed to it, are events as they
 * come: {@link Event.Type#NODE_DATA}, {@link Event.Type#NODE_STATUS} and
 * {@link Event.Type#RADIO_FRAME}. A frame addressed to another node is a DISCARDED, and so is a
 * frame whose CRC fails, which ends no request: its reply may yet come.
 * <p>
 * Every call takes the time on two clocks, as {@link com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol}'s do: {@code monotonicMs}
 * for the timeouts and the sweeps, and {@code wallMs}, which stamps each radio frame and is the time
 * a SYNC carries.
 * <p>
 * Not thread-safe: one thread at a time. One object serves one Span; {@link #close()} it when done.
 */
public final class SpanProtocol implements AutoCloseable {

	/**
	 * How long a request to the Span waits for its reply, and a command to one node for the node's
	 * answer, as the Java Span driver waits.
	 */
	public static final int REPLY_TIMEOUT_MS = 2000;
	/** How many times more a request to the Span is sent, unanswered or refused. */
	public static final int RETRIES = 3;
	/**
	 * The window each node's slot lasts by default, in ticks of 32768 Hz (4 ms), and the highest
	 * address a command to every node waits for by default: a sweep of 200 ms.
	 */
	public static final int DEFAULT_WINDOW_TICKS = 131;
	public static final int DEFAULT_HIGHEST_ADDRESS = 50;
	/** A radio command's destination for every node at once. */
	public static final int BROADCAST = 0xFFFF;

	/** {@link #testCommand}'s sub-commands: start the SD card and LED test. */
	public static final int TEST_SD_AND_LED = 1;
	/** Stop the SD card test. */
	public static final int TEST_STOP = 2;
	/** The LED test. */
	public static final int TEST_LEDS = 3;
	/** Reset the heart rate algorithm. */
	public static final int TEST_HEART_RATE_RESET = 4;
	/** Set the LED: the LED byte follows. */
	public static final int TEST_SET_LED = 5;

	private static final State[] STATES = State.values();

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mSpan;

	public SpanProtocol() {
		mSpan = mLib.shimmer_host_core_neurolynq_span_new();
	}

	// --- Calls from the host ---------------------------------------------------------------------

	/**
	 * Call once the port is open: READ VER, which must name a Span ({@link SpanVersion#HARDWARE},
	 * {@link SpanVersion#FIRMWARE_IDENTIFIER}), then READ SETTINGS; a SPAN_SETTINGS, INITIALISED
	 * naming the firmware and the settings, and READY. If either fails, or the device is not a Span,
	 * an ERROR and FAILED.
	 */
	public Output connect(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_neurolynq_span_connect(span(), monotonicMs, wallMs));
		return drain();
	}

	/** Bytes read from the port, in the order they arrived. */
	public Output receive(byte[] bytes, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_neurolynq_span_receive(span(), bytes, bytes.length, monotonicMs, wallMs));
		return drain();
	}

	/** Call when {@link #nextDeadline()} is due: a reply or a node's answer not come, or a sweep over. */
	public Output tick(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_neurolynq_span_tick(span(), monotonicMs, wallMs));
		return drain();
	}

	/** The port went: every request not yet ended ends UNFINISHED; DISCONNECTED for good. */
	public Output linkLost(String reason, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_neurolynq_span_link_lost(span(), reason, monotonicMs, wallMs));
		return drain();
	}

	/** READ SETTINGS: a SPAN_SETTINGS, then its result. */
	public Output readSettings(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_neurolynq_span_read_settings(span(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * WRITE SETTINGS, which the Span applies at once and stores, then READ SETTINGS: a SPAN_SETTINGS
	 * of what was read back, then its result, {@link SpanResult.Outcome#NOT_APPLIED} if that differs
	 * from what was written. A channel outside 11 to 26 is not sent.
	 *
	 * @throws IllegalArgumentException for a channel past 255, or another value past 65535
	 */
	public Output writeSettings(SpanSettings settings, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_neurolynq_span_write_settings(span(), settings.channel, settings.group, settings.address,
				settings.windowTicks, monotonicMs, wallMs));
		return drain();
	}

	/** READ SPECTRUM_SCAN: a SPECTRUM, then its result. */
	public Output spectrumScan(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_neurolynq_span_spectrum_scan(span(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Any radio payload, its AM id first, 1 to 116 bytes (a longer one would overrun the Span's
	 * radio transmit buffer), to {@code destination}. To one node it ends 100 ms after it is written, or
	 * sooner with the Span's refusal (BAD_CRC); to every node, with the sweep.
	 *
	 * @throws IllegalArgumentException for a destination past 0xFFFF
	 */
	public Output send(int destination, byte[] payload, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_neurolynq_span_send(span(), destination, payload, payload.length, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * GET_DATA: a node answers with its reading (NODE_DATA), or with its status (NODE_STATUS) while it
	 * starts sensing, which an idle node does on its first GET_DATA.
	 *
	 * @throws IllegalArgumentException for a destination past 0xFFFF
	 */
	public Output requestData(int destination, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_neurolynq_span_request_data(span(), destination, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * GET_STATUS, answered with the node's status (NODE_STATUS).
	 *
	 * @throws IllegalArgumentException for a destination past 0xFFFF
	 */
	public Output requestStatus(int destination, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_neurolynq_span_request_status(span(), destination, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * STARTSTOP, recording {@code session} (1 to 65535; 0 starts nothing on a node and is not sent),
	 * answered with the node's status.
	 *
	 * @throws IllegalArgumentException for a destination past 0xFFFF, or a session past 65535
	 */
	public Output startRecording(int destination, int session, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_neurolynq_span_start_recording(span(), destination, session, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * STARTSTOP, recording stopped (the node keeps sensing), answered with the node's status.
	 *
	 * @throws IllegalArgumentException for a destination past 0xFFFF
	 */
	public Output stopRecording(int destination, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_neurolynq_span_stop_recording(span(), destination, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * STARTSTOP, sensing, recording and streaming stopped, answered with the node's status.
	 *
	 * @throws IllegalArgumentException for a destination past 0xFFFF
	 */
	public Output stopAll(int destination, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_neurolynq_span_stop_all(span(), destination, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * TEST_COMMAND, {@code sub} one of {@link #TEST_SD_AND_LED} to {@link #TEST_SET_LED} (another is
	 * not sent), {@code led} sent after {@link #TEST_SET_LED} only; answered with the node's status.
	 *
	 * @throws IllegalArgumentException for a destination past 0xFFFF, or a sub-command or LED byte past 255
	 */
	public Output testCommand(int destination, int sub, int led, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_neurolynq_span_test_command(span(), destination, sub, led, monotonicMs, wallMs));
		return drain();
	}

	/** {@link #testCommand(int, int, int, long, long)} with an LED byte of 0, for a sub-command that sends none. */
	public Output testCommand(int destination, int sub, long monotonicMs, long wallMs) {
		return testCommand(destination, sub, 0, monotonicMs, wallMs);
	}

	/**
	 * SYNC: the host's time as ticks of 32768 Hz since 1970, from the {@code wallMs} of the call that
	 * sends it (this one, or a later one if it waits its turn). A node answers only while recording
	 * with time sync on.
	 *
	 * @throws IllegalArgumentException for a destination past 0xFFFF
	 */
	public Output sync(int destination, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_neurolynq_span_sync(span(), destination, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * The window each node's slot lasts, in ticks of 32768 Hz, and the highest node address: how long
	 * a command to every node waits for the nodes' answers, from the next one sent.
	 * {@link #DEFAULT_WINDOW_TICKS} and {@link #DEFAULT_HIGHEST_ADDRESS} until set. The window is the
	 * one the nodes hold, which the Span's own settings need not match. Sends nothing.
	 *
	 * @throws IllegalArgumentException for a value past 65535
	 */
	public void setSweep(int windowTicks, int highestAddress) {
		check(mLib.shimmer_host_core_neurolynq_span_set_sweep(span(), windowTicks, highestAddress));
	}

	// --- Queries -----------------------------------------------------------------------------------

	/** DISCONNECTED, CONNECTING, READY or FAILED. */
	public State getState() {
		int state = mLib.shimmer_host_core_neurolynq_span_state(span());
		check(state);
		return STATES[state];
	}

	/** When to call {@link #tick} next, on the monotonic clock, or Long.MAX_VALUE if nothing is pending. */
	public long nextDeadline() {
		long deadline = mLib.shimmer_host_core_neurolynq_span_next_deadline(span());
		return deadline < 0 ? Long.MAX_VALUE : deadline;
	}

	/** The Span's version as READ VER gave it; null before a Span answered it. */
	public SpanVersion getSpanVersion() {
		int[] items = new int[5];
		for (int i = 0; i < items.length; i++) {
			items[i] = mLib.shimmer_host_core_neurolynq_span_version(span(), NativeLibrary.DEVICE_HARDWARE_VERSION + i);
			if (items[i] < 0) {
				return null;
			}
		}
		return new SpanVersion(items);
	}

	/** The Span's radio settings as last read; null before. */
	public SpanSettings getSettings() {
		int[] items = new int[4];
		for (int i = 0; i < items.length; i++) {
			items[i] = mLib.shimmer_host_core_neurolynq_span_settings(span(), NativeLibrary.NEUROLYNQ_SPAN_SETTING_CHANNEL + i);
			if (items[i] < 0) {
				return null;
			}
		}
		return new SpanSettings(items[0], items[1], items[2], items[3]);
	}

	/** Frees the core's Span. Further calls throw IllegalStateException; closing again does nothing. */
	@Override
	public void close() {
		if (mSpan != null) {
			mLib.shimmer_host_core_neurolynq_span_free(mSpan);
			mSpan = null;
		}
	}

	// --- Internals ---------------------------------------------------------------------------------

	private Pointer span() {
		if (mSpan == null) {
			throw new IllegalStateException("this SpanProtocol is closed");
		}
		return mSpan;
	}

	private static void check(int code) {
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException("the shimmer-host-core library failed internally; this Span can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-host-core library refused the call (" + code + ")");
		}
	}

	/** Everything the last call produced: every write, then every event. */
	private Output drain() {
		Pointer s = span();
		IntByReference len = new IntByReference();
		List<byte[]> writes = new ArrayList<byte[]>();
		for (Pointer w = mLib.shimmer_host_core_neurolynq_span_next_write(s, len); w != null; w = mLib.shimmer_host_core_neurolynq_span_next_write(s, len)) {
			writes.add(w.getByteArray(0, len.getValue()));
		}
		List<Event> events = new ArrayList<Event>();
		for (int kind = mLib.shimmer_host_core_neurolynq_span_next_event(s); kind != NativeLibrary.EVENT_NONE; kind = mLib.shimmer_host_core_neurolynq_span_next_event(s)) {
			events.add(event(s, kind, len));
		}
		return new Output(writes, events);
	}

	private Event event(Pointer s, int kind, IntByReference len) {
		String message = text(mLib.shimmer_host_core_neurolynq_span_event_text(s));
		Pointer values = mLib.shimmer_host_core_neurolynq_span_event_values(s, len);
		double[] v = values == null ? null : values.getDoubleArray(0, len.getValue());
		switch (kind) {
		case NativeLibrary.EVENT_STATE_CHANGED:
			return new Event(Event.Type.STATE_CHANGED, STATES[mLib.shimmer_host_core_neurolynq_span_event_state(s)], null, null, null);
		case NativeLibrary.EVENT_INITIALISED:
			return new Event(Event.Type.INITIALISED, null, message, null, null);
		case NativeLibrary.EVENT_ERROR:
			return new Event(Event.Type.ERROR, null, message, null, null);
		case NativeLibrary.EVENT_DISCARDED:
			return new Event(Event.Type.DISCARDED, null, message, null, null);
		case NativeLibrary.EVENT_LINK_LOST:
			return new Event(Event.Type.LINK_LOST, null, message, null, null);
		case NativeLibrary.EVENT_NEUROLYNQ_SPAN_SETTINGS:
			return new Event(Event.Type.SPAN_SETTINGS, null, null, v, null);
		case NativeLibrary.EVENT_NEUROLYNQ_SPECTRUM:
			return new Event(Event.Type.SPECTRUM, null, null, v, null);
		case NativeLibrary.EVENT_NEUROLYNQ_NODE_DATA:
			return new Event(Event.Type.NODE_DATA, null, null, v, bytes(s, len));
		case NativeLibrary.EVENT_NEUROLYNQ_NODE_STATUS:
			return new Event(Event.Type.NODE_STATUS, null, null, v, bytes(s, len));
		case NativeLibrary.EVENT_NEUROLYNQ_RADIO_FRAME:
			return new Event(Event.Type.RADIO_FRAME, null, null, v, bytes(s, len));
		case NativeLibrary.EVENT_NEUROLYNQ_POWER_ON_RESET:
			return new Event(Event.Type.POWER_ON_RESET, null, null, null, null);
		case NativeLibrary.EVENT_NEUROLYNQ_SPAN_RESULT:
			return new Event(Event.Type.SPAN_RESULT, null, message, v, null);
		default:
			throw new IllegalStateException("unknown Span event kind " + kind + " from the shimmer-host-core library");
		}
	}

	/** A radio event's payload after its AM id; empty when the C ABI gives none. */
	private byte[] bytes(Pointer s, IntByReference len) {
		Pointer p = mLib.shimmer_host_core_neurolynq_span_event_bytes(s, len);
		return p == null ? new byte[0] : p.getByteArray(0, len.getValue());
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
