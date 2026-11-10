package com.shimmerresearch.logandstream;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

/**
 * A Verisense on one link, run by the shimmer-logandstream library through its C ABI: its bootstrap
 * (the production configuration read, then the operational one), streaming, the operational
 * configuration's write (with the firmware's comms interlock and the Bluetooth-off guard applied to
 * its bytes) and the logged data's transfer. No I/O and no clock, as {@link LogAndStreamProtocol}:
 * each call takes the monotonic time and returns the writes to make, in order, and the events; the
 * host calls {@link #tick} at {@link #getNextDeadline()}. Its states are the protocol's
 * ({@link LogAndStreamProtocol.State}: CONNECTING is the bootstrap, TRANSFERRING the transfer).
 * Whether to try a connection again is {@link VerisenseConnectRetry}'s.
 * <p>
 * Not thread-safe: one thread at a time. {@link #close()} it when done.
 */
public final class VerisenseSession implements AutoCloseable {

	/** A write to make: with response (a stream's stop, acknowledged at the ATT layer), or without. */
	public static final class Write {
		public final byte[] bytes;
		public final boolean withResponse;

		Write(byte[] bytes, boolean withResponse) {
			this.bytes = bytes;
			this.withResponse = withResponse;
		}
	}

	/** What a request was, for its {@link Event.Kind#RESULT}, in the order of the C ABI's codes. */
	public enum Request {
		START_STREAMING, STOP_STREAMING, WRITE_OPERATIONAL_CONFIG
	}

	/** Why the session failed, an {@link Event.Kind#ERROR}'s, in the order of the C ABI's codes. */
	public enum Cause {
		/** A reply did not come in its time. */
		TIMEOUT,
		LINK_LOST,
		/** A reply of another property than the request's. */
		UNEXPECTED_REPLY,
		/** An answer the session cannot go on from, or a call out of place. */
		REFUSED
	}

	/** Something the session says: {@link #kind} and what it carries. */
	public static final class Event {
		public enum Kind {
			/** {@link #state}. */
			STATE_CHANGED,
			/**
			 * The bootstrap's end: {@link #production} and {@link #operational}, the configurations as
			 * the device holds them, each null where erased.
			 */
			READY,
			/** A request's end: {@link #request}, {@link #complete}, {@link #message}. */
			RESULT,
			/** A stream payload, as the device sent it: {@link #bytes}. */
			STREAM,
			/** A data response taken in the transfer: {@link #index} and its whole payload, {@link #bytes}. */
			SYNC_DATA,
			/** The transfer's end: {@link #complete}, {@link #payloads}, {@link #message}. */
			SYNC_RESULT,
			/** {@link #message}: what was dropped or ignored, for information. */
			DISCARDED,
			/** The session cannot go on: {@link #cause}, {@link #message}; it is FAILED. */
			ERROR
		}

		public final Kind kind;
		public final LogAndStreamProtocol.State state;
		public final Request request;
		public final Cause cause;
		public final boolean complete;
		public final int index;
		public final int payloads;
		public final byte[] bytes;
		public final String message;
		/** READY's production configuration's fields; null where erased, and for other events. */
		public final VerisensePayload.Record production;
		/** READY's operational configuration; null where erased, and for other events. */
		public final byte[] operational;

		Event(Kind kind, LogAndStreamProtocol.State state, Request request, Cause cause, boolean complete, int index,
				int payloads, byte[] bytes, String message) {
			this.kind = kind;
			this.state = state;
			this.request = request;
			this.cause = cause;
			this.complete = complete;
			this.index = index;
			this.payloads = payloads;
			this.bytes = bytes;
			this.message = message;
			this.production = null;
			this.operational = null;
		}

		Event(VerisensePayload.Record production, byte[] operational) {
			this.kind = Kind.READY;
			this.state = null;
			this.request = null;
			this.cause = null;
			this.complete = false;
			this.index = 0;
			this.payloads = 0;
			this.bytes = null;
			this.message = null;
			this.production = production;
			this.operational = operational;
		}

