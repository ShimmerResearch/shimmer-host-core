package com.shimmerresearch.logandstream;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assume.assumeTrue;

import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.UUID;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.Semaphore;
import java.util.concurrent.TimeUnit;
import java.util.function.BooleanSupplier;

import org.junit.Test;

import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothGatt;
import android.bluetooth.BluetoothGattCallback;
import android.bluetooth.BluetoothGattCharacteristic;
import android.bluetooth.BluetoothGattDescriptor;
import android.bluetooth.BluetoothGattService;
import android.bluetooth.BluetoothManager;
import android.bluetooth.BluetoothProfile;
import android.bluetooth.le.BluetoothLeScanner;
import android.bluetooth.le.ScanCallback;
import android.bluetooth.le.ScanResult;
import android.bluetooth.le.ScanSettings;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.Context;
import android.content.Intent;
import android.os.Build;
import android.os.Bundle;
import android.util.Log;
import android.view.WindowManager;
import android.widget.TextView;

import androidx.test.platform.app.InstrumentationRegistry;

/**
 * The library against a real Shimmer3 or Shimmer3R, over Android's own Bluetooth: the Android
 * counterpart of the Python binding's examples/stream_ble.py. It scans for the device by name,
 * connects with an MTU of 517, subscribes to notifications (not indications) and asks for a
 * connection priority (high unless told otherwise), then streams, or runs the firmware's data-rate
 * test, through {@link LogAndStreamSession}.
 * <p>
 * Runs only when asked for, with the device's name, the bluetooth permissions granted (see
 * README.md), and the device on and connected to nothing else:
 *
 * <pre>
 * adb shell am instrument -w -r -e class com.shimmerresearch.logandstream.LiveDeviceTest \
 *     -e device Shimmer3R-2F31 -e mode stream -e seconds 10 \
 *     com.shimmerresearch.logandstream.test/androidx.test.runner.AndroidJUnitRunner
 * </pre>
 *
 * mode is stream (the default) or rate; priority is high (the default), balanced or low_power; phy
 * 2m asks for the 2M PHY (otherwise the link keeps the PHY it has); interval asks for a connection
 * interval in ms (e.g. 7.5) through Android's hidden requestLeConnectionUpdate, which Android allows
 * this test app because it targets API 24 (with a target above 27, add --no-hidden-api-checks to the
 * am instrument command). The connection interval and the PHY the link settles on are reported with
 * the result. The figures come back as INSTRUMENTATION_STATUS lines.
 * Meanwhile the test shows a screen ({@link Screen}), keeping the display on: with location allowed
 * only while the app is in use, Android delivers scan results only to an app in the foreground.
 */
public class LiveDeviceTest {

	/** What the test is doing, on the phone's screen, which it keeps on. */
	public static class Screen extends Activity {
		private TextView mText;

		@Override
		protected void onCreate(Bundle state) {
			super.onCreate(state);
			getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
			mText = new TextView(this);
			mText.setPadding(48, 96, 48, 48);
			mText.setTextSize(18);
			mText.setText("shimmer-logandstream: live device test");
			setContentView(mText);
		}

		void show(String line) {
			runOnUiThread(() -> mText.append("\n\n" + line));
		}
	}

	private static volatile Screen sScreen;

	private static final String TAG = "LogAndStreamLive";
	private static final UUID CCCD = UUID.fromString("00002902-0000-1000-8000-00805f9b34fb");
	private static final long STEP_TIMEOUT_MS = 20000;

	/** The device's serial service over BLE, by its advertised name. */
	private static final class Profile {
		final UUID service;
		final UUID write;
		final UUID notify;
		/**
		 * The most bytes the module takes in one write. A Shimmer3R's IF820 on module firmware
		 * v1.4.16.16 never answers a write of 64 bytes or more (bindings/HOST.md): 20 there.
		 */
		final int maxWrite;

		Profile(String service, String write, String notify, int maxWrite) {
			this.service = UUID.fromString(service);
			this.write = UUID.fromString(write);
			this.notify = UUID.fromString(notify);
			this.maxWrite = maxWrite;
		}

		static Profile of(String name) {
			if (name.contains("Shimmer3R")) {
				String ca102 = "65333333-a115-11e2-9e9a-0800200ca102";
				return new Profile("65333333-a115-11e2-9e9a-0800200ca100", ca102, ca102, 20);
			}
			// The Shimmer3's RN4678. Its data characteristic offers notifications and indications.
			return new Profile("49535343-fe7d-4ae5-8fa9-9fafd205e455", "49535343-8841-43f4-a8d4-ecbe34729bb3",
					"49535343-1e4d-4bd9-ba61-23c647249616", Integer.MAX_VALUE);
		}
	}

