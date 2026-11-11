package com.shimmerresearch.logandstream.capture;

import java.io.File;
import java.io.IOException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.function.BooleanSupplier;

import com.shimmerresearch.logandstream.Channel;
import com.shimmerresearch.logandstream.DeviceIdentity;
import com.shimmerresearch.logandstream.Event;
import com.shimmerresearch.logandstream.LogAndStreamProtocol.State;
import com.shimmerresearch.logandstream.LogAndStreamSession;

/**
 * One device on one link: connect, start, stop, record and disconnect, and the figures
 * bindings/CAPTURE.md has every Capture app show. The protocol is the library's, run by the
 * binding's {@link LogAndStreamSession}; this only counts, records and keeps what the plot shows.
 * No Swing here, so that it runs headless in the tests.
 * <p>
 * Events arrive on the session's event thread; the window reads the figures on its own, so what
 * both touch is volatile or synchronised.
 */
final class Device {

	/** Where the device says what it and the app did, a line at a time. */
	interface Log {
		void say(String line);
	}

	/** After a stop, how long to wait for the device's ACK before closing the link anyway. */
	private static final long STOP_WAIT_MS = 2000;
	/** After a link loss is reported, how long to wait for the protocol to take it in. */
	private static final long LOSS_WAIT_MS = 1000;
	/** A stream with no sample for this long is marked stalled. */
	private static final long STALLED_MS = 1000;

	private final Link link;
	private final Log log;
	private final String linkName;
	final ReceptionStats stats;
	final PlotBuffer plot = new PlotBuffer();

	private LogAndStreamSession session;
	private volatile String name;
	private volatile boolean active;
	/** Why the session ended, once it has; null while it runs or before it starts. */
	private volatile String ended;
	private volatile List<Channel> channels = Collections.emptyList();
	private volatile int timestampIndex = -1;
	private volatile int arrivalIndex = -1;
	private volatile int plotTimeIndex = -1;
	private volatile int batteryIndex = -1;
	private volatile int prrIndex = -1;
	private volatile String summary;
	private volatile String platform = "Shimmer3";
	private volatile String macAddress;
	private volatile double battery = Double.NaN;
	private volatile double prr = Double.NaN;
	private volatile int errors;
	private volatile String lastError;
	private volatile int linkLosses;
	private Recording recording;
	private final Object recordingLock = new Object();

	Device(String name, Link link, Log log) {
		this.name = name;
		this.link = link;
		this.log = log;
		this.linkName = link.description();
		this.stats = new ReceptionStats(now());
	}

	String name() {
		return name;
	}

	/** The library's state, or DISCONNECTED (with why, if the session ended other than by Disconnect). */
	String state() {
		LogAndStreamSession s = session;
		if (s == null || !active) {
			return ended == null || ended.equals("disconnected") ? "DISCONNECTED" : "DISCONNECTED (" + ended + ")";
		}
		return s.getState().name();
	}

	boolean is(State state) {
		LogAndStreamSession s = session;
		return s != null && active && s.getState() == state;
	}

	boolean isConnected() {
		return active;
	}

	List<Channel> channels() {
		return channels;
	}

	/** Opens the link and starts the handshake; READY once it is done. */
	synchronized void connect() throws IOException {
		if (active) {
			return;
		}
		ended = null;
		errors = 0;
		lastError = null;
		final LogAndStreamSession s = new LogAndStreamSession(link::write, this::onEvent);
		session = s;
		try {
			link.open(new Link.Receiver() {
				@Override
				public void onBytes(byte[] bytes) {
					s.onBytes(bytes);
				}

				@Override
				public void onLost(String reason) {
					linkLosses++;
					log.say("link lost: " + reason);
					shut(reason, true);
				}
			});
		} catch (IOException e) {
			s.close();
			session = null;
			ended = e.getMessage();
			throw e;
		}
		active = true;
		log.say("connecting over " + linkName);
		s.connect();
	}