		@Override
		public String toString() {
			return kind + (state != null ? " " + state : "") + (message != null ? " " + message : "");
		}
	}

	/** What one call produced: the writes, then the events, both in order. */
	public static final class Output {
		public final List<Write> writes;
		public final List<Event> events;

		Output(List<Write> writes, List<Event> events) {
			this.writes = Collections.unmodifiableList(writes);
			this.events = Collections.unmodifiableList(events);
		}
	}

	private static final LogAndStreamProtocol.State[] STATES = LogAndStreamProtocol.State.values();

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mSession;

	public VerisenseSession() {
		mSession = mLib.shimmer_logandstream_verisense_session_new();
	}

	/** The link is open: the bootstrap. */
	public Output connect(long monotonicMs) {
		return drain(mLib.shimmer_logandstream_verisense_session_connect(session(), monotonicMs));
	}

	/** Bytes from the link, in order, in chunks of any size (each notification as it arrived). */
	public Output receive(byte[] data, long monotonicMs) {
		return drain(mLib.shimmer_logandstream_verisense_session_receive(session(), data, data.length, monotonicMs));
	}

	/** The deadline has come. */
	public Output tick(long monotonicMs) {
		return drain(mLib.shimmer_logandstream_verisense_session_tick(session(), monotonicMs));
	}

	/** The link went, not at the session's asking. */
	public Output linkLost(long monotonicMs) {
		return drain(mLib.shimmer_logandstream_verisense_session_link_lost(session(), monotonicMs));
	}

	/** Starts the stream, from READY: its ACK makes it STREAMING. */
	public Output startStreaming(long monotonicMs) {
		return drain(mLib.shimmer_logandstream_verisense_session_start_streaming(session(), monotonicMs));
	}

	/** Stops the stream: written with response, and READY at once, its ACK not waited for. */
	public Output stopStreaming(long monotonicMs) {
		return drain(mLib.shimmer_logandstream_verisense_session_stop_streaming(session(), monotonicMs));
	}

	/**
	 * Writes an operational configuration ({@link VerisenseOperationalConfig#getBytes()}), from READY: the
	 * comms interlock and the Bluetooth-off guard applied to its bytes, the device's version read first
	 * where they would turn Bluetooth off and none is known. Its RESULT names what they changed.
	 */
	public Output writeOperationalConfig(byte[] config, long monotonicMs) {
		return drain(mLib.shimmer_logandstream_verisense_session_write_operational_config(session(), config,
				config.length, monotonicMs));
	}

	/** Transfers the logged data, from READY: each data response handed over as it passes its CRC. */
	public Output sync(long monotonicMs) {
		return drain(mLib.shimmer_logandstream_verisense_session_sync(session(), monotonicMs));
	}

	public LogAndStreamProtocol.State getState() {
		return STATES[check(mLib.shimmer_logandstream_verisense_session_state(session()))];
	}

	/** When to {@link #tick}, on the monotonic clock; -1 for no deadline. */
	public long getNextDeadline() {
		return mLib.shimmer_logandstream_verisense_session_next_deadline(session());
	}

	/**
	 * The production configuration the device reported, as {@link VerisensePayload.Kind#PRODUCTION_CONFIG}'s
	 * fields; null before the bootstrap has read it, or where it is erased (a unit never provisioned).
	 */
	public VerisensePayload.Record getProductionConfig() {
		Pointer s = session();
		int count = mLib.shimmer_logandstream_verisense_session_production_field_count(s);
		if (count == 0) {
			return null;
		}
		LinkedHashMap<String, Object> fields = new LinkedHashMap<String, Object>();
		for (int i = 0; i < count; i++) {
			String t = text(mLib.shimmer_logandstream_verisense_session_production_field_text(s, i));
			fields.put(text(mLib.shimmer_logandstream_verisense_session_production_field_key(s, i)),
					t != null ? t : (Object) mLib.shimmer_logandstream_verisense_session_production_field_number(s, i));
		}
		return VerisensePayload.record(fields);
	}

