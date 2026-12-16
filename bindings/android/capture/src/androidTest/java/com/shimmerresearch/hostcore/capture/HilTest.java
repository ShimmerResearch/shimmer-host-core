package com.shimmerresearch.hostcore.capture;

import static org.junit.Assert.assertFalse;
import static org.junit.Assume.assumeTrue;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.OutputStreamWriter;
import java.io.Writer;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;

import org.junit.Test;

import com.shimmerresearch.hostcore.Battery;
import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.logandstream.DataRate;
import com.shimmerresearch.hostcore.logandstream.DeviceIdentity;
import com.shimmerresearch.hostcore.logandstream.DeviceStatus;
import com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol;
import com.shimmerresearch.hostcore.logandstream.LogAndStreamSession;
import com.shimmerresearch.hostcore.logandstream.ShimmerNames;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.app.Instrumentation;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothManager;
import android.bluetooth.le.BluetoothLeScanner;
import android.bluetooth.le.ScanCallback;
import android.bluetooth.le.ScanRecord;
import android.bluetooth.le.ScanResult;
import android.bluetooth.le.ScanSettings;
import android.content.Context;
import android.content.Intent;
import android.os.Build;
import android.os.Bundle;
import android.util.Log;
import android.view.WindowManager;

import androidx.test.platform.app.InstrumentationRegistry;

/**
 * The hardware-in-the-loop suite (hil/README.md) through the Android binding, over BLE with the
 * Capture app's {@link GattLink}, on real Shimmer3 and Shimmer3R units: the Python HIL's short items
 * that change nothing on a unit, with its ids, checks and limits. Its other items are reported
 * not_covered, with why ({@link HilPlan#NOT_COVERED}).
 * <p>
 * Runs only when given a unit; otherwise it is skipped, and nothing scans or connects:
 *
 * <pre>
 * adb shell am instrument -w -r -e class com.shimmerresearch.hostcore.capture.HilTest \
 *     -e hilUnit Shimmer3R-2F31 -e hilCommit $(git rev-parse HEAD) \
 *     com.shimmerresearch.hostcore.capture.test/androidx.test.runner.AndroidJUnitRunner
 * </pre>
 *
 * The report, in the Python HIL's format, goes to the app's files ({@code files/hil/report.json},
 * with {@code files/hil/log.txt}); hil/android/pull.sh brings it to hil/out/&lt;time&gt;-android/.
 * The Capture app's screen is kept in front while it runs: with location allowed only while in use,
 * Android hands scan results only to an app in the foreground.
 */
@SuppressLint("MissingPermission") // granted to the Capture app before a run (hil/android/README.md)
public class HilTest {

	private static final String TAG = "LogAndStreamHil";
	/** Between two links, a unit's rest, as the Python HIL's SETTLE_S. */
	private static final long SETTLE_MS = 8000;
	private static final long SCAN_MS = 20000;
	private static final double VOLTS_MIN = 3.0;
	private static final double VOLTS_MAX = 4.5;

	/** One run of an item on one unit: its notes for the report, and its log. */
	private final class Run {
		final HilPlan.Unit unit;
		final String item;
		final List<String> notes = new ArrayList<String>();
		/** From the handshake; until then, from the unit's name. */
		String platform;

		Run(HilPlan.Unit unit, String item) {
			this.unit = unit;
			this.item = item;
			this.platform = unit.name.startsWith("Shimmer3R") ? "shimmer3r" : "shimmer3";
		}

		void say(String line) {
			log("  " + line);
		}

		void note(String text) {
			notes.add(text);
			say(text);
		}
	}

	private interface Item {
		/** What the run failed, in words; empty if nothing. */
		List<String> run(Run r) throws Exception;
	}

	private final Bundle mArgs = InstrumentationRegistry.getArguments();
	private final StringBuilder mLog = new StringBuilder();
	private final Map<String, BluetoothDevice> mDevices = new HashMap<String, BluetoothDevice>();
	private final HilReport mReport = new HilReport();
	private Context mContext;
	private BluetoothAdapter mAdapter;

