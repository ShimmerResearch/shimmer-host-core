package com.shimmerresearch.hostcore.capture;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.TimeUnit;
import java.util.function.Consumer;
import java.util.function.Function;
import java.util.function.Predicate;

import com.shimmerresearch.hostcore.Channel;
import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.Setting;
import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.logandstream.Calibration;
import com.shimmerresearch.hostcore.logandstream.CalibrationWarning;
import com.shimmerresearch.hostcore.logandstream.Configuration;
import com.shimmerresearch.hostcore.logandstream.DataRate;
import com.shimmerresearch.hostcore.logandstream.DeviceIdentity;
import com.shimmerresearch.hostcore.logandstream.DeviceStatus;
import com.shimmerresearch.hostcore.logandstream.EventRecord;
import com.shimmerresearch.hostcore.logandstream.EventStreamResult;
import com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol;
import com.shimmerresearch.hostcore.logandstream.LogAndStreamSession;
import com.shimmerresearch.hostcore.logandstream.NamesResult;
import com.shimmerresearch.hostcore.logandstream.SdResult;
import com.shimmerresearch.hostcore.logandstream.StreamResumeAction;

/**
 * One device in the app: the binding's {@link LogAndStreamSession} over a {@link CaptureLink}, and
 * the latest of everything it reported, for the figures, the plot and the files. No Android views
 * here, so that the check runs it as the app does.
 * <p>
 * The session's commands return nothing; their results come as events. So each command here posts
 * one and waits for its result, blocking: call them off the main thread. One that cannot finish
 * (the link lost, the protocol failed, no answer in time) returns false or null, logged as an error
 * and counted. Events arrive on the session's event thread; the device keeps what they say behind
 * its own lock, and never calls the session while holding it.
 */
final class Device implements LogAndStreamSession.Listener {

	/**
	 * Hears what the device logs and every sample, on the session's event thread (or the caller's),
	 * sometimes under the device's lock: it queues what it hears, and calls nothing of the device's.
	 */
	interface Listener {
		void onLog(LogEntry entry);

		void onSample(double[] values);

		/**
		 * An event marker to draw on the plot, while the device streams: a button or TTL edge or a
		 * loss of edges, at its time on the plot's time axis (the device's Timestamp, in ms), with
		 * the library's words for it and its input.
		 */
		default void onMarker(double timeMs, String label, int channel) {
		}
	}

	/** How long the handshake may take. */
	static final long HANDSHAKE_MS = 30000;
	/** A command's answer. */
	static final long STEP_MS = 10000;
	/** A write: written, read back and taken in. */
	static final long WRITE_MS = 20000;
	/** The SD card's free space, which the device reads off the card. */
	static final long SD_FREE_SPACE_MS = 30000;
	/** Each factory test suite's time, with 10 s more for its report to finish. */
	static final long[] FACTORY_TEST_MS = { 100000, 55000, 70000, 130000 };
	/** The sampling rates the shortcut offers (bindings/CAPTURE.md, Commands). */
	static final double[] SAMPLING_RATES = { 51.2, 102.4, 128, 204.8, 256, 512, 1024 };
	private static final int READ_BT_VERSION = 0xA1;
	private static final int TOGGLE_LED = 0x06;
	private static final int UPD_SDLOG_CFG = 0x9C;
	/** The opcode a read of the whole configuration memory ends under (C ABI 34). */
	private static final int READ_CONFIGURATION = 0x8E;

	/** The app's clock, in seconds: arrival times and the figures' windows. */
	static double now() {
		return System.nanoTime() / 1e9;
	}

	/** A command waiting for its result. */
	private static final class Waiter {
		final Predicate<Event> done;
		final CountDownLatch latch = new CountDownLatch(1);
		volatile Event result;
		volatile String failed;

		Waiter(Predicate<Event> done) {
			this.done = done;
		}
	}

	final String name;
	final CaptureLink link;
	private final Listener mListener;
	private final Object mLock = new Object();
	private final DeviceFigures mF = new DeviceFigures();
	private final List<Waiter> mWaiters = new ArrayList<Waiter>();
	private volatile LogAndStreamSession mSession;
	private ReceptionStats mStats = new ReceptionStats(Double.NaN, now());
	private List<Channel> mChannels = Collections.emptyList();
	private int mTimestamp = -1;
	/** The raw Timestamp's index, which the event markers are placed from. */
	private int mRawTimestamp = -1;
	/** The latest sample's raw Timestamp and its calibrated one (ms), while streaming; -1 before the stream's first. */
	private long mLatestTimestamp = -1;
	private double mLatestMs;
	private int mArrival = -1;
	private int mPrr = -1;
	private int mBattery = -1;
	private Recording mRecording;
	private ClockDrift mDrift;
	private ScheduledExecutorService mDriftTimer;
	private int mBusy;
	private boolean mClockBusy;
	private boolean mDisconnecting;
	private boolean mReleased;
	private long mSteadyBytes = -1;
	private long mSteadyElapsedMs;
	private volatile ModuleUpdate mModuleUpdate;
	private volatile Consumer<Event> mTap;
	private final EventMarkers mMarkers = new EventMarkers();
	/** Hears a link that dropped once connected; null for none. */
	private volatile Dropped mDropped;
	/** The handshake has finished: a session that ends from now on is a connection lost. */
	private boolean mConnectedOnce;
	/** The Bluetooth module's update has run on this connection: a drop from then on is the update's own. */
	private boolean mModuleUpdated;
	/** What a stream that ended with its link was doing, kept from the state's change until the session ends. */
	private AutoReconnect.Before mAtDrop;

	Device(String name, CaptureLink link, Listener listener) {
		this.name = name;
		this.link = link;
		mListener = listener;
		mF.name = name;
		mF.link = link.describe();
	}

	/**
	 * Hears the link drop: a session that ended other than by Disconnect, once the device had
	 * connected (one that never finished its handshake has nothing to come back to), with why, what
	 * was running, and whether the Bluetooth module's update had run on the connection, which drops
	 * the link itself. Called once, on the session's event thread: it queues what it hears.
	 */
	interface Dropped {
		void onDropped(String reason, AutoReconnect.Before before, boolean moduleUpdate);
	}

	void onDropped(Dropped listener) {
		mDropped = listener;
	}

	/** The binding's session; null before {@link #connect}. */
	LogAndStreamSession session() {
		return mSession;
	}

	// --- Connecting -----------------------------------------------------------------------------

	/**
	 * Runs the handshake over the link, already open: whether the device is READY within 30 s. Once
	 * it is, the firmware is asked whether it has the event markers and records audio.
	 */
	boolean connect() {
		LogAndStreamSession session = new LogAndStreamSession(link, this);
		synchronized (mLock) {
			mSession = session;
			mF.connecting = true;
			mF.ended = false;
			mF.link = link.describe();
			mF.calibrationWarnings = Collections.emptyList();
			mDisconnecting = false;
		}
		say(LogEntry.Level.INFO, "connecting over " + link.describe());
		link.attach(session);
		Event ready = await("the handshake", e -> hardware() != null && session.getState() == State.READY, HANDSHAKE_MS,
				LogAndStreamSession::connect);
		synchronized (mLock) {
			mF.connecting = false;
			if (ready == null) {
				mF.ended = true;
			} else {
				mConnectedOnce = true;
			}
		}
		if (ready == null) {
			release();
			return false;
		}
		probe();
		return true;
	}

