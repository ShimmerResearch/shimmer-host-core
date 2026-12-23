package com.shimmerresearch.hostcore.capture;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.TimeZone;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.function.BiConsumer;
import java.util.function.BooleanSupplier;

import com.shimmerresearch.hostcore.Channel;
import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.logandstream.Calibration;
import com.shimmerresearch.hostcore.logandstream.CalibrationWarning;
import com.shimmerresearch.hostcore.logandstream.Configuration;
import com.shimmerresearch.hostcore.logandstream.DataRate;
import com.shimmerresearch.hostcore.logandstream.DeviceIdentity;
import com.shimmerresearch.hostcore.logandstream.DeviceStatus;
import com.shimmerresearch.hostcore.logandstream.DockProtocol;
import com.shimmerresearch.hostcore.logandstream.DockResult;
import com.shimmerresearch.hostcore.logandstream.EventRecord;
import com.shimmerresearch.hostcore.logandstream.EventStreamResult;
import com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol;
import com.shimmerresearch.hostcore.logandstream.NamePlatform;
import com.shimmerresearch.hostcore.logandstream.Names;
import com.shimmerresearch.hostcore.logandstream.NamesResult;
import com.shimmerresearch.hostcore.logandstream.RewrittenRange;
import com.shimmerresearch.hostcore.logandstream.SdResult;
import com.shimmerresearch.hostcore.logandstream.StreamResumeAction;

/**
 * One device in the app: its {@link Session} on one link, the commands bindings/CAPTURE.md lists,
 * and the latest of everything it reported, for the figures, the plot and the files. No Swing here,
 * so that the tests and {@code --check} run it headless.
 * <p>
 * Over Bluetooth Classic (or the recorded sensor) the protocol is LogAndStream; over USB it is the
 * dock protocol, which has no stream: what it cannot do is refused, saying why ({@link #NOT_OVER_USB}).
 * <p>
 * Each command returns once the device has answered: true if it finished (its result may still say
 * the device refused), false if it could not, logged as an error and counted. Commands block, so the
 * window runs them off its own thread. Events arrive under the session's lock; the device keeps what
 * they say behind its own, and never calls into the session while holding only its own.
 */
final class Device {

	/** Where the device says what it and the app did, a line at a time: "WARN " or "ERROR " before a warning or an error. */
	interface Log {
		void say(String line);
	}

	/** What the dock protocol cannot do, by command, and why: greyed out over USB. */
	static final Map<String, String> NOT_OVER_USB;

	static {
		Map<String, String> m = new LinkedHashMap<String, String>();
		m.put("start", "not over USB: the dock protocol cannot stream; connect over Bluetooth Classic");
		m.put("stop", "not over USB: the dock protocol cannot stream");
		m.put("record", "not over USB: the dock protocol cannot stream");
		m.put("read status", "not over USB: the dock protocol has no status read");
		m.put("sampling rate", "over USB, set the sampling rate in the configuration");
		m.put("data-rate test", "not over USB: the data-rate test measures a Bluetooth link");
		m.put("start logging", "not over USB: the sensor does not log while docked or on USB");
		m.put("stop logging", "not over USB: the sensor does not log while docked or on USB");
		m.put("update the SD configuration file",
				"not over USB: the dock protocol has no command for the SD card's configuration file");
		m.put("toggle the red LED", "not over USB: the dock protocol has no LED command");
		m.put("write the calibration", "not over USB: the dock protocol reaches no calibration dump");
		m.put("SD card", "not over USB: the SD card is read over Bluetooth; on USB it is the computer's drive");
		m.put("reboot on disconnect", "not over USB: the reboot on disconnect is a Bluetooth command");
		m.put("event markers and audio", "not over USB: the dock protocol has no event markers and no audio status");
		NOT_OVER_USB = Collections.unmodifiableMap(m);
	}

	static final long HANDSHAKE_MS = 30_000;
	static final long STEP_MS = 10_000;
	static final long SD_FREE_SPACE_MS = 30_000;
	static final long FACTORY_TEST_MS = 250_000;
	/** A data-rate test's steady rate is counted from this far in. */
	private static final long STEADY_FROM_MS = 1000;
	private static final int BT_VERSION = 0xA1;
	private static final int TOGGLE_LED = 0x06;
	private static final int UPD_SDLOG_CFG = 0x9C;
	/** The opcode a read of the whole configuration memory ends under (C ABI 34). */
	private static final int READ_CONFIGURATION = 0x8E;

	private final Link link;
	private final boolean recorded;
	private final boolean usb;
	private final Log log;
	private final Object gate = new Object();
	private final Figures f = new Figures();
	final PlotBuffer plot = new PlotBuffer();
	/** The event markers the device has sent on this connection, the newest first. */
	final Markers markers = new Markers();
	private final ReceptionStats stats = new ReceptionStats(now());
	private List<Channel> channels = Collections.emptyList();
	private int timestampIndex = -1;
	/** The raw Timestamp's, which the event markers are placed from. */
	private int rawTimestampIndex = -1;
	private int arrivalIndex = -1;
	private int batteryIndex = -1;
	private int prrIndex = -1;
	private Recording recording;
	private long[] steadyFrom;
	private ScheduledExecutorService driftTimer;
	private volatile Session<LogAndStreamProtocol> bluetooth;
	private volatile Session<DockProtocol> dock;
	private volatile boolean disconnecting;
	/** The two probes are being asked: their results are not a command's. */
	private volatile boolean probing;
	private final AtomicInteger busy = new AtomicInteger();
	private final AtomicBoolean clockBusy = new AtomicBoolean();
	/** Hears a link that dropped once connected; null for none. */
	private volatile Dropped dropped;
	/** The handshake has finished: a session that ends from now on is a connection lost. */
	private boolean connectedOnce;
	/** What a stream that ended with its link was doing, kept from the state's change until the session ends. */
	private AutoReconnect.Before atDrop;

	Device(String name, Link link, boolean usb, Log log) {
		this.link = link;
		this.recorded = link instanceof RecordedSensor;
		this.usb = usb;
		this.log = log;
		f.name = name;
		f.link = link.description();
		f.usb = usb;
	}

	/** What the recorded sensor says of itself when it connects over Bluetooth: it is not a unit. */
	static final String RECORDED_NOTE = "this is the recorded sensor, with no hardware: it answers from a real Shimmer3R's recorded "
			+ "session, and keeps what is written to it, but its inquiry and its stream stay as recorded";

	/** What it says after a write over Bluetooth: the write was kept, and the stream is still the recorded one. */
	static final String RECORDED_WRITE_NOTE = "the recorded sensor keeps the write, but its inquiry and its stream stay as recorded: "
			+ "a sensor turned on adds no channel, and the rate stays 51.2 Hz; write to a unit to see the stream change";

	/** What the recorded sensor on USB says of itself when it connects: it keeps no state yet (bindings/CAPTURE.md). */
	static final String RECORDED_USB_NOTE = "this is the recorded sensor on USB, with no hardware: it replays a real Shimmer3R's recorded "
			+ "session, answers only what was recorded, and keeps nothing written to it";

	/** What it says after a write on USB: the write was answered, and what it reads back is what was recorded. */
	static final String RECORDED_USB_WRITE_NOTE = "the recorded sensor on USB keeps no write: it answered, then read back what was "
			+ "recorded, so the change is not there; write to a unit to see it stay";

	/**
	 * Hears the link drop: a session that ended other than by Disconnect, once the device had
	 * connected (one that never finished its handshake has nothing to come back to), with why and
	 * what was running. Called once, on a thread of its own.
	 */
	interface Dropped {
		void onDropped(String reason, AutoReconnect.Before before);
	}

	void onDropped(Dropped listener) {
		dropped = listener;
	}

	/** What the link is, for the banner of a reconnect: the Link figure. */
	String linkDescription() {
		return link.description();
	}

	/** Whether this is the recorded sensor (over Bluetooth or on USB) rather than a unit on a port. */
	boolean recorded() {
		return recorded;
	}

	String name() {
		synchronized (gate) {
			return f.name;
		}
	}

	boolean usb() {
		return usb;
	}

	/** What the device shows now. */
	Figures figures() {
		synchronized (gate) {
			Figures o = f.copy();
			ReceptionStats.Snapshot s = stats.snapshot(now(), false);
			o.samples = s.samples;
			o.missing = s.missing;
			o.reception = s.reception;
			o.delayMs = s.delayMs;
			o.worstDelayMs = s.maxDelayMs;
			o.sinceLastMs = s.sinceLastMs;
			o.recordingNow = recording != null;
			o.recordedRows = recording != null ? recording.rows() : f.recordedRows;
			o.busy = busy.get() > 0;
			return o;
		}
	}

