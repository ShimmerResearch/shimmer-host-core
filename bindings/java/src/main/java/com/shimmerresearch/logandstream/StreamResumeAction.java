package com.shimmerresearch.logandstream;

/**
 * What to send to a Shimmer3 or Shimmer3R once reconnected, to put back what was running when the
 * link was lost (C ABI 33), as {@link Reconnector#planStreamResume} says: the C ABI's
 * SHIMMER_STREAM_RESUME_* codes, in their order.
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
	START_STREAMING_AND_LOGGING
}
