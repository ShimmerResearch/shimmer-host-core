package com.shimmerresearch.logandstream.capture;

import java.util.ArrayList;
import java.util.List;
import java.util.function.BooleanSupplier;
import java.util.function.Consumer;

import com.shimmerresearch.logandstream.Channel;
import com.shimmerresearch.logandstream.DataRate;
import com.shimmerresearch.logandstream.Event;
import com.shimmerresearch.logandstream.LogAndStreamProtocol.State;
import com.shimmerresearch.logandstream.LogAndStreamSession;

import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothGatt;
import android.content.Context;

/**
 * One fresh link to one unit, and the library's session on it: the Capture app's {@link GattLink}
 * (MTU 517, notifications, high connection priority) under the binding's
 * {@link LogAndStreamSession}. The Android counterpart of the Python HIL's hil/host.py.
 */
final class HilHost implements LogAndStreamSession.Listener, GattLink.Listener {

	/** The unit, the link or the protocol did not do what the item needed. */
	static final class HilError extends Exception {
		HilError(String message) {
			super(message);
		}
	}

	private static final int OPEN_ATTEMPTS = 3;
	private static final long RETRY_AFTER_MS = 3000;

	private final Consumer<String> mSay;
	private final List<Event> mEvents = new ArrayList<Event>();
	private GattLink mLink;
	private LogAndStreamSession mSession;
	private volatile String mLost;
	private volatile String mInitialised;
	private volatile HilChecks.Stream mStream;
	private volatile int mTimestamp = -1;
	private volatile int[] mAccel;

	HilHost(Consumer<String> say) {
		mSay = say;
	}

	LogAndStreamSession session() {
		return mSession;
	}

	String initialised() {
		return mInitialised;
	}

	/** Opens the link, trying again after a pause if it does not open, then the handshake. */
	void open(Context context, BluetoothDevice device, String name) throws HilError, InterruptedException {
		for (int attempt = 1;; attempt++) {
			mLink = new GattLink(this);
			try {
				mLink.open(context, device, name, BluetoothGatt.CONNECTION_PRIORITY_HIGH, false);
				break;
			} catch (java.io.IOException e) {
				mLink.close();
				mLink = null;
				if (attempt == OPEN_ATTEMPTS) {
					throw new HilError("the ble link did not open in " + OPEN_ATTEMPTS + " tries: " + e.getMessage());
				}
				mSay.accept("the link did not open (" + e.getMessage() + "); again in " + RETRY_AFTER_MS / 1000 + " s");
				Thread.sleep(RETRY_AFTER_MS);
			}
		}
		mSession = new LogAndStreamSession(mLink, this);
		mLink.attach(mSession);
		mSession.connect();
		if (!run(() -> mSession.getState() == State.READY && mInitialised != null, 30000)) {
			throw new HilError("not READY after the handshake (state " + mSession.getState() + ")");
		}
		mSay.accept("READY: " + mInitialised);
	}

	/** Stops a stream and closes the link, whatever state open() reached. */
	void close() {
		LogAndStreamSession session = mSession;
		try {
			if (session != null && session.getState() == State.STREAMING && mLost == null) {
				session.stopStreaming();
				run(() -> session.getState() != State.STOPPING && session.getState() != State.STREAMING, 5000);
			}
		} catch (Exception e) {
			mSay.accept("while stopping: " + e.getMessage());
		} finally {
			if (session != null) {
				session.close();
			}
			if (mLink != null) {
				mLink.close();
			}
			mSession = null;
			mLink = null;
		}
	}

	// --- Events, on the session's event thread -------------------------------------------------

	@Override
	public void onEvent(Event e) {
		synchronized (mEvents) {
			mEvents.add(e);
		}
		switch (e.type) {
		case INITIALISED:
			channels(mSession.getChannels());
			mInitialised = e.message;
			break;
		case SAMPLE:
			HilChecks.Stream stream = mStream;
			if (stream != null && mTimestamp >= 0) {
				Double accel = null;
				int[] a = mAccel;
				if (a != null) {
					double x = e.values[a[0]], y = e.values[a[1]], z = e.values[a[2]];
					accel = Math.sqrt(x * x + y * y + z * z);
				}
				stream.add(e.values[mTimestamp], System.nanoTime() / 1e9, accel);
			}
			break;
		case LINK_LOST:
			mLost = e.message;
			mSay.accept("LINK_LOST: " + e.message);
			break;
		case ERROR:
		case DISCARDED:
		case BATTERY:
		case STATUS:
			mSay.accept(e.type + ": " + e.message);
			break;
		default:
			break;
		}
	}

