package com.shimmerresearch.hostcore.logandstream;

import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.Reconnector;
import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * What to send to a Shimmer3 or Shimmer3R once reconnected, to put back what was running when the
 * link was lost (C ABI 33), as {@link #plan} says once a {@link Reconnector} has the link back: the
 * C ABI's SHIMMER_LOGANDSTREAM_STREAM_RESUME_* codes, in their order.
 */
public enum StreamResumeAction {
	/** Nothing: it was not streaming, or it still is. */
	NONE,
	/** Start streaming ({@link LogAndStreamProtocol#startStreaming}). */
	START_STREAMING,
	/**
	 * Start streaming and logging ({@link LogAndStreamProtocol#startStreamingAndLogging}): it was
	 * doing both, and the status read once back says the log ended too.
	 */
	START_STREAMING_AND_LOGGING;

	/**
	 * What to send to a Shimmer3 or Shimmer3R once reconnected, to put back what was running when the
	 * link was lost. The firmware stops the stream on a lost link and leaves an SD log running
	 * (log-and-stream-common Comms/shimmer_bt_uart.c, Sensing/shimmer_sensing.c), so a stream comes
	 * back as a stream, and as a stream and a log only when the status read once back says the log
	 * ended too. Without a status a second log is never started on a guess, and a log running on its
	 * own is left to run. A Verisense has no SD log in this sense: pass false for it.
	 *
	 * @param streamingBefore whether it was streaming to this host when the link was lost
	 * @param sdLoggingBefore whether it was logging to its SD card then
	 * @param streamingAfter whether it is streaming, as the status read once back says; null for unknown
	 * @param sdLoggingAfter whether it is logging, as that status says; null for unknown (both null: no status)
	 */
	public static StreamResumeAction plan(boolean streamingBefore, boolean sdLoggingBefore, Boolean streamingAfter,
			Boolean sdLoggingAfter) {
		int code = NativeLibrary.Holder.LIB.shimmer_host_core_logandstream_plan_stream_resume(streamingBefore ? 1 : 0,
				sdLoggingBefore ? 1 : 0, known(streamingAfter), known(sdLoggingAfter));
		if (code < 0 || code >= values().length) {
			throw new IllegalStateException("unknown stream resume " + code + " from the shimmer-host-core library");
		}
		return values()[code];
	}

	/**
	 * As {@link #plan(boolean, boolean, Boolean, Boolean)}, from the {@link Event.Type#STATUS} read
	 * once back ({@link LogAndStreamProtocol#readStatus}); null for none.
	 */
	public static StreamResumeAction plan(boolean streamingBefore, boolean sdLoggingBefore, DeviceStatus statusAfter) {
		return statusAfter == null ? plan(streamingBefore, sdLoggingBefore, null, null)
				: plan(streamingBefore, sdLoggingBefore, statusAfter.streaming, statusAfter.sdLogging);
	}

	private static int known(Boolean value) {
		return value == null ? -1 : value ? 1 : 0;
	}
}