	/**
	 * Asks the firmware, once at READY, whether it records audio and whether it has the event markers
	 * (bindings/CAPTURE.md, Event markers and audio recording); neither changes the device. What each
	 * said is in the figures, and a view that holds a configuration takes it afresh, as they decide
	 * which settings the device has. Over Bluetooth only, which every link of this app is.
	 */
	private void probe() {
		await("ask whether the firmware records audio", e -> e.type == Event.Type.AUDIO_SUPPORT, STEP_MS,
				LogAndStreamSession::probeAudio);
		await("ask whether the firmware has the event markers", e -> e.type == Event.Type.EVENT_STREAM_RESULT, STEP_MS,
				LogAndStreamSession::probeEventChannel);
		synchronized (mLock) {
			mF.probes++;
		}
	}

	/**
	 * Closes the session and the link of a session that has ended, once: one that ended on its own
	 * (the link was lost, or the module's update finished) holds them until this. On the worker.
	 */
	void release() {
		LogAndStreamSession session;
		synchronized (mLock) {
			if (mReleased || !mF.ended) {
				return;
			}
			mReleased = true;
			session = mSession;
		}
		if (session != null) {
			session.close();
		}
		link.close();
	}

	/** Stops a stream, tells the protocol the link is gone, and closes the session and the link. */
	void disconnect() {
		LogAndStreamSession session;
		synchronized (mLock) {
			if (mReleased) {
				return;
			}
			mReleased = true;
			mDisconnecting = true;
			session = mSession;
		}
		ModuleUpdate update = mModuleUpdate;
		if (update != null) {
			update.cancel();
		}
		if (session != null && session.getState() == State.STREAMING) {
			await("the stream to stop", e -> e.type == Event.Type.STATE_CHANGED && e.state == State.READY, 2000,
					LogAndStreamSession::stopStreaming);
		}
		if (session != null) {
			session.onLinkLost("closed");
			waitFor(1, f -> !f.connected());
			session.close();
		}
		link.close();
		synchronized (mLock) {
			closeRecording("disconnected");
			endDrift("disconnected");
			mF.ended = true;
			mF.connecting = false;
			mF.state = State.DISCONNECTED;
		}
		failWaiters("disconnected");
		say(LogEntry.Level.INFO, "disconnected");
	}

	// --- Commands -------------------------------------------------------------------------------

	boolean readBattery() {
		return await("read battery", e -> e.type == Event.Type.BATTERY, STEP_MS, LogAndStreamSession::readBattery) != null;
	}

	boolean readStatus() {
		return await("read status", e -> e.type == Event.Type.STATUS, STEP_MS, LogAndStreamSession::readStatus) != null;
	}

	boolean startStreaming() {
		synchronized (mLock) {
			mStats = new ReceptionStats(mF.rateHz, now());
		}
		return await("start", e -> e.type == Event.Type.STATE_CHANGED && e.state == State.STREAMING, STEP_MS,
				LogAndStreamSession::startStreaming) != null;
	}

	boolean stopStreaming() {
		return await("stop", e -> e.type == Event.Type.STATE_CHANGED && e.state == State.READY, STEP_MS,
				LogAndStreamSession::stopStreaming) != null;
	}

	/**
	 * Puts back what was running when the link dropped, on this device, which is the same sensor
	 * connected again (bindings/CAPTURE.md, "Reconnecting automatically"). The status is read, and the
	 * library's plan from it ({@link StreamResumeAction#plan}) says what to start: the firmware
	 * stops the stream on a lost link and leaves an SD log running, so a stream is started again, and
	 * the log too only if the status says it ended with the link (the stream first, then the log,
	 * which the firmware takes while it streams: the binding's session has no command for both at
	 * once). A recording that was open was saved when the link dropped, and goes on in a new file in
	 * {@code folder} once the stream is back. What to tell the user. On the worker.
	 */
	String resume(AutoReconnect.Before before, File folder) {
		Event status = await("read status", e -> e.type == Event.Type.STATUS, STEP_MS, LogAndStreamSession::readStatus);
		if (status == null) {
			say(LogEntry.Level.WARNING, "could not read the sensor's status, so what it still does is not known");
		}
		StreamResumeAction action = StreamResumeAction.plan(before.streaming, before.sdLogging,
				status == null ? null : DeviceStatus.of(status));
		if (before.streaming && before.sdLogging && status == null) {
			say(LogEntry.Level.WARNING, "could not read whether the SD log is still running, so only the stream is restarted");
		}
		String line = AutoReconnect.resumeLine(action, before);
		if (line != null) {
			sayLine(line);
		}
		String told = "Reconnected to the sensor";
		String noRecording = "the CSV recording was closed when the link dropped, its file saved; start a new one once it streams";
		if (action != StreamResumeAction.NONE) {
			if (!startStreaming()) {
				if (before.recording) {
					say(LogEntry.Level.WARNING, noRecording);
				}
				return "Reconnected, but the stream did not restart";
			}
			// The status read at the reconnect said the sensor was not yet streaming: read again now.
			if (action == StreamResumeAction.START_STREAMING_AND_LOGGING) {
				startLogging();
			} else {
				readStatus();
			}
			told = "Reconnected and streaming again";
		}
		if (before.recording && figures().streaming()) {
			try {
				startRecording(folder);
				say(LogEntry.Level.INFO,
						"the CSV recording was closed when the link dropped, its file saved; recording goes on in a new file");
			} catch (IOException e) {
				say(LogEntry.Level.WARNING, "the CSV recording was closed when the link dropped, its file saved, and a new one did not open: "
						+ e.getMessage());
			}
		} else if (before.recording) {
			say(LogEntry.Level.WARNING, noRecording);
		}
		return told;
	}

	/** A line as the shared rules give it, "WARN " or "ERROR " before a warning or an error, at its level. */
	private void sayLine(String line) {
		if (line.startsWith("WARN ")) {
			say(LogEntry.Level.WARNING, line.substring(5));
		} else if (line.startsWith("ERROR ")) {
			say(LogEntry.Level.ERROR, line.substring(6));
		} else {
			say(LogEntry.Level.INFO, line);
		}
	}

	/** {@code set_sampling_rate}; the result's rate and message in the figures. Whether it was complete. */
	boolean setSamplingRate(double hz) {
		synchronized (mLock) {
			mF.configurationResult = "writing " + CsvFiles.number(hz) + " Hz";
		}
		return complete(await("write the sampling rate", e -> e.type == Event.Type.CONFIGURATION_RESULT, WRITE_MS,
				s -> s.setSamplingRate(hz)));
	}

