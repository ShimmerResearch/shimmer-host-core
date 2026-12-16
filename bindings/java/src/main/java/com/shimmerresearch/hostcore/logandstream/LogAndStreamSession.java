package com.shimmerresearch.hostcore.logandstream;

import java.util.Collections;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.RejectedExecutionException;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.ScheduledFuture;
import java.util.concurrent.ThreadFactory;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
import java.util.function.Function;
import java.util.function.LongSupplier;

import com.shimmerresearch.hostcore.Channel;
import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.Output;
import com.shimmerresearch.hostcore.State;

/**
 * Runs a {@link LogAndStreamProtocol} for an application, so that a transport only moves
 * bytes.
 * <p>
 * Every call into the protocol happens on one thread, so the protocol needs no lock, and a
 * {@link #TICK_MS} timer drives its timeouts. Events reach the {@link Listener} in order on a
 * second thread, so a slow listener (a plot, a file) never holds up the bytes arriving.
 * <p>
 * A transport needs only this: open the link, call {@link #connect()}, pass every notification
 * to {@link #onBytes}, report a lost link with {@link #onLinkLost}, and implement
 * {@link Transport#write}. Any thread may call this class. {@link #close()} it when done: that
 * also frees the protocol.
 */
public final class LogAndStreamSession implements AutoCloseable {

	/** The link to the device. */
	public interface Transport {
		/**
		 * Sends one write to the device, without waiting for a response. Called on the host's
		 * protocol thread, one write at a time and in order.
		 */
		void write(byte[] bytes) throws Exception;

		/**
		 * Whether the session keeps the link awake while it is quiet
		 * ({@link LogAndStreamProtocol#setKeepAlive}): true for a byte stream (Bluetooth Classic, USB),
		 * which slows when left quiet; a BLE link, which does not, returns false.
		 */
		default boolean keepAlive() {
			return true;
		}

		/**
		 * Whether the session writes to the device every 2 s while streaming
		 * ({@link LogAndStreamProtocol#setStreamKeepAlive}): true for an Android Bluetooth Classic
		 * link, which Android puts into sniff mode once the phone has written nothing for 5 s; false
		 * for any other link.
		 */
		default boolean streamKeepAlive() {
			return false;
		}

		/**
		 * Whether a Shimmer3R's first command waits for the link's quiet spell
		 * ({@link LogAndStreamProtocol#setFirstStreamQuiet}): true for a BLE link on macOS, which
		 * reads the device's name by itself and gets no answer from a Shimmer3R that is streaming
		 * hard; false for any other link.
		 */
		default boolean firstStreamQuiet() {
			return false;
		}
	}

	/** Receives the protocol's events, in order, on the host's event thread. */
	public interface Listener {
		void onEvent(Event event);
	}

	public static final long TICK_MS = 20;

	private final LogAndStreamProtocol mProtocol = new LogAndStreamProtocol();
	private final Transport mTransport;
	private final Listener mListener;
	private final LongSupplier mMonotonicMs;
	private final LongSupplier mWallMs;
	private final ScheduledExecutorService mProtocolThread;
	private final ExecutorService mEventThread;
	private ScheduledFuture<?> mTicker;
	/** The protocol thread itself, so that {@link #query} from it runs at once. */
	private volatile Thread mProtocolThreadItself;

	// Copies for other threads, refreshed after every call into the protocol.
	private volatile State mState = State.DISCONNECTED;
	private volatile double mSamplingRate = Double.NaN;
	private volatile List<Channel> mChannels = Collections.emptyList();
	private volatile byte[] mConfiguration = new byte[0];
	private volatile byte[] mCalibrationDump = null;
	private volatile List<RewrittenRange> mConfigRewrittenRanges = Collections.emptyList();
	private volatile DeviceIdentity mDeviceIdentity = null;
	private volatile String mMacAddress = null;
	private volatile List<Calibration> mCalibrations = Collections.emptyList();
	private volatile List<CalibrationWarning> mCalibrationWarnings = Collections.emptyList();
	private volatile Boolean mEventChannel = null;
	private volatile Boolean mAudio = null;
	private volatile Timeline mTimeline = null;
	private volatile boolean mClosed = false;

	public LogAndStreamSession(Transport transport, Listener listener) {
		this(transport, listener, LogAndStreamProtocol::monotonicNowMs, System::currentTimeMillis);
	}