	/** One GATT link, its steps run one at a time; each callback's outcome lands in a queue. */
	private static final class Link extends BluetoothGattCallback implements LogAndStreamSession.Transport {
		final BlockingQueue<String> steps = new LinkedBlockingQueue<String>();
		final Semaphore writeDone = new Semaphore(0);
		final Semaphore connectionUpdated = new Semaphore(0);
		volatile LogAndStreamSession session;
		volatile int mtu = 23;
		volatile String interval = "not reported";
		volatile String phy = "not reported";
		BluetoothGatt gatt;
		BluetoothGattCharacteristic writeChar;
		volatile int maxWrite = Integer.MAX_VALUE;

		@Override
		public void onConnectionStateChange(BluetoothGatt g, int status, int newState) {
			if (newState == BluetoothProfile.STATE_CONNECTED) {
				steps.add("connected");
			} else if (newState == BluetoothProfile.STATE_DISCONNECTED) {
				steps.add("disconnected " + status);
				LogAndStreamSession s = session;
				if (s != null) {
					s.onLinkLost("disconnected, GATT status " + status);
				}
			}
		}

		@Override
		public void onMtuChanged(BluetoothGatt g, int mtu, int status) {
			this.mtu = mtu;
			steps.add("mtu " + mtu);
		}

		/**
		 * Android 8 on calls this when the connection parameters change. It is hidden from the SDK,
		 * so it cannot be marked as an override, but it is called on any subclass that has it.
		 */
		public void onConnectionUpdated(BluetoothGatt g, int interval, int latency, int timeout, int status) {
			this.interval = String.format(Locale.ROOT, "%.2f ms, latency %d, supervision timeout %d ms",
					interval * 1.25, latency, timeout * 10);
			Log.i(TAG, "connection interval " + this.interval + ", status " + status);
			connectionUpdated.release();
		}

		@Override
		public void onPhyUpdate(BluetoothGatt g, int txPhy, int rxPhy, int status) {
			onPhyRead(g, txPhy, rxPhy, status);
		}

		@Override
		public void onPhyRead(BluetoothGatt g, int txPhy, int rxPhy, int status) {
			phy = txPhy == rxPhy ? phyName(txPhy) : phyName(txPhy) + " out, " + phyName(rxPhy) + " in";
			steps.add("phy " + status);
		}

		@Override
		public void onServicesDiscovered(BluetoothGatt g, int status) {
			steps.add("services " + status);
		}

		@Override
		public void onDescriptorWrite(BluetoothGatt g, BluetoothGattDescriptor d, int status) {
			steps.add("subscribed " + status);
		}

		@Override
		public void onCharacteristicWrite(BluetoothGatt g, BluetoothGattCharacteristic c, int status) {
			writeDone.release();
		}

		@Override
		@SuppressWarnings("deprecation") // the form Android 11 calls
		public void onCharacteristicChanged(BluetoothGatt g, BluetoothGattCharacteristic c) {
			LogAndStreamSession s = session;
			if (s != null) {
				s.onBytes(c.getValue());
			}
		}

		/** On the session's protocol thread, one at a time: Android runs one GATT operation at once. */
		@Override
		@SuppressWarnings("deprecation")
		public void write(byte[] bytes) throws Exception {
			// In pieces no longer than the ATT payload or what the module takes, in order.
			int most = Math.min(Math.max(1, mtu - 3), maxWrite);
			for (int from = 0; from < bytes.length; from += most) {
				writePiece(Arrays.copyOfRange(bytes, from, Math.min(bytes.length, from + most)));
			}
		}

		@SuppressWarnings("deprecation")
		private void writePiece(byte[] piece) throws Exception {
			writeChar.setWriteType(BluetoothGattCharacteristic.WRITE_TYPE_NO_RESPONSE);
			writeChar.setValue(piece);
			if (!gatt.writeCharacteristic(writeChar)) {
				throw new IllegalStateException("writeCharacteristic refused");
			}
			if (!writeDone.tryAcquire(2, TimeUnit.SECONDS)) {
				throw new IllegalStateException("no write callback within 2 s");
			}
		}

		String next(String what) throws InterruptedException {
			String step = steps.poll(STEP_TIMEOUT_MS, TimeUnit.MILLISECONDS);
			assertNotNull("no " + what + " within " + STEP_TIMEOUT_MS + " ms", step);
			return step;
		}
	}

	/** What the session reported. */
	private static final class Events implements LogAndStreamSession.Listener {
		final List<double[]> samples = Collections.synchronizedList(new ArrayList<double[]>());
		volatile String initialised;
		volatile String error;
		volatile Event rateResult;

		@Override
		public void onEvent(Event e) {
			switch (e.type) {
			case INITIALISED:
				initialised = e.message;
				break;
			case SAMPLE:
				samples.add(e.values);
				break;
			case ERROR:
			case LINK_LOST:
				error = e.type + ": " + e.message;
				break;
			case DATA_RATE_PROGRESS:
				Log.i(TAG, "so far: " + e.dataRate);
				break;
			case DATA_RATE_RESULT:
				rateResult = e;
				break;
			default:
				break;
			}
		}
	}