	/** Ends the reception window, once a second: sets Rx /s. */
	void endWindow() {
		synchronized (gate) {
			f.rxPerSecond = stats.snapshot(now(), true).rxPerSecond();
		}
	}

	List<Channel> channels() {
		synchronized (gate) {
			return channels;
		}
	}

	// --- Connecting --------------------------------------------------------------------------------

	/** Opens the link and runs the handshake; false, saying why, if either fails, the link closed again. */
	boolean connect() {
		Session.Listener listener = new Session.Listener() {
			@Override
			public void onEvent(Event e) {
				Device.this.onEvent(e);
			}

			@Override
			public void onEnded(String reason) {
				Device.this.onEnded(reason);
			}
		};
		synchronized (gate) {
			f.connecting = true;
			f.ended = false;
			f.endReason = null;
			f.calibrationWarnings = new ArrayList<String>();
		}
		say("connecting over " + link.description());
		if (recorded) {
			say(usb ? RECORDED_USB_NOTE : RECORDED_NOTE);
		}
		try {
			if (usb) {
				dock = Session.dock(link, listener);
				dock.open(HANDSHAKE_MS);
			} else {
				bluetooth = Session.bluetooth(link, listener);
				bluetooth.open(HANDSHAKE_MS);
				probe();
			}
		} catch (Session.Failed e) {
			synchronized (gate) {
				f.connecting = false;
				f.ended = true;
				f.endReason = e.getMessage();
				f.lastError = e.getMessage();
			}
			say("ERROR did not connect: " + e.getMessage());
			closeSession();
			return false;
		}
		synchronized (gate) {
			f.connecting = false;
			connectedOnce = true;
		}
		return true;
	}

	/** Stops a stream, then ends the session and closes the link. */
	void disconnect() {
		disconnecting = true;
		if (figures().streaming()) {
			stop();
		}
		closeSession();
		synchronized (gate) {
			closeRecording("disconnected");
			endDrift("disconnected");
			f.ended = true;
			f.connecting = false;
			f.state = State.DISCONNECTED;
		}
		say("disconnected");
	}

	// --- Commands ------------------------------------------------------------------------------------

	boolean readBattery() {
		if (usb) {
			return run("read battery", () -> dockResult(DockProtocol::readBattery, DockResult.Request.READ_BATTERY));
		}
		return run("read battery", () -> bt(LogAndStreamProtocol::readBattery, Event.Type.BATTERY, STEP_MS, "the battery") != null);
	}

	boolean readStatus() {
		if (refusedOverUsb("read status")) {
			return false;
		}
		return run("read status", () -> bt(LogAndStreamProtocol::readStatus, Event.Type.STATUS, STEP_MS, "the status") != null);
	}

	/** Starts streaming, from READY; the figures count afresh. */
	boolean start() {
		if (refusedOverUsb("start")) {
			return false;
		}
		synchronized (gate) {
			stats.reset(f.rateHz, now());
			plot.clear();
		}
		return run("start", () -> {
			bt(LogAndStreamProtocol::startStreaming, (e, p) -> e == null && p.getState() == State.STREAMING, STEP_MS,
					"the stream to start");
			return true;
		});
	}

	boolean stop() {
		if (refusedOverUsb("stop")) {
			return false;
		}
		return run("stop", () -> {
			bt(LogAndStreamProtocol::stopStreaming, (e, p) -> e == null && p.getState() == State.READY, STEP_MS,
					"the stream to stop");
			return true;
		});
	}

	/** Starts streaming and SD logging together, from READY; the figures count afresh. */
	boolean startStreamingAndLogging() {
		if (refusedOverUsb("start")) {
			return false;
		}
		synchronized (gate) {
			stats.reset(f.rateHz, now());
			plot.clear();
		}
		return run("start streaming and logging", () -> {
			bt(LogAndStreamProtocol::startStreamingAndLogging, (e, p) -> e == null && p.getState() == State.STREAMING, STEP_MS,
					"the stream and the log to start");
			return true;
		});
	}

	/**
	 * Puts back what was running when the link dropped, on this device, which is the same sensor
	 * connected again (bindings/CAPTURE.md, "Reconnecting automatically"). The status is read, and the
	 * library's plan from it ({@link StreamResumeAction#plan}) says what to start: the firmware
	 * stops the stream on a lost link and leaves an SD log running, so a stream is started again, and
	 * the log too only if the status says it ended with the link. A recording that was open was saved
	 * when the link dropped, and goes on in a new file in {@code folder} once the stream is back. What
	 * to tell the user.
	 */
	String resume(AutoReconnect.Before before, File folder) {
		if (usb) {
			return "Reconnected to the sensor";
		}
		Event status = null;
		try {
			status = bt(LogAndStreamProtocol::readStatus, Event.Type.STATUS, STEP_MS, "the status");
		} catch (Session.Failed e) {
			say("WARN could not read the sensor's status (" + e.getMessage() + "), so what it still does is not known");
		}
		StreamResumeAction action = StreamResumeAction.plan(before.streaming, before.sdLogging,
				status == null ? null : DeviceStatus.of(status));
		if (before.streaming && before.sdLogging && status == null) {
			say("WARN could not read whether the SD log is still running, so only the stream is restarted");
		}
		String line = AutoReconnect.resumeLine(action, before);
		if (line != null) {
			say(line);
		}
		String told = "Reconnected to the sensor";
		if (action != StreamResumeAction.NONE) {
			if (!(action == StreamResumeAction.START_STREAMING_AND_LOGGING ? startStreamingAndLogging() : start())) {
				if (before.recording) {
					say("WARN the CSV recording was closed when the link dropped, its file saved; start a new one once it streams");
				}
				return "Reconnected, but the stream did not restart";
			}
			// The status read at the reconnect said the sensor was not yet streaming: read again now.
			readStatus();
			told = "Reconnected and streaming again";
		}
		if (before.recording && figures().streaming()) {
			try {
				startRecording(folder);
				say("the CSV recording was closed when the link dropped, its file saved; recording goes on in a new file");
			} catch (IOException e) {
				say("WARN the CSV recording was closed when the link dropped, its file saved, and a new one did not open: "
						+ e.getMessage());
			}
		} else if (before.recording) {
			say("WARN the CSV recording was closed when the link dropped, its file saved; start a new one once it streams");
		}
		return told;
	}

	/** Writes the sampling rate, as the Java driver does; the result's rate and message in the figures. */
	boolean setSamplingRate(double hz) {
		if (refusedOverUsb("sampling rate")) {
			return false;
		}
		synchronized (gate) {
			f.configurationResult = "writing " + Recording.number(hz) + " Hz";
		}
		return run("write the sampling rate", () -> bt((p, m, w) -> p.setSamplingRate(hz, m, w),
				Event.Type.CONFIGURATION_RESULT, 2 * STEP_MS, "the configuration write") != null);
	}

	/**
	 * The device's configuration to edit, from what the handshake (or the last write) read; null
	 * before. Nothing reaches the device until {@link #writeConfiguration}; close it when done.
	 */
	Configuration editConfiguration() {
		Session<LogAndStreamProtocol> b = bluetooth;
		Session<DockProtocol> d = dock;
		if (b != null) {
			return b.read(LogAndStreamProtocol::editConfiguration, null);
		}
		return d == null ? null : d.read(DockProtocol::editConfiguration, null);
	}

	/** The device's hardware, firmware and expansion board, as the handshake read them; null before. */
	DeviceIdentity identity() {
		Session<LogAndStreamProtocol> b = bluetooth;
		Session<DockProtocol> d = dock;
		if (b != null) {
			return b.read(LogAndStreamProtocol::getDeviceIdentity, null);
		}
		return d == null ? null : d.read(DockProtocol::getDeviceIdentity, null);
	}

	/** The configuration the device holds. */
	byte[] deviceConfiguration() {
		Session<LogAndStreamProtocol> b = bluetooth;
		Session<DockProtocol> d = dock;
		if (b != null) {
			return b.read(LogAndStreamProtocol::getConfiguration, new byte[0]);
		}
		return d == null ? new byte[0] : d.read(DockProtocol::getConfiguration, new byte[0]);
	}