	/** With the clocks given, for tests: monotonic milliseconds, and wall-clock milliseconds. */
	public LogAndStreamSession(Transport transport, Listener listener, LongSupplier monotonicMs, LongSupplier wallMs) {
		mTransport = transport;
		mListener = listener;
		mMonotonicMs = monotonicMs;
		mWallMs = wallMs;
		mProtocol.setKeepAlive(transport.keepAlive());
		mProtocol.setStreamKeepAlive(transport.streamKeepAlive());
		mProtocol.setFirstStreamQuiet(transport.firstStreamQuiet());
		ThreadFactory protocolThreads = daemon("LogAndStreamSession-protocol");
		mProtocolThread = Executors.newSingleThreadScheduledExecutor(r -> {
			Thread t = protocolThreads.newThread(r);
			mProtocolThreadItself = t;
			return t;
		});
		mEventThread = Executors.newSingleThreadExecutor(daemon("LogAndStreamSession-events"));
	}

	/** Call once the link is open. Starts the handshake and the timeout timer. */
	public void connect() {
		post(() -> {
			apply(mProtocol.connect(mMonotonicMs.getAsLong(), mWallMs.getAsLong()));
			mTicker = mProtocolThread.scheduleAtFixedRate(this::tick, TICK_MS, TICK_MS, TimeUnit.MILLISECONDS);
		});
	}