	/** Starts streaming, from READY; the figures count afresh. */
	void start() {
		LogAndStreamSession s = session;
		if (s == null || !is(State.READY)) {
			return;
		}
		stats.reset(s.getSamplingRate(), now());
		plot.clear();
		s.startStreaming();
	}

	void stop() {
		LogAndStreamSession s = session;
		if (s != null && is(State.STREAMING)) {
			s.stopStreaming();
		}
	}

	/** Records the stream to a new CSV file in {@code folder}, until it is stopped, the stream stops or the link drops. */
	File startRecording(File folder) throws IOException {
		if (!is(State.STREAMING)) {
			throw new IOException("records only while streaming");
		}
		synchronized (recordingLock) {
			closeRecording("a new recording");
			recording = new Recording(folder, platform, macAddress, channels, System.currentTimeMillis(), now());
			log.say("recording to " + recording.file);
			return recording.file;
		}
	}

	void stopRecording() {
		closeRecording("stopped");
	}

	boolean isRecording() {
		synchronized (recordingLock) {
			return recording != null;
		}
	}

	/** Stops a stream, then reports the link lost to the protocol and closes the link. */
	void disconnect() {
		LogAndStreamSession s = session;
		if (s == null || !active) {
			return;
		}
		if (s.getState() == State.STREAMING) {
			s.stopStreaming();
			await(() -> s.getState() != State.STREAMING && s.getState() != State.STOPPING, STOP_WAIT_MS);
		}
		shut("disconnected", false);
	}

	/**
	 * The figures bindings/CAPTURE.md lists that this app has, as name and value. Rx /s counts the
	 * samples since the call before, so the window calls it once a second.
	 */
	List<String[]> figures() {
		ReceptionStats.Snapshot s = stats.snapshot(now(), true);
		LogAndStreamSession session = this.session;
		boolean streaming = is(State.STREAMING);
		List<String[]> rows = new ArrayList<String[]>();
		rows.add(row("Device", name));
		rows.add(row("Link", linkName));
		rows.add(row("State", state()));
		rows.add(row("Rate Hz", session == null ? "-" : number(session.getSamplingRate(), 1)));
		rows.add(row("Rx /s", number(s.rxPerSecond(), 1)));
		rows.add(row("Samples", Long.toString(s.samples)));
		rows.add(row("Missing", Long.toString(s.missing)));
		rows.add(row("Reception", Double.isNaN(s.reception) ? "-" : number(s.reception, 1) + " %"));
		rows.add(row("PRR", Double.isNaN(prr) ? "-" : number(prr, 1) + " %"));
		rows.add(row("Delay ms", Double.isNaN(s.delayMs) ? "-" : number(s.delayMs, 0) + ", worst " + number(s.maxDelayMs, 0)));
		rows.add(row("Last sample", lastSample(s.sinceLastMs, streaming)));
		rows.add(row("Battery", Double.isNaN(battery) ? "-" : number(battery, 0) + " %"));
		rows.add(row("Link lost", Integer.toString(linkLosses)));
		rows.add(row("Errors", errors == 0 ? "0" : errors + ": " + lastError));
		rows.add(row("Hardware / firmware", summary == null ? "-" : summary));
		return rows;
	}

	static String lastSample(long sinceLastMs, boolean streaming) {
		if (sinceLastMs < 0) {
			return "-";
		}
		String ago = number(sinceLastMs / 1000.0, 1) + " s ago";
		return streaming && sinceLastMs > STALLED_MS ? ago + ", stalled" : ago;
	}

	// --- On the session's event thread ----------------------------------------------------------

	private void onEvent(Event e) {
		switch (e.type) {
		case SAMPLE:
			onSample(e.values);
			break;
		case STATE_CHANGED:
			log.say("state " + e.state);
			if (e.state == State.READY) {
				// The stream ended: STOP_STREAMING's ACK came after its last packet.
				closeRecording("the stream stopped");
			} else if (e.state == State.FAILED) {
				new Thread(() -> shut("the protocol failed", false), "Device-shut").start();
			}
			break;
		case INITIALISED:
			initialised(e.message);
			break;
		case ERROR:
			errors++;
			lastError = e.message;
			log.say("ERROR " + e.message);
			break;
		case BATTERY:
			if (batteryIndex < 0) {
				battery = e.battery.percent;
			}
			log.say("battery: " + e.message);
			break;
		case DISCARDED:
			log.say("WARN " + e.message);
			break;
		default:
			log.say(e.message == null ? e.type.name() : e.type + ": " + e.message);
			break;
		}
	}