	@Test
	public void hil() throws Exception {
		HilPlan plan = HilPlan.parse(mArgs::getString);
		assumeTrue("no unit given (-e hilUnit <name>): the HIL runs only when asked for", plan != null);

		Instrumentation instrumentation = InstrumentationRegistry.getInstrumentation();
		mContext = instrumentation.getTargetContext();
		mAdapter = ((BluetoothManager) mContext.getSystemService(Context.BLUETOOTH_SERVICE)).getAdapter();
		assumeTrue("Bluetooth is off", mAdapter != null && mAdapter.isEnabled());

		Activity screen = instrumentation.startActivitySync(
				new Intent(mContext, CaptureActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
		instrumentation.runOnMainSync(
				() -> screen.getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON));
		long started = System.currentTimeMillis();
		try {
			log("shimmer-host-core " + LogAndStreamProtocol.libraryVersion() + " (ABI " + abi()
					+ "), Android binding, BLE, on " + os());
			for (HilPlan.Unit unit : plan.units) {
				mReport.unit(unit.name);
				for (String item : plan.items) {
					String why = HilPlan.NOT_COVERED.get(item);
					if (why != null) {
						mReport.record(item, HilReport.NOT_COVERED, unit.name + " ble: " + why);
						continue;
					}
					runItem(unit, item);
				}
			}
		} finally {
			screen.finish();
			writeReport(plan, started);
		}
		status("summary", mReport.summary());
		assertFalse("an item failed:\n" + mReport.summary(), mReport.anyFailed());
	}

	private void runItem(HilPlan.Unit unit, String id) throws InterruptedException {
		Thread.sleep(SETTLE_MS); // a unit takes a moment to accept the next link
		log("\n" + id + " on " + unit.name);
		Run r = new Run(unit, id);
		String status;
		String note;
		try {
			List<String> problems = item(id).run(r);
			status = problems.isEmpty() ? HilReport.PASS : HilReport.FAIL;
			note = problems.isEmpty() ? String.join("; ", r.notes) : String.join("; ", problems);
		} catch (InterruptedException e) {
			throw e;
		} catch (Exception e) {
			status = HilReport.FAIL;
			note = e.getMessage() + (r.notes.isEmpty() ? "" : "; " + String.join("; ", r.notes));
		}
		note = unit.name + " ble: " + note;
		mReport.record(id, status, note);
		log("  " + status.toUpperCase(Locale.ROOT) + ": " + note);
		status(id, status + ": " + note);
	}

	private Item item(String id) {
		switch (id) {
		case "smoke.quick":
			return this::smokeQuick;
		case "stream.rest":
			return this::streamRest;
		case "stream.in_stream":
			return this::inStream;
		case "link.data_rate":
			return this::dataRate;
		case "link.reconnect_loop":
			return this::reconnectLoop;
		default:
			throw new IllegalArgumentException("no item " + id);
		}
	}

	// --- The items, as the Python HIL's ---------------------------------------------------------

	/** smoke.quick: identity, battery, stream 5 s, stop, stream 5 s again, on one link. */
	private List<String> smokeQuick(Run r) throws Exception {
		return withHost(r, h -> {
			List<String> problems = new ArrayList<String>();
			int before = h.eventCount();
			h.session().readBattery();
			if (!h.run(() -> h.first(before, Event.Type.BATTERY) != null, 5000)) {
				problems.add("no battery reply");
				return problems;
			}
			Battery battery = h.first(before, Event.Type.BATTERY).battery;
			if (battery.volts < VOLTS_MIN || battery.volts > VOLTS_MAX) {
				problems.add(String.format(Locale.ROOT, "battery %.2f V outside 3.0-4.5 V", battery.volts));
			}
			for (int number = 1; number <= 2; number++) {
				HilChecks.Figures f = HilChecks.figures(h.streamFor(5, null), r.platform);
				r.note(String.format(Locale.ROOT, "%s; battery %.2f V; stream %d: %s; stop returned READY",
						h.initialised(), battery.volts, number, f.summary()));
				for (String p : HilChecks.failures(f, 20, 0.01, 2, null)) {
					problems.add("stream " + number + ": " + p);
				}
			}
			return problems;
		});
	}

	/** stream.rest: 20 s at the unit's own configuration, lying still. */
	private List<String> streamRest(Run r) throws Exception {
		return withHost(r, h -> {
			HilChecks.Figures f = HilChecks.figures(h.streamFor(20, null), r.platform);
			r.note(f.summary());
			return HilChecks.failures(f, r.unit.accelToleranceMs2);
		});
	}

	/** stream.in_stream: the battery and the status read halfway through a 10 s stream. */
	private List<String> inStream(Run r) throws Exception {
		return withHost(r, h -> {
			int before = h.eventCount();
			int[] askedAt = { -1 };
			HilChecks.Stream stream = h.streamFor(10, host -> {
				askedAt[0] = host.eventCount();
				host.session().readBattery();
				host.session().readStatus();
			});
			// Their replies come among the packets, before the stop's.
			Event battery = h.first(askedAt[0], Event.Type.BATTERY);
			Event status = h.first(askedAt[0], Event.Type.STATUS);
			List<String> discarded = new ArrayList<String>();
			for (Event e : h.eventsFrom(before)) {
				if (e.type == Event.Type.DISCARDED) {
					discarded.add(e.message);
				}
			}
			HilChecks.Figures f = HilChecks.figures(stream, r.platform);
			r.note(f.summary());
			List<String> problems = HilChecks.failures(f, r.unit.accelToleranceMs2);
			if (battery == null) {
				problems.add("no battery reply while streaming");
			} else {
				Battery b = battery.battery;
				r.note(String.format(Locale.ROOT, "battery %.2f V, %.0f %%", b.volts, b.percent));
				if (b.volts < VOLTS_MIN || b.volts > VOLTS_MAX) {
					problems.add(String.format(Locale.ROOT, "battery %.2f V, outside 3.0-4.5 V", b.volts));
				}
			}
			if (status == null) {
				problems.add("no status reply while streaming");
			} else {
				r.note("status: " + status.message);
				DeviceStatus s = DeviceStatus.of(status);
				if (s == null || !s.streaming) {
					problems.add("the status read while streaming does not say streaming");
				}
			}
			if (!discarded.isEmpty()) {
				problems.add("discarded while streaming: " + String.join("; ", discarded));
			}
			return problems;
		});
	}

	/** link.data_rate: the firmware's data-rate test, 5 s, measured by the library. */
	private List<String> dataRate(Run r) throws Exception {
		return withHost(r, h -> {
			Event result = h.dataRateTest(5000);
			DataRate rate = DataRate.of(result);
			r.note(result.message);
			List<String> problems = new ArrayList<String>();
			if (!rate.complete) {
				problems.add(result.message);
			} else if (rate.missingPackets != 0 || rate.droppedBytes != 0) {
				problems.add(result.message);
			}
			// The Python HIL also compares against the rig's baseline; this runner has none yet.
			return problems;
		});
	}

	/** link.reconnect_loop: connect, stream 5 s and close, five times, the unit resting between. */
	private List<String> reconnectLoop(Run r) throws Exception {
		final int cycles = 5;
		List<String> problems = new ArrayList<String>();
		for (int n = 1; n <= cycles; n++) {
			final int cycle = n;
			try {
				List<String> p = withHost(r, h -> {
					HilChecks.Figures f = HilChecks.figures(h.streamFor(5, null), r.platform);
					r.say("cycle " + cycle + ": " + f.summary());
					return HilChecks.failures(f, r.unit.accelToleranceMs2);
				});
				for (String s : p) {
					problems.add("cycle " + n + ": " + s);
				}
			} catch (HilHost.HilError e) {
				problems.add("cycle " + n + " of " + cycles + ": " + e.getMessage());
				return problems;
			}
			if (n < cycles) {
				Thread.sleep(SETTLE_MS);
			}
		}
		r.note(cycles + " cycles connected, streamed 5 s and closed");
		return problems;
	}

	// --- A fresh link per item, or per cycle ---------------------------------------------------

	private interface Scenario<T> {
		T run(HilHost host) throws Exception;
	}

	/** Opens a fresh link to the unit, runs {@code body}, and closes the link whatever happens. */
	private <T> T withHost(Run r, Scenario<T> body) throws Exception {
		BluetoothDevice device = device(r.unit.name);
		HilHost h = new HilHost(r::say);
		try {
			h.open(mContext, device, deviceName(device, r.unit.name));
			LogAndStreamSession s = h.session();
			DeviceIdentity identity = s.getDeviceIdentity();
			HilReport.UnitEntry entry = mReport.unit(r.unit.name);
			entry.identity = h.initialised();
			entry.mac = s.getMacAddress();
			if (identity != null) {
				r.platform = HilPlan.platform(identity.hardwareVersion);
				entry.platform = r.platform;
				entry.firmware = String.format(Locale.ROOT, "v%d.%02d.%03d", identity.firmwareMajor,
						identity.firmwareMinor, identity.firmwareInternal);
			}
			return body.run(h);
		} finally {
			h.close();
		}
	}

	/**
	 * The unit's BluetoothDevice: scanned for once, by the name either of its names starts with
	 * (bindings/HOST.md), then connected to by that device on every fresh link.
	 */
	private BluetoothDevice device(String name) throws HilHost.HilError, InterruptedException {
		BluetoothDevice known = mDevices.get(name);
		if (known != null) {
			return known;
		}
		BlockingQueue<BluetoothDevice> found = new LinkedBlockingQueue<BluetoothDevice>();
		ScanCallback callback = new ScanCallback() {
			@Override
			public void onScanResult(int type, ScanResult result) {
				ScanRecord record = result.getScanRecord();
				String advertised = record != null ? record.getDeviceName() : null;
				if (ShimmerNames.matches(name, advertised, result.getDevice().getName())) {
					found.add(result.getDevice());
				}
			}
		};
		BluetoothLeScanner scanner = mAdapter.getBluetoothLeScanner();
		log("scanning for " + name + "*");
		scanner.startScan(null, new ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY).build(),
				callback);
		try {
			BluetoothDevice device = found.poll(SCAN_MS, TimeUnit.MILLISECONDS);
			if (device == null) {
				throw new HilHost.HilError("no device named " + name + "* advertising within " + SCAN_MS / 1000 + " s");
			}
			mDevices.put(name, device);
			return device;
		} finally {
			scanner.stopScan(callback);
		}
	}