	/** The device's configuration to edit, from what it holds; null before the handshake. Close it when done. */
	Configuration editConfiguration() {
		return query(LogAndStreamProtocol::editConfiguration);
	}

	/** The device's hardware, firmware and expansion board, as the handshake read them; null before. */
	DeviceIdentity identity() {
		LogAndStreamSession s = mSession;
		return s == null ? null : s.getDeviceIdentity();
	}

	/** The configuration the device holds. */
	byte[] deviceConfiguration() {
		LogAndStreamSession s = mSession;
		return s == null ? new byte[0] : s.getConfiguration();
	}

	/** The device's calibrations, each sensor and range, as the library last read them. */
	List<Calibration> calibrations() {
		LogAndStreamSession s = mSession;
		return s == null ? Collections.<Calibration>emptyList() : s.getCalibrations();
	}

	/**
	 * Read from device (bindings/CAPTURE.md, "The configuration"): reads the configuration again from
	 * the sensor, which replaces the copy the library holds, and says which bytes differ from that
	 * copy. A view that holds an edit takes it afresh, so unsaved edits go: the view asks first
	 * ({@link ConfigImage#readQuestion}). Nothing is written. The verdict, or null if the read did not
	 * finish. On the worker.
	 */
	ConfigImage.Verdict readConfiguration() {
		byte[] held = deviceConfiguration();
		if (!complete(await("read the configuration", commandResult(READ_CONFIGURATION), WRITE_MS,
				LogAndStreamSession::readConfiguration))) {
			return null;
		}
		ConfigImage.Verdict verdict = ConfigImage.read(held, deviceConfiguration());
		synchronized (mLock) {
			mF.configurationImage = verdict.text;
			// A view takes the configuration afresh, as after a write.
			mF.configurationWrites++;
		}
		sayLine(verdict.line());
		return verdict;
	}

	/**
	 * Writes configuration bytes (an edit's): the ExG registers first if they changed, which the chips
	 * take from their own command, then the configuration, read back. Whether both were complete.
	 */
	boolean writeConfiguration(byte[] bytes) {
		synchronized (mLock) {
			mF.configurationResult = "writing the configuration";
			mF.configurationImage = null;
		}
		byte[] held = deviceConfiguration();
		if (bytes.length >= 30 && held.length >= 30
				&& !Arrays.equals(Arrays.copyOfRange(bytes, 10, 30), Arrays.copyOfRange(held, 10, 30))) {
			byte[] registers = Arrays.copyOfRange(bytes, 10, 30);
			if (!complete(await("write the ExG registers", e -> e.type == Event.Type.CONFIGURATION_RESULT, WRITE_MS,
					s -> s.writeExgRegisters(registers)))) {
				return false;
			}
		}
		boolean written = complete(await("write the configuration", e -> e.type == Event.Type.CONFIGURATION_RESULT, WRITE_MS,
				s -> s.writeConfiguration(bytes)));
		if (written) {
			readBack(bytes);
		}
		return written;
	}

	/**
	 * A complete write's verdict: the configuration as the device now holds it, read back, against
	 * what was written, apart from the bytes the firmware rewrites ({@link ConfigImage#readBack}).
	 */
	private void readBack(byte[] written) {
		LogAndStreamSession s = mSession;
		if (s == null) {
			return;
		}
		ConfigImage.Verdict verdict = ConfigImage.readBack(written, s.getConfiguration(),
				ConfigImage.ranges(s.getConfigRewrittenRanges()));
		synchronized (mLock) {
			mF.configurationImage = verdict.text;
		}
		sayLine(verdict.line());
	}

	/**
	 * Save .bin: the working configuration image, which is the edit's bytes and not what the sensor
	 * holds, as a file in {@code folder}, named as a recording started now would be; its file.
	 */
	File saveConfigurationImage(File folder, byte[] bytes) throws IOException {
		String platform;
		String mac;
		synchronized (mLock) {
			platform = mF.hardware != null && mF.hardware.startsWith("Shimmer3R") ? "Shimmer3R" : "Shimmer3";
			mac = mF.macAddress;
		}
		File file = new File(folder, ConfigImage
				.name(CsvFiles.recordingFileName(platform, mac, System.currentTimeMillis(), java.util.TimeZone.getDefault())));
		if (!folder.isDirectory() && !folder.mkdirs()) {
			throw new IOException("cannot make " + folder);
		}
		try (OutputStream out = new FileOutputStream(file)) {
			out.write(bytes);
		}
		say(LogEntry.Level.INFO, ConfigImage.savedLine(file.getName(), bytes.length));
		return file;
	}

	/**
	 * Load .bin: a file's bytes as the working configuration image, to edit and write in the edit's
	 * place. Nothing reaches the device until Write. Close it when done.
	 *
	 * @throws IllegalArgumentException saying why, for a file of another length than this sensor's
	 *                                  configuration, or bytes the library does not take; logged
	 */
	Configuration loadConfigurationImage(String name, byte[] bytes) {
		byte[] held = deviceConfiguration();
		String problem = ConfigImage.problem(bytes.length, held.length);
		if (problem == null) {
			DeviceFigures now = figures();
			try {
				Configuration loaded = ExgCard.taker(identity(), now.eventChannel, now.audio).apply(bytes);
				say(LogEntry.Level.INFO, ConfigImage.loadedLine(name, bytes.length, Text.changedBytes(bytes, held)));
				return loaded;
			} catch (IllegalArgumentException e) {
				problem = e.getMessage();
			}
		}
		say(LogEntry.Level.ERROR, name + ": " + problem);
		throw new IllegalArgumentException(name + ": " + problem);
	}

	/** What Write found of an edit before writing it: the firmware's checks made, and whether to ask about raw audio. */
	static final class EditCheck {
		/** The bytes the firmware's own checks changed in the edit. */
		final int corrected;
		/** The edit's bytes after them: what to write. */
		final byte[] bytes;
		/** The bytes they change of the device's configuration. */
		final int changed;
		/** The edit keeps raw audio, which records speech, and the device's own configuration does not already: ask first. */
		final boolean speech;

		EditCheck(int corrected, byte[] bytes, int changed, boolean speech) {
			this.corrected = corrected;
			this.bytes = bytes;
			this.changed = changed;
			this.speech = speech;
		}
	}