	/** The operational configuration as last read or written; null before, or where it is erased. */
	public byte[] getOperationalConfig() {
		IntByReference len = new IntByReference();
		Pointer p = mLib.shimmer_logandstream_verisense_session_operational(session(), len);
		return p == null ? null : p.getByteArray(0, len.getValue());
	}

	/** Frees the core's session. Further calls throw IllegalStateException; closing again does nothing. */
	@Override
	public void close() {
		if (mSession != null) {
			mLib.shimmer_logandstream_verisense_session_free(mSession);
			mSession = null;
		}
	}

	private Pointer session() {
		if (mSession == null) {
			throw new IllegalStateException("this VerisenseSession is closed");
		}
		return mSession;
	}

	private int check(int code) {
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException(
					"the shimmer-logandstream library failed internally; this VerisenseSession can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-logandstream library refused the call (" + code + ")");
		}
		return code;
	}

	private Output drain(int code) {
		check(code);
		Pointer s = session();
		IntByReference n = new IntByReference();
		List<Write> writes = new ArrayList<Write>();
		for (Pointer w = mLib.shimmer_logandstream_verisense_session_next_write(s, n); w != null; w = mLib
				.shimmer_logandstream_verisense_session_next_write(s, n)) {
			byte[] bytes = w.getByteArray(0, n.getValue());
			writes.add(new Write(bytes, mLib.shimmer_logandstream_verisense_session_write_with_response(s) == 1));
		}
		List<Event> events = new ArrayList<Event>();
		for (int kind = mLib.shimmer_logandstream_verisense_session_next_event(s); kind != NativeLibrary.EVENT_NONE; kind = mLib
				.shimmer_logandstream_verisense_session_next_event(s)) {
			Pointer values = mLib.shimmer_logandstream_verisense_session_event_values(s, n);
			double[] v = values == null ? new double[0] : values.getDoubleArray(0, n.getValue());
			String message = text(mLib.shimmer_logandstream_verisense_session_event_text(s));
			Pointer bytesPointer = mLib.shimmer_logandstream_verisense_session_event_bytes(s, n);
			byte[] bytes = bytesPointer == null ? null
					: n.getValue() == 0 ? new byte[0] : bytesPointer.getByteArray(0, n.getValue());
			switch (kind) {
			case NativeLibrary.EVENT_STATE_CHANGED:
				events.add(new Event(Event.Kind.STATE_CHANGED,
						STATES[mLib.shimmer_logandstream_verisense_session_event_state(s)], null, null, false, 0, 0, null, null));
				break;
			case NativeLibrary.EVENT_VERISENSE_READY:
				events.add(new Event(getProductionConfig(), getOperationalConfig()));
				break;
			case NativeLibrary.EVENT_VERISENSE_RESULT:
				events.add(new Event(Event.Kind.RESULT, null, Request.values()[(int) v[0]], null, v[1] == 1, 0, 0, null,
						message));
				break;
			case NativeLibrary.EVENT_VERISENSE_STREAM:
				events.add(new Event(Event.Kind.STREAM, null, null, null, false, 0, 0, bytes, null));
				break;
			case NativeLibrary.EVENT_VERISENSE_SYNC_DATA:
				events.add(new Event(Event.Kind.SYNC_DATA, null, null, null, false, (int) v[0], 0, bytes, null));
				break;
			case NativeLibrary.EVENT_VERISENSE_SYNC_RESULT:
				events.add(new Event(Event.Kind.SYNC_RESULT, null, null, null, v[0] == 1, 0, (int) v[1], null, message));
				break;
			case NativeLibrary.EVENT_DISCARDED:
				events.add(new Event(Event.Kind.DISCARDED, null, null, null, false, 0, 0, null, message));
				break;
			case NativeLibrary.EVENT_ERROR:
				events.add(new Event(Event.Kind.ERROR, null, null, Cause.values()[(int) v[0]], false, 0, 0, null, message));
				break;
			default:
				throw new IllegalStateException("unknown Verisense session event " + kind + " from the shimmer-logandstream library");
			}
		}
		return new Output(writes, events);
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