	/**
	 * Read from device (bindings/CAPTURE.md, "The configuration"): reads the configuration again from
	 * the sensor, which replaces the copy the library holds, and says which bytes differ from that
	 * copy. A view that holds an edit takes it afresh, so unsaved edits go: the view asks first
	 * ({@link ConfigImage#readQuestion}). Nothing is written. The verdict, or null if the read did not
	 * finish.
	 */
	ConfigImage.Verdict readConfiguration() {
		byte[] held = deviceConfiguration();
		boolean read;
		if (usb) {
			read = run("read the configuration",
					() -> dockResult(DockProtocol::readConfiguration, DockResult.Request.READ_CONFIGURATION));
		} else {
			read = run("read the configuration", () -> command(LogAndStreamProtocol::readConfiguration, READ_CONFIGURATION,
					"the configuration read").values[0] == 1);
		}
		if (!read) {
			return null;
		}
		ConfigImage.Verdict verdict = ConfigImage.read(held, deviceConfiguration());
		double rate = usb ? configuredRate() : Double.NaN;
		synchronized (gate) {
			f.configurationImage = verdict.text;
			// A view takes the configuration afresh, as after a write.
			f.configurationWrites++;
			if (usb) {
				f.rateHz = rate;
			}
		}
		say(verdict.line());
		return verdict;
	}

	/**
	 * Writes configuration bytes (an edit's). Over Bluetooth, the ExG registers first if they changed,
	 * which the chips take from their own command, then the configuration, read back. Over USB, the
	 * changed 128-byte chunks, read back: the dock has no command for the ExG registers, which go as
	 * configuration bytes. A complete write's read-back is then compared with what was written, apart
	 * from the bytes the firmware rewrites ({@link ConfigImage#readBack}), and the verdict said.
	 */
	boolean writeConfiguration(byte[] bytes) {
		synchronized (gate) {
			f.configurationResult = "writing the configuration";
			f.configurationImage = null;
		}
		if (usb) {
			return run("write the configuration", () -> {
				boolean complete = dockResult((p, m, w) -> p.writeConfiguration(bytes, m, w), DockResult.Request.WRITE_CONFIGURATION);
				if (complete) {
					readBack(bytes);
				}
				return complete;
			});
		}
		return run("write the configuration", () -> {
			byte[] held = deviceConfiguration();
			if (bytes.length >= 30 && held.length >= 30
					&& !Arrays.equals(Arrays.copyOfRange(bytes, 10, 30), Arrays.copyOfRange(held, 10, 30))) {
				byte[] registers = Arrays.copyOfRange(bytes, 10, 30);
				Event exg = bt((p, m, w) -> p.writeExgRegisters(registers, m, w), Event.Type.CONFIGURATION_RESULT,
						2 * STEP_MS, "the ExG registers' write");
				if (exg.values[0] != 1) {
					return true;
				}
			}
			Event written = bt((p, m, w) -> p.writeConfiguration(bytes, m, w), Event.Type.CONFIGURATION_RESULT, 2 * STEP_MS,
					"the configuration write");
			if (written.values[0] == 1) {
				readBack(bytes);
			}
			return true;
		});
	}

	/** A complete write's verdict: the configuration as the device now holds it, read back, against what was written. */
	private void readBack(byte[] written) {
		Session<LogAndStreamProtocol> b = bluetooth;
		Session<DockProtocol> d = dock;
		List<RewrittenRange> none = Collections.<RewrittenRange>emptyList();
		List<RewrittenRange> rewritten = b != null ? b.read(LogAndStreamProtocol::getConfigRewrittenRanges, none)
				: d != null ? d.read(DockProtocol::getConfigRewrittenRanges, none) : none;
		ConfigImage.Verdict verdict = ConfigImage.readBack(written, deviceConfiguration(), ConfigImage.ranges(rewritten));
		synchronized (gate) {
			f.configurationImage = verdict.text;
		}
		say(verdict.line());
	}