	/**
	 * What Write does with an edit before it writes (bindings/CAPTURE.md, The configuration): the
	 * firmware's own checks made on it ({@code apply_firmware_rules}), so that what is written is
	 * what reads back, and whether its Audio Recording keeps raw audio where the device's own
	 * configuration does not already. Null, saying why, if the checks could not be made. The edit is
	 * not used after this returns.
	 */
	EditCheck checkEdit(Configuration edit) {
		Integer corrected;
		try {
			corrected = query(p -> edit.applyFirmwareRules(p));
		} catch (IllegalArgumentException refused) {
			say(LogEntry.Level.WARNING, "the firmware's checks: " + refused.getMessage());
			return null;
		}
		if (corrected == null) {
			say(LogEntry.Level.WARNING, "the firmware's checks: not connected");
			return null;
		}
		byte[] bytes = edit.getBytes();
		long mode = audioMode(edit);
		boolean speech = false;
		if (mode >= 0 && Configuration.audioModeRecordsSpeech((int) mode)) {
			try (Configuration own = editConfiguration()) {
				long held = own == null ? -1 : audioMode(own);
				speech = held < 0 || !Configuration.audioModeRecordsSpeech((int) held);
			}
		}
		int changed = Text.changedBytes(bytes, deviceConfiguration());
		synchronized (mLock) {
			mF.firmwareCorrected = corrected;
		}
		say(LogEntry.Level.INFO, "the firmware's checks changed " + corrected + " byte(s) of the edit; it changes " + changed
				+ " of the device's");
		return new EditCheck(corrected, bytes, changed, speech);
	}

	/**
	 * Write, whole: the firmware's checks made on the edit, the question asked where it keeps raw
	 * audio ({@code speech} answers it, given {@link Text#SPEECH_QUESTION}; nothing is written on a
	 * no), then the ExG registers and the configuration written. Whether it was written, complete.
	 */
	boolean writeEdit(Configuration edit, Predicate<String> speech) {
		EditCheck check = checkEdit(edit);
		if (check == null) {
			return false;
		}
		if (check.speech && !speech.test(Text.SPEECH_QUESTION)) {
			speechDeclined();
			return false;
		}
		return writeConfiguration(check.bytes);
	}

	/** The answer to the raw-audio question was no: nothing is written, and the result says so. */
	void speechDeclined() {
		synchronized (mLock) {
			mF.configurationResult = "not written: raw audio records speech, and the answer was no";
			mF.configurationComplete = false;
		}
		say(LogEntry.Level.INFO, "the configuration was not written: raw audio records speech, and the answer was no");
	}

	/** A configuration's Audio Recording, as the library lists it; -1 where the device has no such setting. */
	private static long audioMode(Configuration c) {
		for (Setting s : c.getSettings()) {
			if (s.key.equals("audio_mode")) {
				return c.get(s.key);
			}
		}
		return -1;
	}

	// --- Event markers and audio recording (bindings/CAPTURE.md) --------------------------------

	/** The event markers the device sent, the newest first. */
	EventMarkers markers() {
		return mMarkers;
	}

	/**
	 * Turns the event markers on or off for this connection ({@code set_event_stream}), from READY
	 * and only where the firmware said it has them: once on, the device sends every button and TTL
	 * record, in any state, the inputs' state first. The result is in the figures, and whether they
	 * are on: off after connecting, as asking is itself a turning off. Whether the device
	 * acknowledged it.
	 */
	boolean setEventStream(boolean on) {
		String what = on ? "event markers on" : "event markers off";
		LogAndStreamSession session = mSession;
		if (!fromReady(what)) {
			return false;
		}
		if (!Boolean.TRUE.equals(session.getEventChannel())) {
			say(LogEntry.Level.WARNING, what + ": only where the firmware has said it has the event markers");
			return false;
		}
		Event e = await(what, x -> x.type == Event.Type.EVENT_STREAM_RESULT, STEP_MS, s -> s.setEventStream(on));
		return e != null && EventStreamResult.of(e).complete;
	}

	/** Reads the event channel's status, in the figures in the library's words; the library refuses it, saying why, where the firmware has none. */
	boolean readEventChannelStatus() {
		LogAndStreamSession session = mSession;
		if (!fromReady("read event status")) {
			return false;
		}
		boolean has = Boolean.TRUE.equals(session.getEventChannel());
		Event e = await("read event status",
				x -> x.type == Event.Type.EVENT_CHANNEL_STATUS || (!has && x.type == Event.Type.DISCARDED), STEP_MS,
				LogAndStreamSession::readEventChannelStatus);
		return e != null && e.type == Event.Type.EVENT_CHANNEL_STATUS;
	}

	/** Reads the audio recorder's status, in the figures in the library's words; the library refuses it, saying why, where the firmware records none. */
	boolean readAudioStatus() {
		LogAndStreamSession session = mSession;
		if (!fromReady("read audio status")) {
			return false;
		}
		boolean has = Boolean.TRUE.equals(session.getAudio());
		Event e = await("read audio status", x -> x.type == Event.Type.AUDIO_STATUS || (!has && x.type == Event.Type.DISCARDED),
				STEP_MS, LogAndStreamSession::readAudioStatus);
		return e != null && e.type == Event.Type.AUDIO_STATUS;
	}

	/** These calls are from READY: in another state the library refuses them unsent, so they are not made, and it is said so. */
	private boolean fromReady(String what) {
		LogAndStreamSession s = mSession;
		if (s != null && s.getState() == State.READY) {
			return true;
		}
		say(LogEntry.Level.WARNING, what + ": only while the device is READY");
		return false;
	}

	/** Writes one sensor's calibration at one range, as the Java driver writes one; read back. Whether it was complete. */
	boolean writeCalibration(Calibration c, double[] offset, double[] sensitivity, double[] alignment) {
		synchronized (mLock) {
			mF.configurationResult = "writing the calibration";
		}
		return complete(await("write the calibration", e -> e.type == Event.Type.CONFIGURATION_RESULT, WRITE_MS,
				s -> s.writeCalibration(c.sensorId, c.range, offset, sensitivity, alignment)));
	}

	boolean dataRateTest(int seconds) {
		synchronized (mLock) {
			mF.dataRate = "starting";
			mF.dataRateMessage = null;
			mF.dataRateSteadyKiBs = Double.NaN;
			mSteadyBytes = -1;
		}
		return await("data-rate test", e -> e.type == Event.Type.DATA_RATE_RESULT, seconds * 1000L + STEP_MS,
				s -> s.startDataRateTest(seconds * 1000)) != null;
	}

	/** The firmware's factory self-test with one of its suites; the device answers nothing else until it ends. */
	boolean factoryTest(int suite) {
		say(LogEntry.Level.INFO, "factory test: " + Text.FACTORY_TEST_SUITES[suite]
				+ "; the device answers nothing else until it ends");
		return await("factory test", e -> e.type == Event.Type.FACTORY_TEST_RESULT, FACTORY_TEST_MS[suite],
				s -> s.startFactoryTest(suite)) != null;
	}

	/** Saves the last factory test's report as a text file in {@code folder}. */
	File saveFactoryReport(File folder) throws IOException {
		String report;
		long at;
		synchronized (mLock) {
			report = mF.factoryTestReport;
			at = mF.factoryTestAtMs;
		}
		if (report == null) {
			throw new IOException("no factory test has run");
		}
		File file = new File(folder, CsvFiles.deviceFileName("shimmer-factory-test", name, at, "txt"));
		write(file, report);
		say(LogEntry.Level.INFO, "saved the factory test's report to " + file.getName());
		return file;
	}