	private final Bundle mArgs = InstrumentationRegistry.getArguments();

	@Test
	public void runsOnARealDevice() throws Exception {
		String name = mArgs.getString("device");
		assumeTrue("no device given (-e device <name>)", name != null);
		String mode = mArgs.getString("mode", "stream");
		int seconds = Integer.parseInt(mArgs.getString("seconds", "rate".equals(mode) ? "5" : "10"));
		String priority = mArgs.getString("priority", "high");
		boolean phy2m = "2m".equals(mArgs.getString("phy"));
		String intervalMs = mArgs.getString("interval");

		Instrumentation instrumentation = InstrumentationRegistry.getInstrumentation();
		Context context = instrumentation.getTargetContext();
		sScreen = (Screen) instrumentation.startActivitySync(
				new Intent(context, Screen.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
		try {
			run(context, name, mode, seconds, priority, phy2m, intervalMs);
		} finally {
			sScreen.finish();
			sScreen = null;
		}
	}

	private void run(Context context, String name, String mode, int seconds, String priority, boolean phy2m,
			String intervalMs) throws Exception {
		BluetoothAdapter adapter = ((BluetoothManager) context.getSystemService(Context.BLUETOOTH_SERVICE)).getAdapter();
		assumeTrue("Bluetooth is off", adapter != null && adapter.isEnabled());

		report("scan", "looking for " + name + "*");
		BluetoothDevice device = scan(adapter, name);
		Link link = new Link();
		Events events = new Events();
		long started = System.currentTimeMillis();
		link.gatt = device.connectGatt(context, false, link, BluetoothDevice.TRANSPORT_LE);
		try {
			assertEquals("connected", link.next("connection"));
			link.gatt.requestMtu(517);
			link.next("MTU");
			assertTrue(link.gatt.discoverServices());
			assertEquals("services 0", link.next("services"));
			Profile profile = Profile.of(device.getName());
			BluetoothGattService service = link.gatt.getService(profile.service);
			assertNotNull("no serial service on " + device.getName(), service);
			link.writeChar = service.getCharacteristic(profile.write);
			link.maxWrite = profile.maxWrite;
			BluetoothGattCharacteristic notifyChar = service.getCharacteristic(profile.notify);
			assertTrue(link.gatt.setCharacteristicNotification(notifyChar, true));
			BluetoothGattDescriptor cccd = notifyChar.getDescriptor(CCCD);
			cccd.setValue(BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE);
			assertTrue(link.gatt.writeDescriptor(cccd));
			assertEquals("subscribed 0", link.next("subscription"));
			if (Build.VERSION.SDK_INT >= 26) {
				if (phy2m) {
					link.gatt.setPreferredPhy(BluetoothDevice.PHY_LE_2M_MASK, BluetoothDevice.PHY_LE_2M_MASK,
							BluetoothDevice.PHY_OPTION_NO_PREFERRED);
				} else {
					link.gatt.readPhy();
				}
				link.next("PHY");
			}
			link.connectionUpdated.drainPermits();
			assertTrue(link.gatt.requestConnectionPriority(connectionPriority(priority)));
			if (intervalMs != null) {
				// The controller runs one connection update at a time: let the priority's land first.
				link.connectionUpdated.tryAcquire(3, TimeUnit.SECONDS);
				requestInterval(link, Double.parseDouble(intervalMs));
			}
			report("link", device.getName() + " connected in " + (System.currentTimeMillis() - started) + " ms, MTU "
					+ link.mtu + ", notifications, " + priority + " priority, PHY " + link.phy);

			try (LogAndStreamSession session = new LogAndStreamSession(link, events)) {
				link.session = session;
				session.connect();
				waitUntil(30000, () -> events.initialised != null || events.error != null);
				assertNull(events.error, events.error);
				report("device", events.initialised);
				if ("rate".equals(mode)) {
					session.startDataRateTest(seconds * 1000);
					waitUntil(seconds * 1000L + 15000, () -> events.rateResult != null || events.error != null);
					assertNull(events.error, events.error);
					report("result", events.rateResult.message + "; connection interval " + link.interval + ", PHY " + link.phy);
					assertTrue(events.rateResult.message, events.rateResult.dataRate.complete);
				} else {
					session.startStreaming();
					waitUntil(10000, () -> session.getState() == LogAndStreamProtocol.State.STREAMING);
					Thread.sleep(seconds * 1000L);
					session.stopStreaming();
					waitUntil(10000, () -> session.getState() == LogAndStreamProtocol.State.READY);
					assertNull(events.error, events.error);
					report("result", streamSummary(session, events.samples, seconds) + "; connection interval " + link.interval
							+ ", PHY " + link.phy);
					assertTrue("no samples", !events.samples.isEmpty());
				}
			}
		} finally {
			link.session = null;
			link.gatt.disconnect();
			link.gatt.close();
		}
	}

	/**
	 * Asks for a connection interval through BluetoothGatt.requestLeConnectionUpdate, which Android
	 * 8 on has but hides from the SDK. The public API's shortest is high priority's 11.25-15 ms.
	 */
	private static void requestInterval(Link link, double ms) throws Exception {
		int units = (int) Math.round(ms / 1.25);
		Method update = BluetoothGatt.class.getMethod("requestLeConnectionUpdate", int.class, int.class, int.class,
				int.class, int.class, int.class);
		link.connectionUpdated.drainPermits();
		// The interval in 1.25 ms units, no latency, a 5 s supervision timeout in 10 ms units, and
		// no preference for the connection event's length.
		assertTrue("requestLeConnectionUpdate refused", (Boolean) update.invoke(link.gatt, units, units, 0, 500, 0, 0));
		boolean updated = link.connectionUpdated.tryAcquire(5, TimeUnit.SECONDS);
		report("interval", "asked for " + ms + " ms, " + (updated ? "now " + link.interval : "no update within 5 s"));
	}

	private static String phyName(int phy) {
		switch (phy) {
		case BluetoothDevice.PHY_LE_1M:
			return "1M";
		case BluetoothDevice.PHY_LE_2M:
			return "2M";
		case BluetoothDevice.PHY_LE_CODED:
			return "coded";
		default:
			return "PHY " + phy;
		}
	}

	private static int connectionPriority(String priority) {
		switch (priority) {
		case "high":
			return BluetoothGatt.CONNECTION_PRIORITY_HIGH;
		case "balanced":
			return BluetoothGatt.CONNECTION_PRIORITY_BALANCED;
		case "low_power":
			return BluetoothGatt.CONNECTION_PRIORITY_LOW_POWER;
		default:
			throw new IllegalArgumentException("priority is high, balanced or low_power, not " + priority);
		}
	}

	private static BluetoothDevice scan(BluetoothAdapter adapter, String name) throws InterruptedException {
		BlockingQueue<BluetoothDevice> found = new LinkedBlockingQueue<BluetoothDevice>();
		ScanCallback callback = new ScanCallback() {
			@Override
			public void onScanResult(int type, ScanResult result) {
				String n = result.getScanRecord() != null ? result.getScanRecord().getDeviceName() : null;
				if (n == null) {
					n = result.getDevice().getName();
				}
				if (n != null && n.startsWith(name)) {
					found.add(result.getDevice());
				}
			}
		};
		BluetoothLeScanner scanner = adapter.getBluetoothLeScanner();
		scanner.startScan(null, new ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY).build(),
				callback);
		try {
			BluetoothDevice device = found.poll(STEP_TIMEOUT_MS, TimeUnit.MILLISECONDS);
			assertNotNull("no device named " + name + "* advertising within " + STEP_TIMEOUT_MS + " ms", device);
			return device;
		} finally {
			scanner.stopScan(callback);
		}
	}

	/** Samples, and those missing by the device's timestamps (each packet is 32768 / rate ticks). */
	private static String streamSummary(LogAndStreamSession session, List<double[]> samples, int seconds) {
		List<Channel> channels = session.getChannels();
		int ts = -1;
		for (int i = 0; i < channels.size(); i++) {
			if (channels.get(i).name.equals("Timestamp") && channels.get(i).format == Channel.Format.RAW) {
				ts = i;
			}
		}
		long perPacket = Math.round(32768 / session.getSamplingRate());
		long missing = 0;
		synchronized (samples) {
			for (int i = 1; i < samples.size() && ts >= 0; i++) {
				long step = ((long) samples.get(i)[ts] - (long) samples.get(i - 1)[ts]) & 0xFFFFFF;
				if (step > perPacket) {
					missing += step / perPacket - 1;
				}
			}
		}
		return samples.size() + " samples in about " + seconds + " s at " + session.getSamplingRate() + " Hz; "
				+ missing + " missing by device timestamp";
	}

	private static void report(String key, String value) {
		Log.i(TAG, key + ": " + value);
		Screen screen = sScreen;
		if (screen != null) {
			screen.show(key + ": " + value);
		}
		Bundle b = new Bundle();
		b.putString(key, value);
		InstrumentationRegistry.getInstrumentation().sendStatus(0, b);
	}

	private static void waitUntil(long timeoutMs, BooleanSupplier condition) throws InterruptedException {
		long deadline = System.currentTimeMillis() + timeoutMs;
		while (!condition.getAsBoolean() && System.currentTimeMillis() < deadline) {
			Thread.sleep(20);
		}
	}
}
