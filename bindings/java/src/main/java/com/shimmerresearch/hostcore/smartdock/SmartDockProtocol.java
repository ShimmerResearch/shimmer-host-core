package com.shimmerresearch.hostcore.smartdock;

import java.util.ArrayList;
import java.util.List;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.Output;
import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * A multi-slot dock's own protocol (C ABI 18): a Base6's or a Base15's command port, as Consensys's
 * SmartDockUart and SmartDockUartListener speak it. ASCII commands, each answered with one line: the
 * base's version, which slots hold a Shimmer, which slot is routed to the Shimmer's UART, and
 * routing a slot, with or without its SD card, or none.
 * <p>
 * Driven as {@link com.shimmerresearch.hostcore.logandstream.DockProtocol} is: the host opens the
 * command port (bindings/HOST.md), calls {@link #connect}, passes every chunk it reads to
 * {@link #receive}, calls {@link #tick} at {@link #nextDeadline()}, writes each of
 * {@link Output#getWrites()} as one write, and calls {@link #linkLost} when the port goes. Every
 * request ends with one {@link Event.Type#SMARTDOCK_RESULT} ({@link SmartDockResult#of}), in the
 * order made; calls made while one is under way wait their turn.
 * <p>
 * The hand-over: once {@link #selectSlot} has ended complete, the base's other port, the Shimmer's
 * UART, is that slot's Shimmer's. The host connects a new {@link com.shimmerresearch.hostcore.logandstream.DockProtocol} on it, and ends that
 * one with {@link com.shimmerresearch.hostcore.logandstream.DockProtocol#linkLost} before it makes the next slot change.
 * <p>
 * Not thread-safe: one thread at a time. One object serves one base; {@link #close()} it when done.
 */
public final class SmartDockProtocol implements AutoCloseable {

	private static final State[] STATES = State.values();

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mBase;

	public SmartDockProtocol() {
		mBase = mLib.shimmer_host_core_smartdock_new();
	}

	// --- Calls from the host ---------------------------------------------------------------------

	/**
	 * Call once the command port is open: SDV$ (a Base15's or a Base6's hardware), then SDQ$; an
	 * OCCUPANCY, READY and INITIALISED naming the base, or an ERROR and FAILED.
	 */
	public Output connect(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_smartdock_connect(base(), monotonicMs, wallMs));
		return drain();
	}

	/** Bytes read from the command port, in the order they arrived. */
	public Output receive(byte[] bytes, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_smartdock_receive(base(), bytes, bytes.length, monotonicMs, wallMs));
		return drain();
	}

	/** Call when {@link #nextDeadline()} is due: a command unanswered, a command to send again, or a slot settled. */
	public Output tick(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_smartdock_tick(base(), monotonicMs, wallMs));
		return drain();
	}

	/** The command port went: every request not yet ended ends unfinished; DISCONNECTED for good. */
	public Output linkLost(String reason, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_smartdock_link_lost(base(), reason, monotonicMs, wallMs));
		return drain();
	}

	/** SDQ$, as SmartDockUart.getQueryConnectedSlots: an OCCUPANCY, then its result. */
	public Output readOccupancy(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_smartdock_read_occupancy(base(), monotonicMs, wallMs));
		return drain();
	}

	/** SDP$, as SmartDockUart.getSmartDockActiveSlot: an ACTIVE_SLOT, then its result. */
	public Output readActiveSlot(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_smartdock_read_active_slot(base(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Routes {@code slot} (from 1) to the Shimmer's UART, as SmartDockUart.setSmartDockActiveSlot:
	 * SDP,NN$ without its SD card, SDC,NN$ with it. Once the base confirms it and it has settled
	 * (1500 ms, or 6000 ms with the SD card), an ACTIVE_SLOT and its result. A slot the base does not
	 * have fails the protocol.
	 */
	public Output selectSlot(int slot, SlotAccess access, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_smartdock_select_slot(base(), slot, access.ordinal(), monotonicMs, wallMs));
		return drain();
	}

	/** SDD$, routing no slot: an ACTIVE_SLOT of none, then its result. */
	public Output disconnectAllSlots(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_smartdock_disconnect_all_slots(base(), monotonicMs, wallMs));
		return drain();
	}

	// --- Queries -----------------------------------------------------------------------------------

	/** DISCONNECTED, CONNECTING, READY or FAILED. */
	public State getState() {
		int state = mLib.shimmer_host_core_smartdock_state(base());
		check(state);
		return STATES[state];
	}

	/** When to call {@link #tick} next, on the monotonic clock, or Long.MAX_VALUE if nothing is pending. */
	public long nextDeadline() {
		long deadline = mLib.shimmer_host_core_smartdock_next_deadline(base());
		return deadline < 0 ? Long.MAX_VALUE : deadline;
	}

	/** The base's versions, as SDV$ gave them; null before. */
	public SmartDockVersion getSmartDockVersion() {
		int[] items = new int[5];
		for (int i = 0; i < items.length; i++) {
			items[i] = mLib.shimmer_host_core_smartdock_base(base(), NativeLibrary.DEVICE_HARDWARE_VERSION + i);
			if (items[i] < 0) {
				return null;
			}
		}
		return new SmartDockVersion(items);
	}

	/** How many slots the base has: 15 or 6 once identified, else 0. */
	public int getSlotCount() {
		int count = mLib.shimmer_host_core_smartdock_slot_count(base());
		check(count);
		return count;
	}

	/** Frees the core's base. Further calls throw IllegalStateException; closing again does nothing. */
	@Override
	public void close() {
		if (mBase != null) {
			mLib.shimmer_host_core_smartdock_free(mBase);
			mBase = null;
		}
	}

	// --- Internals ---------------------------------------------------------------------------------

	private Pointer base() {
		if (mBase == null) {
			throw new IllegalStateException("this SmartDockProtocol is closed");
		}
		return mBase;
	}

	private static void check(int code) {
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException("the shimmer-host-core library failed internally; this base can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-host-core library refused the call (" + code + ")");
		}
	}

	/** Everything the last call produced: every write, then every event. */
	private Output drain() {
		Pointer b = base();
		IntByReference len = new IntByReference();
		List<byte[]> writes = new ArrayList<byte[]>();
		for (Pointer w = mLib.shimmer_host_core_smartdock_next_write(b, len); w != null; w = mLib.shimmer_host_core_smartdock_next_write(b, len)) {
			writes.add(w.getByteArray(0, len.getValue()));
		}
		List<Event> events = new ArrayList<Event>();
		for (int kind = mLib.shimmer_host_core_smartdock_next_event(b); kind != NativeLibrary.EVENT_NONE; kind = mLib.shimmer_host_core_smartdock_next_event(b)) {
			events.add(event(b, kind, len));
		}
		return new Output(writes, events);
	}

	private Event event(Pointer b, int kind, IntByReference len) {
		String message = text(mLib.shimmer_host_core_smartdock_event_text(b));
		Pointer values = mLib.shimmer_host_core_smartdock_event_values(b, len);
		double[] v = values == null ? null : values.getDoubleArray(0, len.getValue());
		switch (kind) {
		case NativeLibrary.EVENT_STATE_CHANGED:
			return new Event(Event.Type.STATE_CHANGED, STATES[mLib.shimmer_host_core_smartdock_event_state(b)], null, null, null);
		case NativeLibrary.EVENT_INITIALISED:
			return new Event(Event.Type.INITIALISED, null, message, null, null);
		case NativeLibrary.EVENT_ERROR:
			return new Event(Event.Type.ERROR, null, message, null, null);
		case NativeLibrary.EVENT_DISCARDED:
			return new Event(Event.Type.DISCARDED, null, message, null, null);
		case NativeLibrary.EVENT_LINK_LOST:
			return new Event(Event.Type.LINK_LOST, null, message, null, null);
		case NativeLibrary.EVENT_OCCUPANCY:
			return new Event(Event.Type.OCCUPANCY, null, null, v, null);
		case NativeLibrary.EVENT_ACTIVE_SLOT:
			return new Event(Event.Type.ACTIVE_SLOT, null, null, v, null);
		case NativeLibrary.EVENT_SMARTDOCK_RESTARTED:
			return new Event(Event.Type.SMARTDOCK_RESTARTED, null, null, null, null);
		case NativeLibrary.EVENT_SMARTDOCK_RESULT:
			return new Event(Event.Type.SMARTDOCK_RESULT, null, message, v, null);
		default:
			throw new IllegalStateException("unknown base event kind " + kind + " from the shimmer-host-core library");
		}
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