	/** Bytes from the device, in the order they arrived. The array is copied. */
	public void onBytes(byte[] bytes) {
		byte[] copy = bytes.clone();
		post(() -> apply(mProtocol.receive(copy, mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** The transport lost the link. The protocol ends DISCONNECTED. */
	public void onLinkLost(String reason) {
		post(() -> {
			stopTicker();
			apply(mProtocol.linkLost(reason, mMonotonicMs.getAsLong(), mWallMs.getAsLong()));
		});
	}

	public void startStreaming() {
		post(() -> apply(mProtocol.startStreaming(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	public void stopStreaming() {
		post(() -> apply(mProtocol.stopStreaming(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#setSamplingRate}. */
	public void setSamplingRate(double rateHz) {
		post(() -> apply(mProtocol.setSamplingRate(rateHz, mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#writeConfiguration}. */
	public void writeConfiguration(byte[] bytes) {
		final byte[] copy = bytes.clone();
		post(() -> apply(mProtocol.writeConfiguration(copy, mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#writeExgRegisters}. */
	public void writeExgRegisters(byte[] registers) {
		final byte[] copy = registers.clone();
		post(() -> apply(mProtocol.writeExgRegisters(copy, mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#writeCalibrationDump}. */
	public void writeCalibrationDump(byte[] dump) {
		final byte[] copy = dump.clone();
		post(() -> apply(mProtocol.writeCalibrationDump(copy, mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#writeCalibration}; the arrays are checked here, and copied. */
	public void writeCalibration(int sensorId, int range, double[] offset, double[] sensitivity, double[] alignment) {
		LogAndStreamProtocol.checkCalibration(offset, sensitivity, alignment);
		final double[] o = offset.clone();
		final double[] s = sensitivity.clone();
		final double[] a = alignment.clone();
		post(() -> apply(mProtocol.writeCalibration(sensorId, range, o, s, a, mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#readRealTimeClock}. */
	public void readRealTimeClock() {
		post(() -> apply(mProtocol.readRealTimeClock(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#setRealTimeClock}. */
	public void setRealTimeClock() {
		post(() -> apply(mProtocol.setRealTimeClock(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/**
	 * See {@link LogAndStreamProtocol#setRealTimeClockAt}: the clock set to {@code atMs}, milliseconds
	 * since the Unix epoch (C ABI 27).
	 *
	 * @throws IllegalArgumentException for a time before the epoch; nothing is sent
	 */
	public void setRealTimeClock(long atMs) {
		if (atMs < 0) {
			throw new IllegalArgumentException("setRealTimeClock(" + atMs + "): a time is milliseconds since the Unix epoch, from 0");
		}
		post(() -> apply(mProtocol.setRealTimeClockAt(atMs, mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/**
	 * See {@link LogAndStreamProtocol#setAutoClock} (C ABI 27): false keeps the library from setting the
	 * device's clock on its own, at the handshake and before a logging start. Call it before
	 * {@link #connect} for the handshake to leave the clock alone.
	 */
	public void setAutoClock(boolean on) {
		post(() -> mProtocol.setAutoClock(on));
	}

	/**
	 * See {@link LogAndStreamProtocol#setKeepAlive} (C ABI 38): whether the library keeps a quiet READY
	 * link awake with a status read. The transport's {@link Transport#keepAlive} to begin with.
	 */
	public void setKeepAlive(boolean on) {
		post(() -> mProtocol.setKeepAlive(on));
	}

	/**
	 * See {@link LogAndStreamProtocol#setStreamKeepAlive} (C ABI 39): whether the library writes to
	 * the device every 2 s while streaming. The transport's {@link Transport#streamKeepAlive} to
	 * begin with.
	 */
	public void setStreamKeepAlive(boolean on) {
		post(() -> mProtocol.setStreamKeepAlive(on));
	}

	/**
	 * See {@link LogAndStreamProtocol#setFirstStreamQuiet} (C ABI 40): whether a Shimmer3R's first
	 * stream waits for the link's quiet spell. The transport's {@link Transport#firstStreamQuiet} to
	 * begin with.
	 */
	public void setFirstStreamQuiet(boolean on) {
		post(() -> mProtocol.setFirstStreamQuiet(on));
	}

	/**
	 * See {@link LogAndStreamProtocol#setSensorClockTime} (C ABI 32): true gives a stream the RealTime
	 * channel, each sample's time on the device's clock in ms since 1970. Call it before
	 * {@link #connect}, and read the clock ({@link #readRealTimeClock}) before a stream to anchor it;
	 * {@link #getTimeline()} then says how the stream was placed.
	 */
	public void setSensorClockTime(boolean on) {
		post(() -> mProtocol.setSensorClockTime(on));
	}

	/**
	 * See {@link LogAndStreamProtocol#setHandshakeCrcMode} (C ABI 28): the checksum mode the handshake
	 * turns on, 0, 1 (the default) or 2. Call it before {@link #connect}, in place of a
	 * {@link LogAndStreamProtocol#setCrcMode} after it.
	 *
	 * @throws IllegalArgumentException for a mode other than 0, 1 or 2; nothing is changed
	 */
	public void setHandshakeCrcMode(int mode) {
		LogAndStreamProtocol.checkHandshakeCrcMode(mode);
		post(() -> mProtocol.setHandshakeCrcMode(mode));
	}

	/** See {@link LogAndStreamProtocol#inquire} (C ABI 27). */
	public void inquire() {
		post(() -> apply(mProtocol.inquire(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#readConfiguration} (C ABI 34). */
	public void readConfiguration() {
		post(() -> apply(mProtocol.readConfiguration(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#readCalibrationDump} (C ABI 27). */
	public void readCalibrationDump() {
		post(() -> apply(mProtocol.readCalibrationDump(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#startLogging}. */
	public void startLogging() {
		post(() -> apply(mProtocol.startLogging(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#stopLogging}. */
	public void stopLogging() {
		post(() -> apply(mProtocol.stopLogging(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/**
	 * See {@link LogAndStreamProtocol#startFactoryTest}: the everything and chips suites write a test
	 * file to the device's SD card, and delete it.
	 */
	public void startFactoryTest(int suite) {
		post(() -> apply(mProtocol.startFactoryTest(suite, mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#readBluetoothModuleVersion}. */
	public void readBluetoothModuleVersion() {
		post(() -> apply(mProtocol.readBluetoothModuleVersion(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#toggleLed}. */
	public void toggleLed() {
		post(() -> apply(mProtocol.toggleLed(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#updateSdLogConfig}. */
	public void updateSdLogConfig() {
		post(() -> apply(mProtocol.updateSdLogConfig(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#sdFreeSpace}; its result comes as an SD_RESULT event. */
	public void sdFreeSpace() {
		post(() -> apply(mProtocol.sdFreeSpace(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#sdListDirectory}. */
	public void sdListDirectory(String path, int start) {
		post(() -> apply(mProtocol.sdListDirectory(path, start, mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#sdFileInfo}. */
	public void sdFileInfo(String path) {
		post(() -> apply(mProtocol.sdFileInfo(path, mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#sdDelete}. */
	public void sdDelete(String path) {
		post(() -> apply(mProtocol.sdDelete(path, mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#sdDownload}; its bytes come as SD_DATA events, then its SD_RESULT. */
	public void sdDownload(String path, long offset) {
		post(() -> apply(mProtocol.sdDownload(path, offset, mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#sdAbort}. */
	public void sdAbort() {
		post(() -> apply(mProtocol.sdAbort(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#readNames}; its result comes as a NAMES_RESULT event. */
	public void readNames() {
		post(() -> apply(mProtocol.readNames(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#writeNames}. */
	public void writeNames(Names names) {
		post(() -> apply(mProtocol.writeNames(names, mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#restoreStockNames}. */
	public void restoreStockNames() {
		post(() -> apply(mProtocol.restoreStockNames(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#setRebootOnDisconnect}; its result comes as a COMMAND_RESULT event. */
	public void setRebootOnDisconnect(boolean arm) {
		post(() -> apply(mProtocol.setRebootOnDisconnect(arm, mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#probeEventChannel}; its result comes as an EVENT_STREAM_RESULT event. */
	public void probeEventChannel() {
		post(() -> apply(mProtocol.probeEventChannel(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/**
	 * See {@link LogAndStreamProtocol#setEventStream}; its result comes as an EVENT_STREAM_RESULT
	 * event, and the records as EVENT_RECORD events.
	 */
	public void setEventStream(boolean enabled) {
		post(() -> apply(mProtocol.setEventStream(enabled, mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#readEventChannelStatus}; the status comes as an EVENT_CHANNEL_STATUS event. */
	public void readEventChannelStatus() {
		post(() -> apply(mProtocol.readEventChannelStatus(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#probeAudio}; its result comes as an AUDIO_SUPPORT event. */
	public void probeAudio() {
		post(() -> apply(mProtocol.probeAudio(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#readAudioStatus}; the status comes as an AUDIO_STATUS event. */
	public void readAudioStatus() {
		post(() -> apply(mProtocol.readAudioStatus(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#readBattery}. */
	public void readBattery() {
		post(() -> apply(mProtocol.readBattery(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#readStatus}. */
	public void readStatus() {
		post(() -> apply(mProtocol.readStatus(mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/** See {@link LogAndStreamProtocol#startDataRateTest}. */
	public void startDataRateTest(int durationMs) {
		post(() -> apply(mProtocol.startDataRateTest(durationMs, mMonotonicMs.getAsLong(), mWallMs.getAsLong())));
	}

	/**
	 * Stops both threads and frees the protocol. Events already queued are still delivered;
	 * nothing reaches the protocol afterwards. Does not close the transport.
	 */
	@Override
	public void close() {
		if (mClosed) {
			return;
		}
		mClosed = true;
		mProtocolThread.shutdownNow();
		boolean idle = false;
		try {
			// Only once no call into the protocol is in progress can it be freed.
			idle = mProtocolThread.awaitTermination(1, TimeUnit.SECONDS);
		} catch (InterruptedException e) {
			Thread.currentThread().interrupt();
		}
		if (idle) {
			mProtocol.close();
		}
		// Otherwise (close() called from the protocol thread itself, or a call that never ends) the
		// protocol is leaked rather than freed while it may still be in use.
		mEventThread.shutdown();
	}

	/**
	 * Asks the protocol something the session keeps no copy of, on the protocol thread between its
	 * other calls, and returns the answer: the name record ({@link LogAndStreamProtocol#getNames}), a
	 * name's limit, problem and preview, the stock names, an SD file's backup path, why the Bluetooth
	 * module may not be updated, a configuration to edit, or the firmware's checks made on one
	 * ({@link Configuration#applyFirmwareRules}). {@code question} only reads the
	 * protocol: a call that sends something would leave its writes unsent and its events undelivered.
	 * From the protocol thread itself it runs at once.
	 *
	 * @throws IllegalStateException if the session is closed, or the protocol thread has not answered
	 *                               within 5 s
	 */
	public <T> T query(Function<LogAndStreamProtocol, T> question) {
		if (Thread.currentThread() == mProtocolThreadItself) {
			return question.apply(mProtocol);
		}
		if (mClosed) {
			throw new IllegalStateException("the session is closed");
		}
		java.util.concurrent.Future<T> answer;
		try {
			answer = mProtocolThread.submit(() -> question.apply(mProtocol));
		} catch (RejectedExecutionException closed) {
			throw new IllegalStateException("the session is closed");
		}
		try {
			return answer.get(5, TimeUnit.SECONDS);
		} catch (InterruptedException e) {
			Thread.currentThread().interrupt();
			throw new IllegalStateException("interrupted while asking the protocol");
		} catch (TimeoutException e) {
			// A question not yet begun is not left to run with nobody to take its answer.
			answer.cancel(false);
			if (mClosed) {
				throw new IllegalStateException("the session is closed");
			}
			throw new IllegalStateException("the protocol thread did not answer within 5 s");
		} catch (java.util.concurrent.ExecutionException e) {
			Throwable cause = e.getCause();
			if (cause instanceof RuntimeException) {
				throw (RuntimeException) cause;
			}
			throw new IllegalStateException(cause);
		}
	}

	public State getState() {
		return mState;
	}

	public double getSamplingRate() {
		return mSamplingRate;
	}

	/** See {@link LogAndStreamProtocol#getChannels()}: known from INITIALISED on. */
	public List<Channel> getChannels() {
		return mChannels;
	}

	/** See {@link LogAndStreamProtocol#getConfiguration()}; a copy. */
	public byte[] getConfiguration() {
		return mConfiguration.clone();
	}

	/** See {@link LogAndStreamProtocol#getCalibrationDump()}; a copy, null until a whole dump is held. */
	public byte[] getCalibrationDump() {
		byte[] dump = mCalibrationDump;
		return dump == null ? null : dump.clone();
	}

	/** See {@link LogAndStreamProtocol#getConfigRewrittenRanges()}. */
	public List<RewrittenRange> getConfigRewrittenRanges() {
		return mConfigRewrittenRanges;
	}

	/** See {@link LogAndStreamProtocol#getDeviceIdentity()}. */
	public DeviceIdentity getDeviceIdentity() {
		return mDeviceIdentity;
	}

	/** See {@link LogAndStreamProtocol#getMacAddress()}. */
	public String getMacAddress() {
		return mMacAddress;
	}

	/** See {@link LogAndStreamProtocol#getCalibrations()}: as of the handshake or the last write. */
	public List<Calibration> getCalibrations() {
		return mCalibrations;
	}

	/**
	 * See {@link LogAndStreamProtocol#getCalibrationWarnings()} (C ABI 30): as of the handshake or
	 * the last write, kept with {@link #getCalibrations()}.
	 */
	public List<CalibrationWarning> getCalibrationWarnings() {
		return mCalibrationWarnings;
	}

	/**
	 * See {@link LogAndStreamProtocol#getTimeline()} (C ABI 32): how the stream's RealTime values were
	 * placed, as of the last call into the protocol, and null when the protocol's is.
	 */
	public Timeline getTimeline() {
		return mTimeline;
	}

	/** See {@link LogAndStreamProtocol#getEventChannel()}: null until the device has been asked. */
	public Boolean getEventChannel() {
		return mEventChannel;
	}

	/** See {@link LogAndStreamProtocol#getAudio()}: null until the device has been asked. */
	public Boolean getAudio() {
		return mAudio;
	}

	// --- On the protocol thread ----------------------------------------------------------------

	private void tick() {
		long now = mMonotonicMs.getAsLong();
		if (now >= mProtocol.nextDeadline()) {
			apply(mProtocol.tick(now, mWallMs.getAsLong()));
		}
	}

	private void apply(Output out) {
		List<Event> events = out.getEvents();
		for (byte[] write : out.getWrites()) {
			try {
				mTransport.write(write);
			} catch (Exception e) {
				// The command's timeout reports the consequence; this says why.
				events = withError(events, "write failed: " + e.getMessage());
			}
		}
		mState = mProtocol.getState();
		mSamplingRate = mProtocol.getSamplingRate();
		mChannels = mProtocol.getChannels();
		mConfiguration = mProtocol.getConfiguration();
		mCalibrationDump = mProtocol.getCalibrationDump();
		mConfigRewrittenRanges = mProtocol.getConfigRewrittenRanges();
		mDeviceIdentity = mProtocol.getDeviceIdentity();
		mMacAddress = mProtocol.getMacAddress();
		mEventChannel = mProtocol.getEventChannel();
		mAudio = mProtocol.getAudio();
		mTimeline = mProtocol.getTimeline();
		for (Event e : events) {
			// Listed again when the handshake or a write has read them, not with every packet.
			if (e.type == Event.Type.INITIALISED || e.type == Event.Type.CONFIGURATION_RESULT) {
				mCalibrations = Collections.unmodifiableList(mProtocol.getCalibrations());
				mCalibrationWarnings = mProtocol.getCalibrationWarnings();
				break;
			}
		}
		if (events.isEmpty()) {
			return;
		}
		final List<Event> toDeliver = events;
		try {
			mEventThread.execute(() -> {
				for (Event e : toDeliver) {
					try {
						mListener.onEvent(e);
					} catch (RuntimeException listenerFailed) {
						// One failing listener call must not stop the events after it.
						listenerFailed.printStackTrace();
					}
				}
			});
		} catch (RejectedExecutionException closed) {
			// close() was called.
		}
	}

	private static List<Event> withError(List<Event> events, String message) {
		List<Event> more = new java.util.ArrayList<Event>(events);
		more.add(new Event(Event.Type.ERROR, null, message, null, null));
		return more;
	}

	private void stopTicker() {
		if (mTicker != null) {
			mTicker.cancel(false);
			mTicker = null;
		}
	}

	private void post(Runnable task) {
		if (mClosed) {
			return;
		}
		try {
			mProtocolThread.execute(task);
		} catch (RejectedExecutionException closed) {
			// close() raced with this call.
		}
	}

	private static ThreadFactory daemon(String name) {
		return r -> {
			Thread t = new Thread(r, name);
			t.setDaemon(true);
			return t;
		};
	}
}