	/** Tells the device to log to its SD card (its clock set first, unless it logs already), then reads the status, which alone says whether it logs. */
	boolean startLogging() {
		return await("start logging", e -> e.type == Event.Type.LOGGING_RESULT, STEP_MS, LogAndStreamSession::startLogging) != null
				&& readStatus();
	}

	/** Tells the device to stop logging to its SD card, then reads the status. */
	boolean stopLogging() {
		return await("stop logging", e -> e.type == Event.Type.LOGGING_RESULT, STEP_MS, LogAndStreamSession::stopLogging) != null
				&& readStatus();
	}

	/** Has the device rewrite its SD card's configuration file, if its configuration changed since. */
	boolean updateSdLogConfig() {
		return await("update the SD configuration file", commandResult(UPD_SDLOG_CFG), STEP_MS,
				LogAndStreamSession::updateSdLogConfig) != null;
	}

	/** Reads the device's clock (in the figures), with this host's at the middle of the round trip. */
	boolean readClock() {
		return readClock(false);
	}

	/** Sets the device's clock from this host's (the device keeps UTC), then reads it back. */
	boolean setClock() {
		LogAndStreamSession s = mSession;
		if (s == null) {
			return false;
		}
		s.setRealTimeClock();
		say(LogEntry.Level.INFO, "the clock set from this phone's");
		return readClock(false);
	}

	/** Flips the firmware's red-LED override, then reads the status, which says whether it is on. */
	boolean toggleLed() {
		return await("toggle the red LED", commandResult(TOGGLE_LED), STEP_MS, LogAndStreamSession::toggleLed) != null
				&& readStatus();
	}

	/** Reads the Bluetooth module's own version text (in the figures, with the library's label for it). */
	boolean readBluetoothModule() {
		return await("read the Bluetooth module", commandResult(READ_BT_VERSION), STEP_MS,
				LogAndStreamSession::readBluetoothModuleVersion) != null;
	}

	/** Reads the device's clock every {@code seconds} while it is READY and nothing else runs, and fits its drift; a new measurement each time. */
	void startDrift(double seconds) {
		synchronized (mLock) {
			if (mDriftTimer != null) {
				mDriftTimer.shutdownNow();
			}
			mDrift = new ClockDrift(System.currentTimeMillis());
			mF.measuringDrift = true;
			mDriftTimer = Executors.newSingleThreadScheduledExecutor(r -> {
				Thread t = new Thread(r, "ClockDrift");
				t.setDaemon(true);
				return t;
			});
			mDriftTimer.scheduleAtFixedRate(() -> {
				boolean due;
				synchronized (mLock) {
					due = mF.measuringDrift && mF.ready() && mBusy == 0 && !mClockBusy;
				}
				if (due) {
					readClock(true);
				}
			}, 0, (long) (seconds * 1000), TimeUnit.MILLISECONDS);
		}
		say(LogEntry.Level.INFO, "clock drift: measuring every " + CsvFiles.number(seconds) + " s");
	}

	void stopDrift() {
		synchronized (mLock) {
			endDrift("stopped");
		}
	}

	/** Saves the clock drift's readings as CSV in {@code folder}. */
	File saveDrift(File folder) throws IOException {
		String csv;
		long at;
		int n;
		synchronized (mLock) {
			if (mDrift == null || mDrift.count() == 0) {
				throw new IOException("no clock drift measured");
			}
			csv = mDrift.csv();
			at = mDrift.startedAtMs;
			n = mDrift.count();
		}
		File file = new File(folder, CsvFiles.deviceFileName("shimmer-clock-drift", name, at, "csv"));
		write(file, csv);
		say(LogEntry.Level.INFO, "saved " + n + " clock-drift samples to " + file.getName());
		return file;
	}

	/** Records the stream to a new CSV file in {@code folder}, until it is stopped or the stream ends. */
	File startRecording(File folder) throws IOException {
		File file;
		synchronized (mLock) {
			if (!mF.streaming() || mChannels.isEmpty()) {
				throw new IOException("not streaming");
			}
			closeRecording("a new recording");
			String platform = mF.hardware != null && mF.hardware.startsWith("Shimmer3R") ? "Shimmer3R" : "Shimmer3";
			mRecording = new Recording(folder, platform, mF.macAddress, mChannels, System.currentTimeMillis());
			mF.recording = mRecording.file.getAbsolutePath();
			mF.recordedRows = 0;
			file = mRecording.file;
		}
		say(LogEntry.Level.INFO, "recording to " + file.getName());
		return file;
	}

	void stopRecording() {
		synchronized (mLock) {
			closeRecording("stopped");
		}
	}

	// --- The Bluetooth module's update (bindings/CAPTURE.md, bindings/HOST.md) ------------------

	/** Why this device's module cannot be updated now; null if it can. */
	String moduleUpdateBlocked() {
		synchronized (mLock) {
			if (mSession == null || !mF.ready()) {
				return "not connected and READY";
			}
			if (mF.updatingModule) {
				return "the Bluetooth module's update is running";
			}
			if (mBusy > 0) {
				return "another command is running";
			}
		}
		if (link.moduleUpdate() == null) {
			return "only over BLE";
		}
		// The library's reason, which says where a firmware update would mend it.
		return query(p -> {
			String why = p.getIf820Unsupported();
			return why == null ? null : Text.moduleRefusalLine(why, p.getIf820UnsupportedReason());
		});
	}

	/**
	 * Updates the Bluetooth module with {@code image} over the link's update channel; the result in
	 * words, complete or not, in the figures. Once the update has dropped the link, or the module has
	 * taken the image (it restarts), the session has ended: connect again.
	 */
	ModuleUpdate.Result updateModule(byte[] image) {
		String blocked = moduleUpdateBlocked();
		if (blocked != null) {
			say(LogEntry.Level.WARNING, "the module's update: " + blocked);
			return null;
		}
		ModuleUpdate update = new ModuleUpdate(link.moduleUpdate(), image, new ModuleUpdate.Listener() {
			@Override
			public void onProgress(long sent, long total) {
				synchronized (mLock) {
					mF.moduleSent = sent;
					mF.moduleTotal = total;
				}
			}

			@Override
			public void onStatus(String text) {
				synchronized (mLock) {
					mF.moduleStatus = text;
				}
				say(LogEntry.Level.INFO, text);
			}
		});
		synchronized (mLock) {
			mModuleUpdated = true;
			mF.updatingModule = true;
			mF.moduleSent = 0;
			mF.moduleTotal = image.length;
			mF.moduleStatus = null;
		}
		mModuleUpdate = update;
		say(LogEntry.Level.INFO, "updating the Bluetooth module with " + image.length + " bytes");
		try {
			ModuleUpdate.Result r = update.run();
			synchronized (mLock) {
				mF.moduleResult = r.describe();
				mF.moduleStatus = r.message;
			}
			say(r.complete ? LogEntry.Level.INFO : LogEntry.Level.WARNING, "the module's update: " + r.describe());
			return r;
		} finally {
			mModuleUpdate = null;
			synchronized (mLock) {
				mF.updatingModule = false;
			}
		}
	}