	@Override
	public void onLinkChanged(GattLink link) {
		// The MTU, interval and PHY are logged once the link is open; nothing to do as they change.
	}

	private void channels(List<Channel> channels) {
		mTimestamp = index(channels, "Timestamp", Channel.Format.RAW);
		for (String kind : new String[] { "LN", "WR" }) {
			int x = index(channels, "Accel_" + kind + "_X", Channel.Format.CALIBRATED);
			int y = index(channels, "Accel_" + kind + "_Y", Channel.Format.CALIBRATED);
			int z = index(channels, "Accel_" + kind + "_Z", Channel.Format.CALIBRATED);
			if (x >= 0 && y >= 0 && z >= 0) {
				mAccel = new int[] { x, y, z };
				return;
			}
		}
		mAccel = null;
	}

	private static int index(List<Channel> channels, String name, Channel.Format format) {
		for (int i = 0; i < channels.size(); i++) {
			if (channels.get(i).name.equals(name) && channels.get(i).format == format) {
				return i;
			}
		}
		return -1;
	}

	/** How many events so far: where to look from for what a call brings. */
	int eventCount() {
		synchronized (mEvents) {
			return mEvents.size();
		}
	}

	/** The events from {@code from} on, a copy. */
	List<Event> eventsFrom(int from) {
		synchronized (mEvents) {
			return new ArrayList<Event>(mEvents.subList(Math.min(from, mEvents.size()), mEvents.size()));
		}
	}

	/** The first event of this type from {@code from} on, or null. */
	Event first(int from, Event.Type type) {
		for (Event e : eventsFrom(from)) {
			if (e.type == type) {
				return e;
			}
		}
		return null;
	}

	/**
	 * Waits until {@code until} or {@code timeoutMs} passes; whether {@code until} came true.
	 *
	 * @throws HilError if the link is lost or the protocol fails meanwhile
	 */
	boolean run(BooleanSupplier until, long timeoutMs) throws HilError, InterruptedException {
		long deadline = System.nanoTime() + timeoutMs * 1_000_000L;
		while (!until.getAsBoolean() && System.nanoTime() < deadline) {
			if (mLost != null) {
				throw new HilError("the link was lost: " + mLost);
			}
			LogAndStreamSession s = mSession;
			if (s != null && s.getState() == State.FAILED) {
				Event error = null;
				for (Event e : eventsFrom(0)) {
					if (e.type == Event.Type.ERROR) {
						error = e;
					}
				}
				throw new HilError("the protocol failed: " + (error != null ? error.message : "?"));
			}
			Thread.sleep(20);
		}
		return until.getAsBoolean();
	}

	/** Waits {@code ms}, failing if the link is lost or the protocol fails meanwhile. */
	void idle(long ms) throws HilError, InterruptedException {
		run(() -> false, ms);
	}

	/** Something to do halfway through a stream. */
	interface Midway {
		void run(HilHost host) throws Exception;
	}

	/** Streams for {@code seconds}; {@code midway}, if given, runs halfway through. */
	HilChecks.Stream streamFor(double seconds, Midway midway) throws Exception {
		LogAndStreamSession s = mSession;
		HilChecks.Stream stream = new HilChecks.Stream(s.getSamplingRate());
		mStream = stream;
		try {
			s.startStreaming();
			if (!run(() -> s.getState() == State.STREAMING, 5000)) {
				throw new HilError("did not start streaming (state " + s.getState() + ")");
			}
			long ms = Math.round(seconds * 1000);
			if (midway == null) {
				idle(ms);
			} else {
				idle(ms / 2);
				midway.run(this);
				idle(ms - ms / 2);
			}
			s.stopStreaming();
			if (!run(() -> s.getState() == State.READY, 10000)) {
				int received;
				synchronized (stream) {
					received = stream.ticks.size();
				}
				throw new HilError("did not stop streaming (state " + s.getState() + "); received " + received + " samples");
			}
			return stream;
		} finally {
			mStream = null;
		}
	}

	/** The firmware's data-rate test: its figures and message. */
	Event dataRateTest(int durationMs) throws HilError, InterruptedException {
		int before = eventCount();
		mSession.startDataRateTest(durationMs);
		LogAndStreamSession s = mSession;
		if (!run(() -> first(before, Event.Type.DATA_RATE_RESULT) != null && s.getState() == State.READY,
				durationMs + 10000L)) {
			throw new HilError("no data-rate result");
		}
		Event result = first(before, Event.Type.DATA_RATE_RESULT);
		DataRate rate = result.dataRate;
		if (rate == null) {
			throw new HilError("a data-rate result without its figures: " + result.message);
		}
		return result;
	}
}