	/**
	 * Save .bin: the working configuration image, which is the edit's bytes and not what the sensor
	 * holds, as a file in {@code folder}, named as a recording started now would be; its file.
	 */
	File saveConfigurationImage(File folder, byte[] bytes) throws IOException {
		String platform;
		String mac;
		synchronized (gate) {
			platform = f.platform == null ? "Shimmer3" : f.platform;
			mac = f.macAddress;
		}
		File file = new File(folder,
				ConfigImage.name(Recording.fileName(platform, mac, System.currentTimeMillis(), TimeZone.getDefault())));
		if (!folder.isDirectory() && !folder.mkdirs()) {
			throw new IOException("cannot make " + folder);
		}
		Files.write(file.toPath(), bytes);
		say(ConfigImage.savedLine(file.getName(), bytes.length));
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
			Figures now = figures();
			try {
				Configuration loaded = ExgCard.taker(identity(), now.eventMarkers, now.audio).apply(bytes);
				say(ConfigImage.loadedLine(name, bytes.length, Configure.changedBytes(bytes, held)));
				return loaded;
			} catch (IllegalArgumentException e) {
				problem = e.getMessage();
			}
		}
		say("ERROR " + name + ": " + problem);
		throw new IllegalArgumentException(name + ": " + problem);
	}

	/** Asks before a write: true to go on. */
	interface Confirm {
		boolean ask(String question);
	}

	/** What Write asks before it writes an Audio Recording that keeps raw audio. */
	static final String RAW_AUDIO_QUESTION = "Raw audio records speech. This Audio Recording keeps the raw audio the microphone "
			+ "hears, which is the speech of everyone near the device, and they need to know. Write it?";

	/** An edit ready to write: the firmware's checks made on it, and the question to ask first, if any. */
	static final class Checked {
		/** The edit's bytes, after the checks. */
		final byte[] bytes;
		/** How many bytes the firmware's checks changed; -1 where they were not made (over USB). */
		final int corrected;
		/** {@link #RAW_AUDIO_QUESTION} where the edit keeps raw audio and the device's own configuration does not; else null. */
		final String question;

		Checked(byte[] bytes, int corrected, String question) {
			this.bytes = bytes;
			this.corrected = corrected;
			this.question = question;
		}
	}

	/**
	 * Makes the firmware's own checks on an edit, as Write does first (bindings/CAPTURE.md, "The
	 * configuration"): what the device would correct when it takes the configuration is corrected in
	 * the edit, so that what is written is what reads back, and how many bytes that changed is said.
	 * Then whether Write must ask first: the edit's Audio Recording keeps raw audio, and the device's
	 * own configuration does not already. Over USB the dock protocol has no such checks, and no audio.
	 * Nothing reaches the device.
	 */
	Checked checkEdit(Configuration edit) {
		int corrected = -1;
		Session<LogAndStreamProtocol> b = bluetooth;
		if (b != null) {
			corrected = b.read(p -> edit.applyFirmwareRules(p), -1);
		}
		if (corrected >= 0) {
			synchronized (gate) {
				f.firmwareChecks = corrected;
			}
			say("configuration: the firmware's checks changed " + corrected + " byte(s) of the edit");
		}
		boolean already;
		try (Configuration held = editConfiguration()) {
			already = held != null && keepsRawAudio(held);
		}
		return new Checked(edit.getBytes(), corrected, keepsRawAudio(edit) && !already ? RAW_AUDIO_QUESTION : null);
	}

	/**
	 * Whether a configuration's Audio Recording keeps raw audio, by the setting as the library reads
	 * it: a byte the firmware takes for off (an unprovisioned 0xFF) is off. False where the device has
	 * no such setting.
	 */
	private static boolean keepsRawAudio(Configuration c) {
		try {
			return Configuration.audioModeRecordsSpeech((int) c.get("audio_mode"));
		} catch (IllegalArgumentException none) {
			return false;
		}
	}

	/**
	 * Write, as the configuration editor has it: the firmware's checks made on the edit
	 * ({@link #checkEdit}), the question asked where the edit keeps raw audio, then the bytes written
	 * ({@link #writeConfiguration}). False, with nothing written, if the answer is no.
	 */
	boolean writeEdit(Configuration edit, Confirm confirm) {
		Checked checked = checkEdit(edit);
		if (checked.question != null && !confirm.ask(checked.question)) {
			declined();
			return false;
		}
		return writeConfiguration(checked.bytes);
	}

	/** The answer to {@link #RAW_AUDIO_QUESTION} was no: nothing is written, and the result says so. */
	void declined() {
		String result = "not written: the Audio Recording chosen keeps raw audio, which records speech, and the answer was no";
		synchronized (gate) {
			f.configurationResult = result;
			f.configurationComplete = false;
		}
		say("configuration: " + result);
	}

	/** The device's calibrations, each sensor and range, as the library last read them; none over USB. */
	List<Calibration> calibrations() {
		Session<LogAndStreamProtocol> b = bluetooth;
		return b == null ? Collections.<Calibration>emptyList()
				: b.read(LogAndStreamProtocol::getCalibrations, Collections.<Calibration>emptyList());
	}

	/** The range each calibrated sensor's configuration has in use, by sensor, to mark it and choose it first. */
	Map<String, Long> rangesInUse() {
		Map<String, Long> inUse = new java.util.HashMap<String, Long>();
		Configuration c = usb ? null : editConfiguration();
		if (c == null) {
			return inUse;
		}
		try {
			for (Map.Entry<String, String> e : Configure.RANGE_SETTINGS.entrySet()) {
				try {
					inUse.put(e.getKey(), c.get(e.getValue()));
				} catch (IllegalArgumentException none) {
					// A sensor this device has not, or with one range.
				}
			}
		} finally {
			c.close();
		}
		return inUse;
	}

	/**
	 * Writes one sensor's calibration at one range, the offset (3), sensitivity (3) and alignment (9,
	 * row by row), as the Java driver writes one; read back.
	 */
	boolean writeCalibration(Calibration c, double[] values) {
		if (refusedOverUsb("write the calibration")) {
			return false;
		}
		double[] offset = Arrays.copyOfRange(values, 0, 3);
		double[] sensitivity = Arrays.copyOfRange(values, 3, 6);
		double[] alignment = Arrays.copyOfRange(values, 6, 15);
		synchronized (gate) {
			f.configurationResult = "writing the calibration";
		}
		return run("write the calibration",
				() -> bt((p, m, w) -> p.writeCalibration(c.sensorId, c.range, offset, sensitivity, alignment, m, w),
						Event.Type.CONFIGURATION_RESULT, 2 * STEP_MS, "the calibration write") != null);
	}

	/** The firmware's data-rate test for {@code seconds}: the link's throughput. */
	boolean dataRateTest(int seconds) {
		if (refusedOverUsb("data-rate test")) {
			return false;
		}
		synchronized (gate) {
			f.dataRate = "starting";
			f.dataRateMessage = null;
			f.dataRateSteadyKiBs = null;
			steadyFrom = null;
		}
		return run("data-rate test", () -> bt((p, m, w) -> p.startDataRateTest(seconds * 1000, m, w),
				Event.Type.DATA_RATE_RESULT, seconds * 1000L + STEP_MS, "the data-rate test") != null);
	}

	/**
	 * The firmware's factory self-test with one of its suites (0 everything, 1 the LEDs, 2 the chips, 3
	 * the LED operating states). The device answers nothing else until its report ends.
	 */
	boolean factoryTest(int suite) {
		say("factory test: " + Text.FACTORY_TEST_SUITES[suite] + "; the device answers nothing else until it ends");
		final Event[] result = new Event[1];
		if (usb) {
			return run("factory test", () -> {
				dock.step((p, m, w) -> p.startFactoryTest(suite, m, w), (e, p) -> {
					if (e != null && e.type == Event.Type.FACTORY_TEST_RESULT) {
						result[0] = e;
					}
					return result[0] != null && p.getState() != State.FACTORY_TESTING;
				}, FACTORY_TEST_MS, "the factory test");
				return true;
			});
		}
		return run("factory test", () -> {
			bt((p, m, w) -> p.startFactoryTest(suite, m, w), (e, p) -> {
				if (e != null && e.type == Event.Type.FACTORY_TEST_RESULT) {
					result[0] = e;
				}
				return result[0] != null && p.getState() != State.FACTORY_TESTING;
			}, FACTORY_TEST_MS, "the factory test");
			return true;
		});
	}

	/** Saves the last factory test's report as text in {@code folder}, as the device printed it; its file. */
	File saveFactoryReport(File folder) throws IOException {
		Event r;
		long at;
		String name;
		synchronized (gate) {
			r = f.factoryTest;
			at = f.factoryTestAtMs;
			name = f.name;
		}
		if (r == null) {
			throw new IOException("no factory test has run");
		}
		File file = new File(folder, Text.deviceFileName("shimmer-factory-test", name, at, "txt"));
		write(file, r.message == null ? "" : r.message);
		say("saved the factory test's report to " + file.getName());
		return file;
	}

	/**
	 * Tells the device to log to its SD card (its clock set first, unless it logs already), then reads
	 * the status, which alone says whether it logs.
	 */
	boolean startLogging() {
		if (refusedOverUsb("start logging")) {
			return false;
		}
		return run("start logging", () -> bt(LogAndStreamProtocol::startLogging, Event.Type.LOGGING_RESULT, STEP_MS,
				"SD logging") != null) && readStatus();
	}

	/** Tells the device to stop logging to its SD card, then reads the status. */
	boolean stopLogging() {
		if (refusedOverUsb("stop logging")) {
			return false;
		}
		return run("stop logging", () -> bt(LogAndStreamProtocol::stopLogging, Event.Type.LOGGING_RESULT, STEP_MS,
				"SD logging") != null) && readStatus();
	}

	/** Has the device rewrite its SD card's configuration file, if its configuration changed since. */
	boolean updateSdLogConfig() {
		if (refusedOverUsb("update the SD configuration file")) {
			return false;
		}
		return run("update the SD configuration file", () -> command(LogAndStreamProtocol::updateSdLogConfig,
				UPD_SDLOG_CFG, "the SD configuration file update") != null);
	}

	/** Reads the device's clock (in the figures), with this host's at the middle of the round trip. */
	boolean readClock() {
		return readClock(false);
	}

	/** Sets the device's clock from this host's (the device keeps UTC), then reads it back. */
	boolean setClock() {
		boolean set;
		if (usb) {
			set = run("set the clock", () -> dockResult(DockProtocol::setRealTimeClock, DockResult.Request.SET_REAL_TIME_CLOCK));
		} else {
			// Its ACK is the protocol's: one that never comes fails it, and ends the session.
			set = run("set the clock", () -> {
				bt(LogAndStreamProtocol::setRealTimeClock, (e, p) -> e == null, STEP_MS, "the clock's setting");
				return true;
			});
		}
		if (!set) {
			return false;
		}
		say("the clock set from this computer's");
		return readClock(false);
	}

	/** Flips the firmware's red-LED override, then reads the status, which says whether it is on. */
	boolean toggleLed() {
		if (refusedOverUsb("toggle the red LED")) {
			return false;
		}
		return run("toggle the red LED", () -> command(LogAndStreamProtocol::toggleLed, TOGGLE_LED,
				"the red LED toggle") != null) && readStatus();
	}

	/** Reads the Bluetooth module's own version text (in the figures, with the library's label for it). */
	boolean readBluetoothModule() {
		if (usb) {
			return run("read the Bluetooth module", () -> dockResult(DockProtocol::readBluetoothModuleVersion,
					DockResult.Request.READ_BLUETOOTH_MODULE_VERSION));
		}
		return run("read the Bluetooth module", () -> command(LogAndStreamProtocol::readBluetoothModuleVersion, BT_VERSION,
				"the Bluetooth module's version") != null);
	}

	/**
	 * Reads the device's clock every {@code seconds} while it is READY and no other command runs, and
	 * fits its drift; a new measurement each time.
	 */
	void startDrift(double seconds) {
		synchronized (gate) {
			endDrift(null);
			f.drift = new ClockDrift(System.currentTimeMillis());
			f.measuringDrift = true;
			driftTimer = Executors.newSingleThreadScheduledExecutor(r -> {
				Thread t = new Thread(r, "Device-drift");
				t.setDaemon(true);
				return t;
			});
			driftTimer.scheduleWithFixedDelay(() -> {
				boolean due;
				synchronized (gate) {
					due = f.measuringDrift && f.ready() && busy.get() == 0 && !clockBusy.get();
				}
				if (due) {
					readClock(true);
				}
			}, 0, (long) (seconds * 1000), TimeUnit.MILLISECONDS);
		}
		say("clock drift: measuring every " + Recording.number(seconds) + " s");
	}

	void stopDrift() {
		synchronized (gate) {
			endDrift("stopped");
		}
	}

	/** Saves the clock drift's samples as CSV in {@code folder}; its file. */
	File saveDrift(File folder) throws IOException {
		ClockDrift drift;
		String name;
		synchronized (gate) {
			drift = f.drift;
			name = f.name;
		}
		if (drift == null || drift.samples() == 0) {
			throw new IOException("no clock drift measured");
		}
		File file = new File(folder, Text.deviceFileName("shimmer-clock-drift", name, drift.startedAtMs, "csv"));
		write(file, drift.csv());
		say("saved " + drift.samples() + " clock-drift samples to " + file.getName());
		return file;
	}

	/** Records the stream to a new CSV file in {@code folder}, until it is stopped, the stream stops or the link drops. */
	File startRecording(File folder) throws IOException {
		if (usb) {
			throw new IOException(NOT_OVER_USB.get("record"));
		}
		File file;
		synchronized (gate) {
			if (!f.streaming() || channels.isEmpty()) {
				throw new IOException("records only while streaming");
			}
			closeRecording("a new recording");
			recording = new Recording(folder, f.platform, f.macAddress, channels, System.currentTimeMillis(), now());
			f.recording = recording.file;
			f.recordedRows = 0;
			file = recording.file;
		}
		say("recording to " + file.getName());
		return file;
	}

	void stopRecording() {
		synchronized (gate) {
			closeRecording("stopped");
		}
	}

	// --- The names (bindings/CAPTURE.md, "The names"), over Bluetooth or USB -------------------------

	/** Reads the name record: what failed, or null; the names are then {@link #names()}. */
	String readNames() {
		try {
			if (usb) {
				byte[][] record = new byte[1][];
				Event r = dockSession().step((p, m, w) -> p.readExpansionBoardMemory(DockProtocol.NAME_RECORD_OFFSET,
						DockProtocol.NAME_RECORD_SIZE, m, w), (e, p) -> {
							if (e != null && e.type == Event.Type.EXPANSION_BOARD_MEMORY) {
								record[0] = e.packet;
							}
							return e != null && e.type == Event.Type.DOCK_RESULT;
						}, STEP_MS, "the names read");
				if (!DockResult.of(r).isComplete() || record[0] == null) {
					return "the names read: " + DockResult.of(r).message;
				}
				dock.read(p -> p.readNames(record[0]), false);
				Names n = names();
				say("names: " + (n == null ? "-" : n.btClassic + ", " + n.ble + ", " + n.usbProduct + ", " + n.usbManufacturer));
				return null;
			}
			Event r = bt(LogAndStreamProtocol::readNames, Event.Type.NAMES_RESULT, STEP_MS, "the names read");
			return NamesResult.of(r).complete ? null : NamesResult.of(r).message;
		} catch (Session.Failed e) {
			return e.getMessage();
		}
	}

	/** Writes the names and reads them back: what failed, or null. */
	String writeNames(Names names) {
		try {
			if (usb) {
				byte[] record = dockSession().read(p -> p.buildNames(names), null);
				if (record == null) {
					return "the names: " + firstNameProblem(names);
				}
				Event r = dock.step((p, m, w) -> p.writeExpansionBoardMemory(DockProtocol.NAME_RECORD_OFFSET, record, m, w),
						(e, p) -> e != null && e.type == Event.Type.DOCK_RESULT, STEP_MS, "the names write");
				if (!DockResult.of(r).isComplete()) {
					return "the names write: " + DockResult.of(r).message;
				}
				String back = readNames();
				return back != null ? back : names.equals(names()) ? null : "the names read back differ from those written";
			}
			Event r = bt((p, m, w) -> p.writeNames(names, m, w), Event.Type.NAMES_RESULT, STEP_MS, "the names write");
			return NamesResult.of(r).complete ? null : NamesResult.of(r).message;
		} catch (Session.Failed e) {
			return e.getMessage();
		}
	}

	/** Writes this hardware's stock names and reads them back: what failed, or null. */
	String restoreStockNames() {
		if (usb) {
			return writeNames(new Names(stockName(Names.BT_CLASSIC), stockName(Names.BLE), stockName(Names.USB_PRODUCT),
					stockName(Names.USB_MANUFACTURER)));
		}
		try {
			Event r = bt(LogAndStreamProtocol::restoreStockNames, Event.Type.NAMES_RESULT, STEP_MS, "the names write");
			return NamesResult.of(r).complete ? null : NamesResult.of(r).message;
		} catch (Session.Failed e) {
			return e.getMessage();
		}
	}

	/** Arms the reboot on disconnect, so that the device takes new names: what failed, or null. */
	String armRebootOnDisconnect() {
		if (usb) {
			return NOT_OVER_USB.get("reboot on disconnect");
		}
		try {
			Event r = bt((p, m, w) -> p.setRebootOnDisconnect(true, m, w), Event.Type.COMMAND_RESULT, STEP_MS,
					"the reboot on disconnect");
			return r.values[0] == 1 ? null : r.message;
		} catch (Session.Failed e) {
			return e.getMessage();
		}
	}

	/** The names of the record last read, or read back; null before. */
	Names names() {
		Session<LogAndStreamProtocol> b = bluetooth;
		Session<DockProtocol> d = dock;
		if (b != null) {
			return b.read(LogAndStreamProtocol::getNames, null);
		}
		return d == null ? null : d.read(DockProtocol::getNames, null);
	}

	/** Whether the record last read is one the firmware takes; null before one is read. */
	Boolean namesValid() {
		Session<LogAndStreamProtocol> b = bluetooth;
		Session<DockProtocol> d = dock;
		if (b != null) {
			return b.read(LogAndStreamProtocol::getNamesValid, null);
		}
		return d == null ? null : d.read(DockProtocol::getNamesValid, null);
	}

	/** The platform that wrote the record last read, valid or not; null before one is read. */
	NamePlatform namesPlatform() {
		Session<LogAndStreamProtocol> b = bluetooth;
		Session<DockProtocol> d = dock;
		if (b != null) {
			return b.read(LogAndStreamProtocol::getNamesPlatform, null);
		}
		return d == null ? null : d.read(DockProtocol::getNamesPlatform, null);
	}

	/** The most characters of a name this device carries. */
	int nameLimit(int field) {
		Session<LogAndStreamProtocol> b = bluetooth;
		Session<DockProtocol> d = dock;
		return b != null ? b.read(p -> p.nameLimit(field), 0) : d == null ? 0 : d.read(p -> p.nameLimit(field), 0);
	}

	/** Why the device would not take {@code text} as this name; null if it would. */
	String nameProblem(int field, String text) {
		Session<LogAndStreamProtocol> b = bluetooth;
		Session<DockProtocol> d = dock;
		return b != null ? b.read(p -> p.nameProblem(field, text), "not connected")
				: d == null ? "not connected" : d.read(p -> p.nameProblem(field, text), "not connected");
	}

	/** The name {@code text} makes on this device. */
	String namePreview(int field, String text) {
		Session<LogAndStreamProtocol> b = bluetooth;
		Session<DockProtocol> d = dock;
		return b != null ? b.read(p -> p.namePreview(field, text), "")
				: d == null ? "" : d.read(p -> p.namePreview(field, text), "");
	}

	/** This hardware's stock name. */
	String stockName(int field) {
		Session<LogAndStreamProtocol> b = bluetooth;
		Session<DockProtocol> d = dock;
		return b != null ? b.read(p -> p.stockName(field), "") : d == null ? "" : d.read(p -> p.stockName(field), "");
	}

	private String firstNameProblem(Names names) {
		for (int field = 0; field < 4; field++) {
			String problem = nameProblem(field, names.get(field));
			if (problem != null) {
				return problem;
			}
		}
		return "the device is not identified";
	}

	// --- Event markers and audio recording (bindings/CAPTURE.md), over Bluetooth only ------------------

	/**
	 * Asks the device, once it is READY, whether its firmware records audio, then whether it has the
	 * event markers; neither changes the device. What each said is in the figures, and the
	 * configuration taken from now on has the settings the device has.
	 */
	private void probe() {
		probing = true;
		try {
			boolean asked = run("ask whether the firmware records audio",
					() -> bt(LogAndStreamProtocol::probeAudio, Event.Type.AUDIO_SUPPORT, STEP_MS, "the audio probe") != null);
			if (asked) {
				run("ask whether the firmware has the event markers", () -> bt(LogAndStreamProtocol::probeEventChannel,
						Event.Type.EVENT_STREAM_RESULT, STEP_MS, "the event markers' probe") != null);
			}
		} finally {
			probing = false;
		}
	}

	/** Why the event markers are not turned on or off: the probe did not say the firmware has them. */
	static final String NO_EVENT_MARKERS = "the firmware has not said it has the event markers";

	/**
	 * Turns the event markers on or off for this connection, from READY and only where the probe said
	 * the firmware has them: once on, the device sends every button and TTL record, in any state, the
	 * inputs' state first ({@link #markers}). The result is in the figures.
	 */
	boolean setEventMarkers(boolean on) {
		if (refusedOverUsb("event markers and audio")) {
			return false;
		}
		boolean has;
		synchronized (gate) {
			has = Boolean.TRUE.equals(f.eventMarkers);
		}
		if (!has) {
			say("WARN event markers " + (on ? "on" : "off") + ": " + NO_EVENT_MARKERS);
			return false;
		}
		return run("event markers " + (on ? "on" : "off"), () -> bt((p, m, w) -> p.setEventStream(on, m, w),
				Event.Type.EVENT_STREAM_RESULT, STEP_MS, "the event markers") != null);
	}

	/** Reads the event channel's status, shown in the library's words; or the library's refusal, where the device has not said it has the event markers. */
	boolean readEventStatus() {
		if (refusedOverUsb("event markers and audio")) {
			return false;
		}
		return run("read the event status", () -> {
			String refusal = statusRead(LogAndStreamProtocol::readEventChannelStatus, Event.Type.EVENT_CHANNEL_STATUS,
					"the event status");
			if (refusal != null) {
				synchronized (gate) {
					f.eventStatus = refusal;
				}
			}
			return true;
		});
	}

	/** Reads the audio recorder's status, shown in the library's words; or the library's refusal, where the device has not said it records audio. */
	boolean readAudioStatus() {
		if (refusedOverUsb("event markers and audio")) {
			return false;
		}
		return run("read the audio status", () -> {
			String refusal = statusRead(LogAndStreamProtocol::readAudioStatus, Event.Type.AUDIO_STATUS, "the audio status");
			if (refusal != null) {
				synchronized (gate) {
					f.audioStatus = refusal;
				}
			}
			return true;
		});
	}

	/**
	 * A status read the library sends only where its probe said yes. It ends with the status's event
	 * (null), or with the library's refusal, saying why: the DISCARDED among the call's own events.
	 */
	private String statusRead(Session.Call<LogAndStreamProtocol> call, Event.Type type, String what) throws Session.Failed {
		final String[] refusal = new String[1];
		final boolean[] called = new boolean[1];
		Event status = bt(call, (e, p) -> {
			if (e == null) {
				// The call's own output has been applied: refused, if it said so there.
				boolean refused = !called[0] && refusal[0] != null;
				called[0] = true;
				return refused;
			}
			if (e.type == Event.Type.DISCARDED && !called[0]) {
				refusal[0] = e.message;
			}
			return e.type == type;
		}, STEP_MS, what);
		return status == null ? refusal[0] : null;
	}

	// --- The SD card over Bluetooth (bindings/CAPTURE.md, "The SD card") ------------------------------

	/** An SD call's result, complete or not; Failed if the session could not finish it. */
	SdResult sd(Session.Call<LogAndStreamProtocol> call, long ms, String what) throws Session.Failed {
		if (usb) {
			throw new Session.Failed(NOT_OVER_USB.get("SD card"));
		}
		return SdResult.of(bt(call, Event.Type.SD_RESULT, ms, what));
	}

	/**
	 * Downloads a file from {@code offset} to its end: {@code onData} gets each verified run of bytes
	 * with its offset in the file; the result once READY again. The protocol ends every download
	 * itself, so this has no time limit of its own; {@link #sdAbort()} stops it.
	 */
	SdResult sdDownload(String path, long offset, BiConsumer<Long, byte[]> onData) throws Session.Failed {
		if (usb) {
			throw new Session.Failed(NOT_OVER_USB.get("SD card"));
		}
		final SdResult[] result = new SdResult[1];
		bt((p, m, w) -> p.sdDownload(path, offset, m, w), (e, p) -> {
			if (e != null && e.type == Event.Type.SD_DATA) {
				onData.accept(e.sdOffset, e.packet);
			}
			if (e != null && e.type == Event.Type.SD_RESULT) {
				result[0] = SdResult.of(e);
			}
			return result[0] != null && p.getState() != State.TRANSFERRING;
		}, 0, "the SD download of " + path);
		return result[0];
	}

	void sdAbort() {
		Session<LogAndStreamProtocol> b = bluetooth;
		if (b != null) {
			b.send(LogAndStreamProtocol::sdAbort);
		}
	}

	/** Where a file downloaded from {@code cardPath} goes for Consensys to import it. */
	String sdBackupPath(String cardPath, String importStamp) {
		Session<LogAndStreamProtocol> b = bluetooth;
		return b == null ? cardPath : b.read(p -> p.sdBackupPath(cardPath, importStamp), cardPath);
	}

	/**
	 * A data path's companion of a kind, from the library: the file (an index into the kind's
	 * extensions, or {@link com.shimmerresearch.hostcore.logandstream.SdCompanionKind#NO_EXTENSION}) or the
	 * folder the firmware writes beside it. Null without a session, or where there is none.
	 */
	String sdCompanionPath(String dataPath, int kind, int extension) {
		Session<LogAndStreamProtocol> b = bluetooth;
		return b == null ? null : b.read(p -> p.sdCompanionPath(dataPath, kind, extension), null);
	}

	/** The data file a file written beside one goes with, from the library; null for any other path, or without a session. */
	String sdDataPathForCompanion(String path) {
		Session<LogAndStreamProtocol> b = bluetooth;
		return b == null ? null : b.read(p -> p.sdDataPathForCompanion(path), null);
	}

	/** Logs a line as this device's: for what a view does with it. */
	/** Whether a write's result says something went to the device (not "nothing written"). */
	private static boolean wroteSomething(String message) {
		return message == null || !message.contains("nothing written");
	}

	void note(String line) {
		say(line);
	}

	/** Waits until {@code condition} holds, or {@code ms} pass; whether it held. */
	static boolean await(BooleanSupplier condition, long ms) {
		long until = System.nanoTime() + ms * 1_000_000;
		while (!condition.getAsBoolean()) {
			if (System.nanoTime() > until) {
				return false;
			}
			try {
				Thread.sleep(10);
			} catch (InterruptedException e) {
				Thread.currentThread().interrupt();
				return false;
			}
		}
		return true;
	}

	// --- Internals -------------------------------------------------------------------------------------

	private interface Body {
		boolean run() throws Session.Failed;
	}

	/** A command: false, logged and counted, if it could not finish. */
	private boolean run(String what, Body body) {
		if ((usb ? dock : bluetooth) == null) {
			say("WARN " + what + ": not connected");
			return false;
		}
		busy.incrementAndGet();
		try {
			return body.run();
		} catch (Session.Failed e) {
			synchronized (gate) {
				f.errors++;
				f.lastError = e.getMessage();
			}
			say("ERROR " + what + ": " + e.getMessage());
			return false;
		} finally {
			busy.decrementAndGet();
		}
	}

	private boolean refusedOverUsb(String command) {
		if (!usb) {
			return false;
		}
		say("WARN " + NOT_OVER_USB.get(command));
		return true;
	}

	private Event bt(Session.Call<LogAndStreamProtocol> call, Session.Settle<LogAndStreamProtocol> settle, long ms,
			String what) throws Session.Failed {
		Session<LogAndStreamProtocol> b = bluetooth;
		if (b == null) {
			throw new Session.Failed("not connected");
		}
		return b.step(call, settle, ms, what);
	}

	private Event bt(Session.Call<LogAndStreamProtocol> call, Event.Type type, long ms, String what) throws Session.Failed {
		return bt(call, (e, p) -> e != null && e.type == type, ms, what);
	}

	/** A command that ends with one COMMAND_RESULT for its opcode. */
	private Event command(Session.Call<LogAndStreamProtocol> call, int opcode, String what) throws Session.Failed {
		return bt(call, (e, p) -> e != null && e.type == Event.Type.COMMAND_RESULT && (int) e.values[1] == opcode, STEP_MS,
				what);
	}

	private Session<DockProtocol> dockSession() throws Session.Failed {
		Session<DockProtocol> d = dock;
		if (d == null) {
			throw new Session.Failed("not connected");
		}
		return d;
	}

	/** A dock request, ending with its DOCK_RESULT: whether it was complete. */
	private boolean dockResult(Session.Call<DockProtocol> call, DockResult.Request request) throws Session.Failed {
		Event r = dockSession().step(call,
				(e, p) -> e != null && e.type == Event.Type.DOCK_RESULT && DockResult.of(e).request == request, STEP_MS,
				request.toString().toLowerCase(Locale.ROOT).replace('_', ' '));
		return DockResult.of(r).isComplete();
	}

	private boolean readClock(boolean forDrift) {
		if (!clockBusy.compareAndSet(false, true)) {
			return false;
		}
		try {
			if ((usb ? dock : bluetooth) == null) {
				return false;
			}
			double sent = wall();
			final Long[] deviceMs = new Long[1];
			try {
				if (usb) {
					Event r = dockSession().step(DockProtocol::readRealTimeClock, (e, p) -> {
						if (e != null && e.type == Event.Type.REAL_TIME_CLOCK) {
							deviceMs[0] = e.realTimeClockMs;
						}
						return e != null && e.type == Event.Type.DOCK_RESULT
								&& DockResult.of(e).request == DockResult.Request.READ_REAL_TIME_CLOCK;
					}, STEP_MS, "the device's clock");
					if (!DockResult.of(r).isComplete() || deviceMs[0] == null) {
						throw new Session.Failed(DockResult.of(r).message);
					}
				} else {
					deviceMs[0] = bt(LogAndStreamProtocol::readRealTimeClock, Event.Type.REAL_TIME_CLOCK, STEP_MS,
							"the device's clock").realTimeClockMs;
				}
			} catch (Session.Failed e) {
				synchronized (gate) {
					f.errors++;
					f.lastError = e.getMessage();
				}
				say("ERROR read the clock: " + e.getMessage());
				return false;
			}
			double back = wall();
			ClockDrift.Reading reading = new ClockDrift.Reading(deviceMs[0], sent, back);
			String said = null;
			synchronized (gate) {
				f.clock = reading;
				if (forDrift && f.measuringDrift && f.drift != null) {
					Double step = f.drift.add(reading, back - now());
					if (step != null) {
						said = "WARN this computer's clock stepped by " + Text.difference(step) + ": the drift's fit starts again";
					}
				}
			}
			if (said != null) {
				say(said);
			}
			if (!forDrift) {
				say("the clock: " + Text.difference(reading.offsetMs()) + " from this computer's (round trip "
						+ Text.number(reading.roundTripMs, 0) + " ms)");
			}
			return true;
		} finally {
			clockBusy.set(false);
		}
	}

	private void closeSession() {
		Session<LogAndStreamProtocol> b = bluetooth;
		Session<DockProtocol> d = dock;
		if (b != null) {
			b.close();
		}
		if (d != null) {
			d.close();
		}
	}

	/** The session ended without Disconnect: the link was lost, or the protocol failed. Under the session's lock. */
	private void onEnded(String why) {
		if (disconnecting) {
			return;
		}
		AutoReconnect.Before before;
		boolean lost;
		synchronized (gate) {
			before = atDrop != null ? atDrop
					: new AutoReconnect.Before(f.streaming(), f.status != null && f.status.sdLogging, recording != null);
			atDrop = null;
			lost = connectedOnce;
			f.ended = true;
			f.endReason = why;
			closeRecording("the link was lost");
			endDrift("the session ended");
		}
		say("WARN the session ended: " + why);
		Dropped listener = lost ? dropped : null;
		// Frees the protocol, off the session's lock; then whoever reconnects hears of it.
		Thread closer = new Thread(() -> {
			closeSession();
			if (listener != null) {
				listener.onDropped(why, before);
			}
		}, "Device-close");
		closer.setDaemon(true);
		closer.start();
	}

	/** Every event the protocol reports, under the session's lock. */
	private void onEvent(Event e) {
		List<String> lines = new ArrayList<String>();
		synchronized (gate) {
			switch (e.type) {
			case STATE_CHANGED:
				State was = f.state;
				f.state = e.state;
				if (was == State.STREAMING && e.state != State.STREAMING) {
					if (e.state == State.DISCONNECTED || e.state == State.FAILED) {
						// The stream ended with its link: what was running, for a reconnect to put back.
						atDrop = new AutoReconnect.Before(true, f.status != null && f.status.sdLogging, recording != null);
					}
					closeRecording("the stream stopped");
				}
				break;
			case INITIALISED: {
				boolean warned = !f.calibrationWarnings.isEmpty();
				initialised(e.message);
				lines.add("ready: " + e.message);
				// The library's calibration warnings, once a connection: the values stay as stored.
				if (!warned) {
					for (String w : f.calibrationWarnings) {
						lines.add("WARN calibration: " + w);
					}
				}
				break;
			}
			case SAMPLE:
				onSample(e.values);
				break;
			case ERROR:
				f.errors++;
				f.lastError = e.message;
				lines.add("ERROR " + e.message);
				break;
			case DISCARDED:
				lines.add("WARN " + e.message);
				break;
			case LINK_LOST:
				if (!disconnecting) {
					f.linkLost++;
					lines.add("WARN the link was lost: " + e.message);
				}
				break;
			case DATA_RATE_PROGRESS:
			case DATA_RATE_RESULT:
				dataRate(e, lines);
				break;
			case CONFIGURATION_RESULT: {
				boolean complete = e.values[0] == 1;
				f.configurationResult = e.message;
				f.configurationComplete = complete;
				f.rateHz = e.values[1];
				f.configurationWrites++;
				lines.add((complete ? "" : "WARN ") + e.message);
				if (recorded && wroteSomething(e.message)) {
					lines.add(RECORDED_WRITE_NOTE);
				}
				break;
			}
			case BATTERY:
				f.batteryDetail = e.battery;
				f.batteryText = e.message;
				if (Double.isNaN(f.battery) || batteryIndex < 0) {
					f.battery = e.battery.percent;
				}
				lines.add("battery: " + e.message);
				break;
			case STATUS:
				f.status = DeviceStatus.of(e);
				f.statusText = e.message;
				lines.add("status: " + e.message);
				break;
			case FACTORY_TEST_RESULT:
				f.factoryTest = e;
				f.factoryTestAtMs = System.currentTimeMillis();
				lines.add((Text.factoryTestPassed(e) ? "" : (int) e.values[1] == Event.FACTORY_TEST_REFUSED ? "WARN " : "ERROR ")
						+ "factory test, " + Text.factoryTestSummary(e));
				break;
			case COMMAND_RESULT:
				commandResult(e, lines);
				break;
			case LOGGING_RESULT:
				f.loggingResult = e.message;
				lines.add((e.values[0] == 1 ? "" : "WARN ") + e.message);
				break;
			case SD_RESULT: {
				// A listing says itself in the view; each other result is logged.
				SdResult sd = SdResult.of(e);
				if (sd.command != SdResult.LIST_DIRECTORY || !sd.complete) {
					lines.add((sd.complete ? "" : "WARN ") + sd.message);
				}
				break;
			}
			case NAMES_RESULT:
				lines.add((NamesResult.of(e).complete ? "" : "WARN ") + e.message);
				break;
			case AUDIO_SUPPORT:
				f.audio = bluetooth.read(LogAndStreamProtocol::getAudio, null);
				lines.add(e.message);
				break;
			case EVENT_STREAM_RESULT: {
				EventStreamResult result = EventStreamResult.of(e);
				f.eventMarkers = bluetooth.read(LogAndStreamProtocol::getEventChannel, null);
				if (probing) {
					// The probe's: a firmware without the event markers is no warning. Acknowledged, it
					// is itself a turning off.
					if (result.complete) {
						f.eventStream = false;
					}
					lines.add(e.message);
					break;
				}
				f.eventStreamResult = e.message;
				if (result.complete) {
					f.eventStream = result.enabled;
					if (result.enabled) {
						markers.optedIn();
					}
				}
				lines.add((result.complete ? "" : "WARN ") + e.message);
				break;
			}
			case EVENT_RECORD: {
				// Listed in the view, not logged: a TTL input can send many a second. While the device
				// streams, an edge or a loss of edges is drawn on the plot too.
				EventRecord eventRecord = EventRecord.of(e);
				markers.add(eventRecord);
				if (f.streaming() && new Markers.Row(eventRecord).drawn()) {
					plot.mark(eventRecord.ticks, eventRecord.message, eventRecord.channel);
				}
				break;
			}
			case EVENT_CHANNEL_STATUS:
				f.eventStatus = e.message;
				lines.add("event status: " + e.message);
				break;
			case AUDIO_STATUS:
				f.audioStatus = e.message;
				lines.add("audio status: " + e.message);
				break;
			case DOCK_RESULT:
				dockResult(DockResult.of(e), lines);
				break;
			default:
				break;
			}
		}
		for (String line : lines) {
			say(line);
		}
	}

	/** Under the device's lock, and the session's. */
	private void initialised(String summary) {
		f.hardware = summary;
		List<CalibrationWarning> warnings = usb ? dock.read(DockProtocol::getCalibrationWarnings, null)
				: bluetooth.read(LogAndStreamProtocol::getCalibrationWarnings, null);
		List<String> messages = new ArrayList<String>();
		if (warnings != null) {
			for (CalibrationWarning w : warnings) {
				messages.add(w.message);
			}
		}
		f.calibrationWarnings = messages;
		if (usb) {
			f.rateHz = configuredRate();
			DeviceIdentity identity = dock.read(DockProtocol::getDeviceIdentity, null);
			f.platform = identity != null && identity.hardwareVersion == 10 ? "Shimmer3R" : "Shimmer3";
			f.macAddress = dock.read(DockProtocol::getMacAddress, null);
			return;
		}
		Session<LogAndStreamProtocol> b = bluetooth;
		f.rateHz = b.read(LogAndStreamProtocol::getSamplingRate, Double.NaN);
		List<Channel> before = channels;
		channels = b.read(LogAndStreamProtocol::getChannels, Collections.<Channel>emptyList());
		if (!sameColumns(before, channels)) {
			// The plot's points are indexed by channel: those of another channel list cannot be drawn.
			plot.clear();
		}
		timestampIndex = indexOf(channels, "Timestamp");
		rawTimestampIndex = -1;
		for (int i = 0; i < channels.size() && rawTimestampIndex < 0; i++) {
			if (channels.get(i).name.equals("Timestamp") && channels.get(i).format == Channel.Format.RAW) {
				rawTimestampIndex = i;
			}
		}
		arrivalIndex = indexOf(channels, "System_Timestamp");
		batteryIndex = indexOf(channels, "Batt_Percentage");
		prrIndex = indexOf(channels, "Packet_Reception_Rate_Trial");
		DeviceIdentity identity = b.read(LogAndStreamProtocol::getDeviceIdentity, null);
		f.platform = identity != null && identity.hardwareVersion == 10 ? "Shimmer3R" : "Shimmer3";
		f.macAddress = b.read(LogAndStreamProtocol::getMacAddress, null);
		if (!(link instanceof RecordedSensor) && f.macAddress != null && !f.name.startsWith("Shimmer")) {
			// Named as it advertises: Shimmer3R-2F31.
			f.name = f.platform + "-" + f.macAddress.substring(f.macAddress.length() - 4);
		}
	}

	/** The sampling rate a docked device's configuration sets: the dock has no channel list to give it. */
	private double configuredRate() {
		Configuration c = dock.read(DockProtocol::editConfiguration, null);
		if (c == null) {
			return Double.NaN;
		}
		try {
			return c.getSamplingRate();
		} finally {
			c.close();
		}
	}

	/** Under the device's lock. */
	private void onSample(double[] v) {
		double arrival = arrivalIndex >= 0 ? v[arrivalIndex] : System.currentTimeMillis();
		double deviceMs = timestampIndex >= 0 ? v[timestampIndex] : Double.NaN;
		stats.onSample(deviceMs, arrival, now());
		if (prrIndex >= 0) {
			f.prr = v[prrIndex];
		}
		if (batteryIndex >= 0) {
			f.battery = v[batteryIndex];
		}
		if (recording != null) {
			try {
				recording.append(v, arrival, now());
			} catch (IOException e) {
				f.errors++;
				f.lastError = "the recording failed: " + e.getMessage();
				closeRecording("it failed");
			}
		}
		// Plotted on the device's own clock, which is monotonic; arrival times step back within a
		// chunk of the link.
		plot.add(Double.isNaN(deviceMs) ? arrival : deviceMs, v,
				rawTimestampIndex >= 0 && !Double.isNaN(v[rawTimestampIndex]) ? (long) v[rawTimestampIndex] : -1);
	}

	/** Under the device's lock. */
	private void commandResult(Event e, List<String> lines) {
		boolean complete = e.values[0] == 1;
		int opcode = (int) e.values[1];
		if (opcode == BT_VERSION) {
			if (complete) {
				lines.add(bluetoothModuleRead(e.message));
			} else {
				lines.add("WARN Bluetooth module: " + e.message);
			}
			return;
		}
		if (opcode == UPD_SDLOG_CFG) {
			f.sdConfigResult = e.message;
		}
		lines.add((complete ? "" : "WARN ") + e.message);
	}

	/**
	 * The Bluetooth module's text as read: kept in the figures with the library's label for it, which
	 * is what the app shows. The event log's line. Under the device's lock, and the session's.
	 */
	private String bluetoothModuleRead(String message) {
		String text = message == null ? "" : message;
		String label = usb ? dock.read(p -> p.bluetoothModuleLabel(text), null)
				: bluetooth.read(p -> p.bluetoothModuleLabel(text), null);
		f.bluetoothModule = text.trim();
		f.bluetoothModuleShown = Text.bluetoothModuleShown(label);
		return Text.bluetoothModuleLogLine(label, text);
	}

	/** Under the device's lock. */
	private void dataRate(Event e, List<String> lines) {
		DataRate r = DataRate.of(e);
		if (steadyFrom == null && r.elapsedMs >= STEADY_FROM_MS) {
			steadyFrom = new long[] { r.bytes, r.elapsedMs };
		}
		String figures = Text.number(r.kibPerSecond, 2) + " KiB/s";
		if (r.missingPackets > 0 || r.droppedBytes > 0) {
			figures += ", " + r.missingPackets + " missing, " + r.droppedBytes + " B dropped";
		}
		if (e.type == Event.Type.DATA_RATE_RESULT) {
			f.dataRate = figures;
			f.dataRateMessage = e.message;
			if (steadyFrom != null && r.elapsedMs > steadyFrom[1]) {
				f.dataRateSteadyKiBs = (double) (r.bytes - steadyFrom[0]) / (r.elapsedMs - steadyFrom[1]) * 1000 / 1024;
			}
			lines.add((r.complete && r.missingPackets == 0 && r.droppedBytes == 0 ? "" : "WARN ") + "data-rate test: "
					+ (e.message == null ? figures : e.message));
		} else {
			f.dataRate = figures + " ...";
		}
	}

	/** Under the device's lock, and the session's. */
	private void dockResult(DockResult r, List<String> lines) {
		switch (r.request) {
		case READ_BLUETOOTH_MODULE_VERSION:
			if (r.isComplete()) {
				lines.add(bluetoothModuleRead(r.message));
				return;
			}
			break;
		case WRITE_CONFIGURATION:
			f.configurationResult = r.message;
			f.configurationComplete = r.isComplete();
			f.rateHz = configuredRate();
			f.configurationWrites++;
			if (recorded && wroteSomething(r.message)) {
				lines.add(RECORDED_USB_WRITE_NOTE);
			}
			break;
		case READ_BATTERY:
		case READ_REAL_TIME_CLOCK:
		case READ_EXPANSION_BOARD_MEMORY:
			if (r.isComplete()) {
				return; // the battery's, the clock's and the memory's own events said it
			}
			break;
		default:
			break;
		}
		lines.add((r.isComplete() ? "" : "WARN ") + r.message);
	}

	/** Under the device's lock; a null {@code why} says nothing. */
	private void endDrift(String why) {
		if (driftTimer != null) {
			driftTimer.shutdownNow();
			driftTimer = null;
		}
		if (!f.measuringDrift) {
			return;
		}
		f.measuringDrift = false;
		if (why != null) {
			sayLater("clock drift: " + why + " after " + (f.drift == null ? 0 : f.drift.samples()) + " samples");
		}
	}

	/** Under the device's lock. */
	private void closeRecording(String why) {
		Recording r = recording;
		if (r == null) {
			return;
		}
		recording = null;
		f.recordedRows = r.rows();
		try {
			r.close();
			sayLater("saved " + r.rows() + " samples to " + r.file.getName() + " (" + why + ")");
		} catch (IOException e) {
			sayLater("ERROR the recording did not close: " + e.getMessage());
		}
	}

	/** Logs off the device's lock, for what happens under it. */
	private void sayLater(String line) {
		Thread t = new Thread(() -> say(line), "Device-log");
		t.setDaemon(true);
		t.start();
	}

	private void say(String line) {
		log.say(line);
	}

	private static void write(File file, String text) throws IOException {
		File folder = file.getParentFile();
		if (folder != null && !folder.isDirectory() && !folder.mkdirs()) {
			throw new IOException("cannot make " + folder);
		}
		Files.write(file.toPath(), text.getBytes(StandardCharsets.UTF_8));
	}

	private static boolean sameColumns(List<Channel> a, List<Channel> b) {
		if (a == null || a.size() != b.size()) {
			return false;
		}
		for (int i = 0; i < a.size(); i++) {
			if (!a.get(i).name.equals(b.get(i).name) || a.get(i).format != b.get(i).format) {
				return false;
			}
		}
		return true;
	}

	private static int indexOf(List<Channel> channels, String name) {
		for (int i = 0; i < channels.size(); i++) {
			if (channels.get(i).name.equals(name) && channels.get(i).format == Channel.Format.CALIBRATED) {
				return i;
			}
		}
		return -1;
	}

	private static long now() {
		return System.nanoTime() / 1_000_000;
	}

	private static long wall() {
		return System.currentTimeMillis();
	}
}