	/** Cancels the module's update: before VERIFY the module keeps its firmware; after, it runs on. */
	void cancelModuleUpdate() {
		ModuleUpdate update = mModuleUpdate;
		if (update != null) {
			update.cancel();
		}
	}

	// --- What the views read --------------------------------------------------------------------

	DeviceFigures figures() {
		synchronized (mLock) {
			DeviceFigures o = mF.copy();
			o.link = link.describe();
			o.samples = mStats.samples();
			o.missing = mStats.missing();
			o.reception = mStats.reception();
			o.delayMs = mStats.delayMs();
			o.worstDelayMs = mStats.worstDelayMs();
			double last = mStats.lastReceived();
			o.sinceLastMs = Double.isNaN(last) ? Double.NaN : (now() - last) * 1000;
			o.stalled = mF.streaming() && o.sinceLastMs > 1000;
			o.recordedRows = mRecording != null ? mRecording.rows() : mF.recordedRows;
			o.recordingNow = mRecording != null;
			o.drift = mDrift == null ? null : mDrift.describe();
			o.driftSamples = mDrift == null ? 0 : mDrift.count();
			o.busy = mBusy > 0 || mClockBusy;
			return o;
		}
	}

	/** Ends the reception window, a point a second; also sets Rx /s. */
	ReceptionStats.Window endWindow() {
		synchronized (mLock) {
			ReceptionStats.Window w = mStats.endWindow(now());
			mF.rxPerSecond = w.rate();
			return w;
		}
	}

	/** The channels of every sample, in their order; empty before the handshake. */
	List<Channel> channels() {
		synchronized (mLock) {
			return mChannels;
		}
	}

	/** Asks the protocol what the session keeps no copy of (names, paths, a configuration); null without a session. */
	<T> T query(Function<LogAndStreamProtocol, T> question) {
		LogAndStreamSession s = mSession;
		if (s == null) {
			return null;
		}
		try {
			return s.query(question);
		} catch (IllegalStateException closed) {
			return null;
		}
	}

	/** Hands every event to {@code tap} too, before the commands waiting hear it (an SD download's bytes); null for none. */
	void tap(Consumer<Event> tap) {
		mTap = tap;
	}

	/** Logs a line as this device's: for what the views do with it (the SD card's files, the names). */
	void note(LogEntry.Level level, String text) {
		say(level, text);
	}

	/** Waits until {@code condition} holds of the figures, or {@code seconds} pass; whether it held. */
	boolean waitFor(double seconds, Predicate<DeviceFigures> condition) {
		double end = now() + seconds;
		while (now() < end) {
			if (condition.test(figures())) {
				return true;
			}
			try {
				Thread.sleep(20);
			} catch (InterruptedException e) {
				Thread.currentThread().interrupt();
				return false;
			}
		}
		return condition.test(figures());
	}

	/**
	 * Posts a command and waits for the event that ends it: that event, or null if it did not come
	 * within {@code timeoutMs} or the session ended first, logged as an error and counted. Not from
	 * the session's event thread.
	 */
	Event await(String what, Predicate<Event> done, long timeoutMs, Consumer<LogAndStreamSession> command) {
		LogAndStreamSession s = mSession;
		if (s == null) {
			say(LogEntry.Level.WARNING, what + ": not connected");
			return null;
		}
		Waiter waiter = new Waiter(done);
		synchronized (mLock) {
			mBusy++;
			mWaiters.add(waiter);
		}
		try {
			command.accept(s);
			boolean answered = waiter.latch.await(timeoutMs, TimeUnit.MILLISECONDS);
			String failed = !answered ? "no answer within " + timeoutMs / 1000 + " s" : waiter.failed;
			if (failed == null) {
				return waiter.result;
			}
			synchronized (mLock) {
				mF.errors++;
				mF.lastError = what + ": " + failed;
			}
			say(LogEntry.Level.ERROR, what + ": " + failed);
			return null;
		} catch (InterruptedException e) {
			Thread.currentThread().interrupt();
			return null;
		} finally {
			synchronized (mLock) {
				mBusy--;
				mWaiters.remove(waiter);
			}
		}
	}

	// --- Internals ------------------------------------------------------------------------------

	private String hardware() {
		synchronized (mLock) {
			return mF.hardware;
		}
	}

	private static Predicate<Event> commandResult(int opcode) {
		return e -> e.type == Event.Type.COMMAND_RESULT && (int) e.values[1] == opcode;
	}

	/** A configuration write's result: whether it came and was complete. */
	private static boolean complete(Event result) {
		return result != null && result.values[0] == 1;
	}

	private boolean readClock(boolean forDrift) {
		synchronized (mLock) {
			if (mClockBusy) {
				return false;
			}
			mClockBusy = true;
		}
		try {
			long sent = System.currentTimeMillis();
			Event e = await("read the clock", x -> x.type == Event.Type.REAL_TIME_CLOCK, STEP_MS,
					LogAndStreamSession::readRealTimeClock);
			if (e == null) {
				return false;
			}
			long back = System.currentTimeMillis();
			ClockDrift.Reading reading = new ClockDrift.Reading(e.realTimeClockMs, sent, back);
			String said = null;
			synchronized (mLock) {
				mF.clock = reading;
				if (forDrift && mF.measuringDrift && mDrift != null) {
					double step = mDrift.add(reading, back - System.nanoTime() / 1e6);
					if (!Double.isNaN(step)) {
						said = "this phone's clock stepped by " + Text.difference(step) + ": the drift's fit starts again";
					}
				}
			}
			if (said != null) {
				say(LogEntry.Level.WARNING, said);
			}
			if (!forDrift) {
				say(LogEntry.Level.INFO, "the clock: " + Text.difference(reading.offsetMs()) + " from this phone's (round trip "
						+ Text.number(reading.roundTripMs, 0) + " ms)");
			}
			return true;
		} finally {
			synchronized (mLock) {
				mClockBusy = false;
			}
		}
	}