	private void initialised(String text) {
		LogAndStreamSession s = session;
		summary = text;
		List<Channel> c = s.getChannels();
		channels = c;
		timestampIndex = indexOf(c, "Timestamp");
		arrivalIndex = indexOf(c, "System_Timestamp");
		plotTimeIndex = indexOf(c, "System_Timestamp_Plot");
		batteryIndex = indexOf(c, "Batt_Percentage");
		prrIndex = indexOf(c, "Packet_Reception_Rate_Trial");
		DeviceIdentity identity = s.getDeviceIdentity();
		platform = identity != null && identity.hardwareVersion == 10 ? "Shimmer3R" : "Shimmer3";
		macAddress = s.getMacAddress();
		if (!(link instanceof RecordedSensor) && macAddress != null) {
			// Named as it advertises: Shimmer3R-2F31.
			name = platform + "-" + macAddress.substring(macAddress.length() - 4);
		}
		log.say("ready: " + text);
	}

	private void onSample(double[] v) {
		double arrival = arrivalIndex >= 0 ? v[arrivalIndex] : System.currentTimeMillis();
		long now = now();
		stats.onSample(timestampIndex >= 0 ? v[timestampIndex] : Double.NaN, arrival, now);
		if (prrIndex >= 0) {
			prr = v[prrIndex];
		}
		if (batteryIndex >= 0) {
			battery = v[batteryIndex];
		}
		synchronized (recordingLock) {
			if (recording != null) {
				try {
					recording.append(v, arrival, now);
				} catch (IOException e) {
					errors++;
					lastError = "the recording failed: " + e.getMessage();
					log.say("ERROR " + lastError);
					closeRecording("it failed");
				}
			}
		}
		plot.add(plotTimeIndex >= 0 ? v[plotTimeIndex] : arrival, v);
	}

	// --- Ending ----------------------------------------------------------------------------------

	/** Ends the session: the protocol told the link is gone, the link closed, the recording closed. */
	private synchronized void shut(String why, boolean lost) {
		if (!active) {
			return;
		}
		active = false;
		ended = why;
		LogAndStreamSession s = session;
		s.onLinkLost(why);
		await(() -> s.getState() == State.DISCONNECTED, LOSS_WAIT_MS);
		link.close();
		closeRecording(why);
		s.close();
		log.say(lost ? "ended: " + why : why);
	}

	private void closeRecording(String why) {
		synchronized (recordingLock) {
			if (recording == null) {
				return;
			}
			try {
				recording.close();
				log.say("saved " + recording.rows() + " samples to " + recording.file + " (" + why + ")");
			} catch (IOException e) {
				log.say("ERROR the recording did not close: " + e.getMessage());
			}
			recording = null;
		}
	}

	// --- Helpers ---------------------------------------------------------------------------------

	private static int indexOf(List<Channel> channels, String name) {
		for (int i = 0; i < channels.size(); i++) {
			if (channels.get(i).name.equals(name) && channels.get(i).format == Channel.Format.CALIBRATED) {
				return i;
			}
		}
		return -1;
	}

	private static boolean await(BooleanSupplier done, long timeoutMs) {
		long until = System.nanoTime() + timeoutMs * 1_000_000;
		while (!done.getAsBoolean()) {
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

	private static long now() {
		return System.nanoTime() / 1_000_000;
	}

	static String number(double value, int decimals) {
		return Double.isNaN(value) ? "-" : String.format(Locale.ROOT, "%." + decimals + "f", value);
	}

	private static String[] row(String name, String value) {
		return new String[] { name, value };
	}
}