	/** The name GattLink picks the serial service by: the device's own, else the one asked for. */
	private static String deviceName(BluetoothDevice device, String asked) {
		String name = device.getName();
		return name != null && !name.isEmpty() ? name : asked;
	}

	// --- The report ------------------------------------------------------------------------------

	private void writeReport(HilPlan plan, long started) throws IOException {
		File dir = new File(mContext.getFilesDir(), "hil");
		if (!dir.isDirectory() && !dir.mkdirs()) {
			throw new IOException("cannot make " + dir);
		}
		long now = System.currentTimeMillis();
		String json = mReport.toJson(plan.commit, LogAndStreamProtocol.libraryVersion(), abi(), os(), now,
				Math.round((now - started) / 1000.0));
		write(new File(dir, "report.json"), json);
		synchronized (mLog) {
			write(new File(dir, "log.txt"), mLog.toString());
		}
		status("report", new File(dir, "report.json").getAbsolutePath());
	}

	private static void write(File file, String text) throws IOException {
		try (Writer w = new OutputStreamWriter(new FileOutputStream(file), StandardCharsets.UTF_8)) {
			w.write(text);
		}
	}

	/** The phone's Android release, as the report's os: never the phone's own name (hil/SPEC.md). */
	private static String os() {
		return "Android " + Build.VERSION.RELEASE;
	}

	/**
	 * The binding's C ABI version: the library loaded, so it is the one the binding was built for.
	 * NativeLibrary is the binding's own, not its API, so it is read by reflection; null if it cannot be.
	 */
	private static Integer abi() {
		try {
			java.lang.reflect.Field f = Class.forName("com.shimmerresearch.hostcore.internal.NativeLibrary")
					.getField("ABI_VERSION");
			f.setAccessible(true);
			return f.getInt(null);
		} catch (ReflectiveOperationException | RuntimeException e) {
			return null;
		}
	}

	private void log(String line) {
		Log.i(TAG, line);
		synchronized (mLog) {
			mLog.append(line).append('\n');
		}
	}

	private static void status(String key, String value) {
		Bundle b = new Bundle();
		b.putString(key, value);
		InstrumentationRegistry.getInstrumentation().sendStatus(0, b);
	}
}
