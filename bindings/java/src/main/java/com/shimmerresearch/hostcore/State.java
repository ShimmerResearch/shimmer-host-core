package com.shimmerresearch.hostcore;

/**
 * A link's state, as every family's protocol and session reports it in its
 * {@link Event.Type#STATE_CHANGED} events: the C ABI's SHIMMER_STATE_* codes, in their order.
 */
public enum State {
	DISCONNECTED, CONNECTING, READY, STARTING, STREAMING, STOPPING, FAILED,
	/**
	 * The data-rate test is running
	 * ({@link com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol#startDataRateTest}).
	 */
	TESTING,
	/**
	 * A configuration is being written and read back
	 * ({@link com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol#setSamplingRate}).
	 */
	CONFIGURING,
	/**
	 * The factory test is running
	 * ({@link com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol#startFactoryTest}).
	 */
	FACTORY_TESTING,
	/**
	 * An SD file is downloading ({@link com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol#sdDownload}).
	 */
	TRANSFERRING
}
