package com.shimmerresearch.protocolcore;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

/**
 * The Shimmer LogAndStream protocol (Shimmer3 from LogAndStream v1.1.3, and Shimmer3R) and the
 * device model behind it, from the protocol core: the same implementation every platform uses,
 * here through its C ABI. It has the shape of the Java driver's LogAndStreamProtocol, so either can
 * sit behind the same host.
 * <p>
 * The host owns the transport and the clocks. It calls {@link #connect} once the link is open,
 * passes every received chunk to {@link #receive}, and calls {@link #tick} when
 * {@link #nextDeadline()} is due. Each call returns what to write to the device and the events to
 * deliver. Nothing here blocks, starts a thread or calls back into the host.
 * <p>
 * Every call takes the time on two clocks: {@code monotonicMs} from a clock that never jumps
 * ({@link #monotonicNowMs()}), which the timeouts use, and {@code wallMs} from the wall clock
 * ({@link System#currentTimeMillis()}), which sets the device's clock and stamps each sample.
 * <p>
 * Not thread-safe: one thread at a time. One object serves one link; {@link #close()} it when done.
 */
public final class LogAndStreamProtocolCore implements AutoCloseable {

	public enum State {
		DISCONNECTED, CONNECTING, READY, STARTING, STREAMING, STOPPING, FAILED
	}

	private static final State[] STATES = State.values();

	private final NativeCore mLib = NativeCore.Holder.LIB;
	private Pointer mProtocol;
	private List<CoreChannel> mChannels = Collections.emptyList();

	public LogAndStreamProtocolCore() {
		mProtocol = mLib.shimmer_protocol_new();
	}

	/** The core library's version, e.g. "0.1.0". */
	public static String coreVersion() {
		return NativeCore.Holder.LIB.shimmer_version();
	}

	/** Milliseconds on a clock that never jumps, for the {@code monotonicMs} arguments. */
	public static long monotonicNowMs() {
		return System.nanoTime() / 1_000_000L;
	}

	// --- Calls from the host ---------------------------------------------------------------------