	/** Every event the session reports, on its event thread. */
	@Override
	public void onEvent(Event e) {
		List<Object[]> logs = new ArrayList<Object[]>();
		boolean ended = false;
		String endedWhy = null;
		Dropped dropped = null;
		AutoReconnect.Before before = null;
		boolean byUpdate = false;
		EventMarkers.Marker marked = null;
		double markedMs = 0;
		// The Bluetooth module's text once read, and the library's label for it: asked of the protocol
		// before the lock is taken, as the answer waits for the protocol's thread.
		String module = null;
		String moduleLabel = null;
		if (e.type == Event.Type.COMMAND_RESULT && (int) e.values[1] == READ_BT_VERSION && e.values[0] == 1) {
			String text = e.message == null ? "" : e.message.trim();
			module = text;
			moduleLabel = text.isEmpty() ? null : query(p -> p.bluetoothModuleLabel(text));
			if (moduleLabel == null && !text.isEmpty()) {
				// The session closed before it could be asked: the module's own text stands.
				moduleLabel = text;
			}
		}
		synchronized (mLock) {
			LogAndStreamSession s = mSession;
			switch (e.type) {
			case STATE_CHANGED:
				State was = mF.state;
				mF.state = e.state;
				// A record before the stream's first sample, or while it does not stream, is not drawn.
				mLatestTimestamp = -1;
				if (was == State.STREAMING && e.state != State.STREAMING) {
					if (e.state == State.DISCONNECTED || e.state == State.FAILED) {
						// The stream ended with its link: what was running, for a reconnect to put back.
						mAtDrop = new AutoReconnect.Before(true, mF.status != null && mF.status.sdLogging, mRecording != null);
					}
					closeRecording("the stream stopped");
				}
				if (e.state == State.DISCONNECTED || e.state == State.FAILED) {
					ended = true;
					endedWhy = e.state == State.FAILED ? "the protocol failed" + (mF.lastError == null ? "" : ": " + mF.lastError)
							: "the link was lost";
				}
				break;
			case INITIALISED:
				if (s == null) {
					break;
				}
				mF.hardware = e.message;
				mF.rateHz = s.getSamplingRate();
				mChannels = s.getChannels();
				mTimestamp = index("Timestamp");
				mRawTimestamp = -1;
				for (int i = 0; i < mChannels.size() && mRawTimestamp < 0; i++) {
					if (mChannels.get(i).name.equals("Timestamp") && mChannels.get(i).format == Channel.Format.RAW) {
						mRawTimestamp = i;
					}
				}
				mArrival = index("System_Timestamp");
				mPrr = index("Packet_Reception_Rate_Trial");
				mBattery = index("Batt_Percentage");
				mF.macAddress = s.getMacAddress();
				logs.add(new Object[] { LogEntry.Level.INFO, e.message });
				// The library's calibration warnings, once a connection: the values stay as stored.
				boolean warned = !mF.calibrationWarnings.isEmpty();
				List<String> warnings = new ArrayList<String>();
				for (CalibrationWarning w : s.getCalibrationWarnings()) {
					warnings.add(w.message);
				}
				mF.calibrationWarnings = Collections.unmodifiableList(warnings);
				if (!warned) {
					for (String w : warnings) {
						logs.add(new Object[] { LogEntry.Level.WARNING, "calibration: " + w });
					}
				}
				break;
			case SAMPLE: {
				double[] v = e.values;
				mStats.sample(value(v, mTimestamp), value(v, mArrival), now());
				double raw = value(v, mRawTimestamp);
				mLatestMs = value(v, mTimestamp);
				mLatestTimestamp = Double.isNaN(raw) || Double.isNaN(mLatestMs) ? -1 : (long) raw;
				if (mPrr >= 0) {
					mF.prr = v[mPrr];
				}
				if (mBattery >= 0) {
					mF.battery = v[mBattery];
				}
				if (mRecording != null) {
					mRecording.append(v, System.currentTimeMillis());
				}
				break;
			}
			case ERROR:
				mF.errors++;
				mF.lastError = e.message;
				logs.add(new Object[] { LogEntry.Level.ERROR, e.message });
				break;
			case DISCARDED:
				logs.add(new Object[] { LogEntry.Level.WARNING, e.message });
				break;
			case LINK_LOST:
				if (!mDisconnecting) {
					mF.linkLost++;
				}
				logs.add(new Object[] { LogEntry.Level.WARNING, "the link was lost: " + e.message });
				break;
			case DATA_RATE_PROGRESS:
			case DATA_RATE_RESULT: {
				com.shimmerresearch.hostcore.logandstream.DataRate r = DataRate.of(e);
				if (mSteadyBytes < 0 && r.elapsedMs >= 1000) {
					mSteadyBytes = r.bytes;
					mSteadyElapsedMs = r.elapsedMs;
				}
				String figures = Text.number(r.kibPerSecond, 2) + " KiB/s";
				if (r.missingPackets > 0 || r.droppedBytes > 0) {
					figures += ", " + r.missingPackets + " missing, " + r.droppedBytes + " B dropped";
				}
				if (e.type == Event.Type.DATA_RATE_RESULT) {
					mF.dataRate = figures;
					mF.dataRateMessage = e.message;
					if (mSteadyBytes >= 0 && r.elapsedMs > mSteadyElapsedMs) {
						mF.dataRateSteadyKiBs = (double) (r.bytes - mSteadyBytes) / (r.elapsedMs - mSteadyElapsedMs) * 1000 / 1024;
					}
					logs.add(new Object[] {
							r.complete && r.missingPackets == 0 && r.droppedBytes == 0 ? LogEntry.Level.INFO : LogEntry.Level.WARNING,
							"data-rate test: " + (e.message != null ? e.message : figures) });
				} else {
					mF.dataRate = figures + " ...";
				}
				break;
			}
			case CONFIGURATION_RESULT: {
				boolean complete = e.values[0] == 1;
				mF.configurationResult = e.message;
				mF.configurationComplete = complete;
				if (s != null) {
					mF.rateHz = s.getSamplingRate();
				}
				mF.configurationWrites++;
				logs.add(new Object[] { complete ? LogEntry.Level.INFO : LogEntry.Level.WARNING,
						e.message != null ? e.message : "a configuration write ended" });
				break;
			}
			case BATTERY:
				mF.batteryDetail = e.battery;
				if (Double.isNaN(mF.battery) || mBattery < 0) {
					mF.battery = e.battery.percent;
				}
				logs.add(new Object[] { LogEntry.Level.INFO, "battery: " + e.message });
				break;
			case STATUS:
				mF.status = DeviceStatus.of(e);
				mF.statusText = e.message;
				logs.add(new Object[] { LogEntry.Level.INFO, "status: " + e.message });
				break;
			case FACTORY_TEST_RESULT: {
				double[] r = e.values;
				mF.factoryTest = r;
				mF.factoryTestReport = e.message == null ? "" : e.message;
				mF.factoryTestAtMs = System.currentTimeMillis();
				boolean passed = (int) r[1] == Event.FACTORY_TEST_COMPLETE && (int) r[3] != Event.FACTORY_TEST_VERDICT_FAIL;
				logs.add(new Object[] { passed ? LogEntry.Level.INFO
						: (int) r[1] == Event.FACTORY_TEST_REFUSED ? LogEntry.Level.WARNING : LogEntry.Level.ERROR,
						"factory test, " + Text.factoryTestSummary(r) });
				break;
			}
			case COMMAND_RESULT: {
				boolean complete = e.values[0] == 1;
				LogEntry.Level level = complete ? LogEntry.Level.INFO : LogEntry.Level.WARNING;
				if ((int) e.values[1] == READ_BT_VERSION) {
					if (complete) {
						mF.bluetoothModule = module;
						mF.bluetoothModuleLabel = moduleLabel;
					}
					logs.add(new Object[] { level, mF.bluetoothModule != null
							? Text.bluetoothModuleLogLine(mF.bluetoothModuleLabel, mF.bluetoothModule) : "Bluetooth module: " + e.message });
				} else {
					logs.add(new Object[] { level, e.message != null ? e.message : "a command ended" });
				}
				break;
			}
			case LOGGING_RESULT:
				logs.add(new Object[] { e.values[0] == 1 ? LogEntry.Level.INFO : LogEntry.Level.WARNING,
						e.message != null ? e.message : "SD logging" });
				break;
			case SD_RESULT: {
				// A listing says itself in the view; each other result is logged.
				SdResult sd = SdResult.of(e);
				if (sd.command != SdResult.LIST_DIRECTORY || !sd.complete) {
					logs.add(new Object[] { sd.complete ? LogEntry.Level.INFO : LogEntry.Level.WARNING, sd.message });
				}
				break;
			}
			case NAMES_RESULT:
				logs.add(new Object[] { NamesResult.of(e).complete ? LogEntry.Level.INFO : LogEntry.Level.WARNING,
						e.message != null ? e.message : "names" });
				break;
			case AUDIO_SUPPORT:
				if (s != null) {
					mF.audio = s.getAudio();
				}
				logs.add(new Object[] { LogEntry.Level.INFO, e.message != null ? e.message : "audio recording asked" });
				break;
			case EVENT_STREAM_RESULT: {
				EventStreamResult result = EventStreamResult.of(e);
				if (s != null) {
					mF.eventChannel = s.getEventChannel();
				}
				mF.eventStream = e.message;
				if (result.complete) {
					mF.eventMarkersOn = result.enabled;
					if (result.enabled) {
						mMarkers.turnedOn();
					}
				}
				// The probe's refusal is the firmware's answer, not a fault; a refusal to turn them on is one.
				logs.add(new Object[] { result.complete || !result.enabled ? LogEntry.Level.INFO : LogEntry.Level.WARNING,
						e.message != null ? e.message : "event markers" });
				break;
			}
			case EVENT_RECORD: {
				EventRecord eventRecord = EventRecord.of(e);
				EventMarkers.Marker m = new EventMarkers.Marker(eventRecord);
				mMarkers.add(m);
				// While the device streams, an edge or a loss of edges is drawn on the plot too.
				if (mF.streaming() && m.drawn() && mLatestTimestamp >= 0) {
					marked = m;
					markedMs = EventMarkers.placed(m.ticks, mLatestTimestamp, mLatestMs / 1000) * 1000;
				}
				logs.add(new Object[] { LogEntry.Level.INFO, "event marker " + eventRecord.seq + ": " + e.message });
				break;
			}
			case EVENT_CHANNEL_STATUS:
				mF.eventChannelStatus = e.message;
				logs.add(new Object[] { LogEntry.Level.INFO, "event status: " + e.message });
				break;
			case AUDIO_STATUS:
				mF.audioStatus = e.message;
				logs.add(new Object[] { LogEntry.Level.INFO, "audio status: " + e.message });
				break;
			default:
				break;
			}
			if (ended && !mDisconnecting && !mF.ended) {
				mF.ended = true;
				closeRecording("the link was lost");
				endDrift("the session ended");
				if (mConnectedOnce) {
					dropped = mDropped;
					before = mAtDrop != null ? mAtDrop : new AutoReconnect.Before(false, mF.status != null && mF.status.sdLogging, false);
					byUpdate = mModuleUpdated;
				}
				mAtDrop = null;
			} else {
				ended = false;
			}
		}
		for (Object[] log : logs) {
			say((LogEntry.Level) log[0], (String) log[1]);
		}
		if (e.type == Event.Type.SAMPLE) {
			mListener.onSample(e.values);
		}
		if (marked != null) {
			mListener.onMarker(markedMs, marked.text, marked.channel);
		}
		Consumer<Event> tap = mTap;
		if (tap != null) {
			tap.accept(e);
		}
		List<Waiter> waiters;
		synchronized (mLock) {
			waiters = new ArrayList<Waiter>(mWaiters);
		}
		for (Waiter w : waiters) {
			if (w.latch.getCount() > 0 && w.done.test(e)) {
				w.result = e;
				w.latch.countDown();
			}
		}
		if (ended) {
			failWaiters(endedWhy);
			say(LogEntry.Level.WARNING, "the session ended: " + endedWhy);
			if (dropped != null) {
				dropped.onDropped(endedWhy, before, byUpdate);
			}
		}
	}