	/** Call once the link is open. The handshake starts from {@link #tick} once the link is quiet. */
	public CoreOutput connect(long monotonicMs, long wallMs) {
		check(mLib.shimmer_protocol_connect(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/** Bytes received from the device, in the order they arrived. */
	public CoreOutput receive(byte[] bytes, long monotonicMs, long wallMs) {
		check(mLib.shimmer_protocol_receive(protocol(), bytes, bytes.length, monotonicMs, wallMs));
		return drain();
	}

	/** Starts the handshake once the link is quiet, and fires a command timeout if one is due. */
	public CoreOutput tick(long monotonicMs, long wallMs) {
		check(mLib.shimmer_protocol_tick(protocol(), monotonicMs, wallMs));
		return drain();
	}

	public CoreOutput startStreaming(long monotonicMs, long wallMs) {
		check(mLib.shimmer_protocol_start_streaming(protocol(), monotonicMs, wallMs));
		return drain();
	}

	public CoreOutput stopStreaming(long monotonicMs, long wallMs) {
		check(mLib.shimmer_protocol_stop_streaming(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/** The host lost the link. The protocol then stays {@link State#DISCONNECTED}. */
	public CoreOutput linkLost(String reason, long monotonicMs, long wallMs) {
		check(mLib.shimmer_protocol_link_lost(protocol(), reason, monotonicMs, wallMs));
		return drain();
	}

	// --- Queries -----------------------------------------------------------------------------------

	public State getState() {
		int state = mLib.shimmer_protocol_state(protocol());
		check(state);
		return STATES[state];
	}

	/**
	 * When the host should next call {@link #tick}, on the monotonic clock, or Long.MAX_VALUE if
	 * nothing is pending (as LogAndStreamProtocol).
	 */
	public long nextDeadline() {
		long deadline = mLib.shimmer_protocol_next_deadline(protocol());
		return deadline < 0 ? Long.MAX_VALUE : deadline;
	}

	/** The sampling rate in Hz, from the handshake; NaN before. */
	public double getSamplingRate() {
		return mLib.shimmer_protocol_sampling_rate(protocol());
	}

	/**
	 * The columns of every sample, in the order of {@link CoreEvent#values}; known from the
	 * INITIALISED event on, and fixed from then on. Empty before.
	 */
	public List<CoreChannel> getChannels() {
		return mChannels;
	}

	/** Where a channel is in {@link CoreEvent#values}, or -1. */
	public int channelIndex(String name, CoreChannel.Format format) {
		for (int i = 0; i < mChannels.size(); i++) {
			CoreChannel c = mChannels.get(i);
			if (c.name.equals(name) && c.format == format) {
				return i;
			}
		}
		return -1;
	}

	/** Frees the core's protocol. Further calls throw IllegalStateException; closing again does nothing. */
	@Override
	public void close() {
		if (mProtocol != null) {
			mLib.shimmer_protocol_free(mProtocol);
			mProtocol = null;
		}
	}

	// --- Internals ---------------------------------------------------------------------------------

	private Pointer protocol() {
		if (mProtocol == null) {
			throw new IllegalStateException("this LogAndStreamProtocolCore is closed");
		}
		return mProtocol;
	}

	private static void check(int code) {
		if (code == NativeCore.ERROR_INTERNAL) {
			throw new IllegalStateException("the protocol core failed internally; this protocol can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the protocol core refused the call (" + code + ")");
		}
	}

	/** Everything the last call produced: every write, then every event. */
	private CoreOutput drain() {
		Pointer p = protocol();
		IntByReference len = new IntByReference();
		List<byte[]> writes = new ArrayList<byte[]>();
		for (Pointer w = mLib.shimmer_protocol_next_write(p, len); w != null; w = mLib.shimmer_protocol_next_write(p, len)) {
			writes.add(w.getByteArray(0, len.getValue()));
		}
		List<CoreEvent> events = new ArrayList<CoreEvent>();
		for (int kind = mLib.shimmer_protocol_next_event(p); kind != NativeCore.EVENT_NONE; kind = mLib.shimmer_protocol_next_event(p)) {
			events.add(event(p, kind, len));
		}
		return new CoreOutput(writes, events);
	}

	private CoreEvent event(Pointer p, int kind, IntByReference len) {
		switch (kind) {
		case NativeCore.EVENT_STATE_CHANGED:
			return new CoreEvent(CoreEvent.Type.STATE_CHANGED, STATES[mLib.shimmer_protocol_event_state(p)], null, null, null);
		case NativeCore.EVENT_INITIALISED:
			mChannels = readChannels(p);
			return new CoreEvent(CoreEvent.Type.INITIALISED, null, text(mLib.shimmer_protocol_event_text(p)), null, null);
		case NativeCore.EVENT_SAMPLE:
			Pointer values = mLib.shimmer_protocol_event_values(p, len);
			double[] v = values.getDoubleArray(0, len.getValue());
			Pointer packet = mLib.shimmer_protocol_event_packet(p, len);
			return new CoreEvent(CoreEvent.Type.SAMPLE, null, null, v, packet.getByteArray(0, len.getValue()));
		case NativeCore.EVENT_ERROR:
			return new CoreEvent(CoreEvent.Type.ERROR, null, text(mLib.shimmer_protocol_event_text(p)), null, null);
		case NativeCore.EVENT_DISCARDED:
			return new CoreEvent(CoreEvent.Type.DISCARDED, null, text(mLib.shimmer_protocol_event_text(p)), null, null);
		case NativeCore.EVENT_LINK_LOST:
			return new CoreEvent(CoreEvent.Type.LINK_LOST, null, text(mLib.shimmer_protocol_event_text(p)), null, null);
		default:
			throw new IllegalStateException("unknown event kind " + kind + " from the protocol core");
		}
	}

	private List<CoreChannel> readChannels(Pointer p) {
		int count = mLib.shimmer_protocol_channel_count(p);
		List<CoreChannel> channels = new ArrayList<CoreChannel>(count);
		for (int i = 0; i < count; i++) {
			CoreChannel.Format format = mLib.shimmer_protocol_channel_format(p, i) == 0 ? CoreChannel.Format.CALIBRATED
					: CoreChannel.Format.RAW;
			channels.add(new CoreChannel(text(mLib.shimmer_protocol_channel_name(p, i)), format,
					text(mLib.shimmer_protocol_channel_units(p, i))));
		}
		return Collections.unmodifiableList(channels);
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