	private void failWaiters(String why) {
		List<Waiter> waiters;
		synchronized (mLock) {
			waiters = new ArrayList<Waiter>(mWaiters);
		}
		for (Waiter w : waiters) {
			if (w.latch.getCount() > 0) {
				w.failed = why;
				w.latch.countDown();
			}
		}
	}

	/** A calibrated channel's index; -1 if the stream has none. Under the lock. */
	private int index(String channel) {
		for (int i = 0; i < mChannels.size(); i++) {
			if (mChannels.get(i).name.equals(channel) && mChannels.get(i).format == Channel.Format.CALIBRATED) {
				return i;
			}
		}
		return -1;
	}

	private static double value(double[] values, int index) {
		return index < 0 || index >= values.length ? Double.NaN : values[index];
	}

	/** Under the lock. */
	private void endDrift(String why) {
		if (!mF.measuringDrift) {
			return;
		}
		if (mDriftTimer != null) {
			mDriftTimer.shutdown();
			mDriftTimer = null;
		}
		mF.measuringDrift = false;
		int n = mDrift == null ? 0 : mDrift.count();
		later(LogEntry.Level.INFO, "clock drift: " + why + " after " + n + " samples");
	}

	/** Under the lock. */
	private void closeRecording(String why) {
		Recording r = mRecording;
		if (r == null) {
			return;
		}
		mRecording = null;
		mF.recordedRows = r.rows();
		try {
			r.close();
		} catch (IOException e) {
			later(LogEntry.Level.ERROR, "the recording could not be closed: " + e.getMessage());
		}
		IOException failed = r.failure();
		later(failed == null ? LogEntry.Level.INFO : LogEntry.Level.ERROR, "saved " + r.rows() + " samples to "
				+ r.file.getName() + " (" + why + ")" + (failed == null ? "" : "; a row could not be written: " + failed.getMessage()));
	}

	/** Logs from under the lock: the listener only queues the line, and calls nothing of the device's. */
	private void later(LogEntry.Level level, String text) {
		say(level, text);
	}

	private void say(LogEntry.Level level, String text) {
		mListener.onLog(new LogEntry(System.currentTimeMillis(), name, level, text == null ? "" : text));
	}

	private static void write(File file, String text) throws IOException {
		File folder = file.getParentFile();
		if (folder != null && !folder.isDirectory() && !folder.mkdirs()) {
			throw new IOException("cannot make " + folder);
		}
		try (OutputStream out = new FileOutputStream(file)) {
			out.write(text.getBytes(StandardCharsets.UTF_8));
		}
	}
}
