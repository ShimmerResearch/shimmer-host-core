package com.shimmerresearch.hostcore.unity;

import java.io.IOException;
import java.util.Arrays;
import java.util.Collections;
import java.util.UUID;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.Semaphore;
import java.util.concurrent.TimeUnit;

import android.annotation.SuppressLint;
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
import android.bluetooth.le.ScanFilter;
import android.bluetooth.le.ScanResult;
import android.bluetooth.le.ScanSettings;
import android.content.Context;

/**
 * One BLE link to a Shimmer3 or Shimmer3R over Android's own BluetoothGatt, for Unity: the C#
 * AndroidBleLink drives it and hears it through {@link Listener}, an AndroidJavaProxy. It moves
 * bytes and knows nothing of the protocol (bindings/HOST.md's link). The Android Capture app's
 * GattLink, without its module update channel.
 * <p>
 * {@link #open} runs the GATT steps one at a time, waiting for each one's callback, so it blocks:
 * call it off Unity's main thread. Android runs one GATT operation at a time, so every write and
 * subscription after it takes {@link #operation} until its callback.
 */
@SuppressLint("MissingPermission") // the app asks for the Bluetooth permissions before it connects
public final class ShimmerGattLink extends BluetoothGattCallback {

	/** What the link tells C#. Each call comes on a Binder thread, in order. */
	public interface Listener {
		/** Every notification from the device, in order. */
		void onBytes(byte[] bytes);

		/** The link ended without {@link #close}; once. */
		void onLost(String reason);
	}

	private static final UUID CCCD = UUID.fromString("00002902-0000-1000-8000-00805f9b34fb");
	private static final long STEP_TIMEOUT_MS = 20000;

	/** A serial service: the service, the characteristic written to and the one that notifies. */
	private static final UUID[][] PROFILES = {
			// A Shimmer3R's IF820 (CYSPP): one characteristic both ways.
			{ UUID.fromString("65333333-a115-11e2-9e9a-0800200ca100"), UUID.fromString("65333333-a115-11e2-9e9a-0800200ca102"),
					UUID.fromString("65333333-a115-11e2-9e9a-0800200ca102") },
			// A Shimmer3's RN4678 (transparent UART).
			{ UUID.fromString("49535343-fe7d-4ae5-8fa9-9fafd205e455"), UUID.fromString("49535343-8841-43f4-a8d4-ecbe34729bb3"),
					UUID.fromString("49535343-1e4d-4bd9-ba61-23c647249616") }, };

	private final Listener listener;
	private final BlockingQueue<String> steps = new LinkedBlockingQueue<String>();
	/** One GATT operation at a time: taken before each, given back by its callback. */
	private final Semaphore operation = new Semaphore(1);
	private final BlockingQueue<Integer> written = new LinkedBlockingQueue<Integer>();
	private volatile boolean closed;
	private volatile boolean lost;
	private volatile int mtu = 23;
	private volatile BluetoothGatt gatt;
	private BluetoothGattCharacteristic writeChar;

	public ShimmerGattLink(Listener listener) {
		this.listener = listener;
	}

	/**
	 * Finds the device at {@code address} ("C4:1C:09:39:9A:3F") by scanning, connects to it, asks for
	 * an MTU of 517, finds its serial service and subscribes to its notifications. Blocks until
	 * subscribed. Returns what the link is, for showing.
	 * <p>
	 * It scans first, as Android apps do: a connection to an address the phone has not seen
	 * advertise can fail on older Android (Android 10 gave "no connection" every time).
	 */
	public String open(Context context, String address) throws IOException, InterruptedException {
		BluetoothManager manager = (BluetoothManager) context.getSystemService(Context.BLUETOOTH_SERVICE);
		BluetoothAdapter adapter = manager == null ? null : manager.getAdapter();
		if (adapter == null || !adapter.isEnabled()) {
			throw new IOException("Bluetooth is off or missing");
		}
		BluetoothDevice device = scan(adapter, address);
		steps.clear();
		gatt = device.connectGatt(context, false, this, BluetoothDevice.TRANSPORT_LE);
		expect("connected", "connection");
		gatt.requestMtu(517);
		expect(null, "MTU");
		if (!gatt.discoverServices()) {
			throw new IOException("service discovery refused");
		}
		expect("services 0", "services");
		BluetoothGattCharacteristic notifyChar = null;
		for (UUID[] profile : PROFILES) {
			BluetoothGattService service = gatt.getService(profile[0]);
			if (service != null) {
				writeChar = service.getCharacteristic(profile[1]);
				notifyChar = service.getCharacteristic(profile[2]);
				break;
			}
		}
		if (writeChar == null || notifyChar == null) {
			throw new IOException("no Shimmer serial service on " + address);
		}
		if (!gatt.setCharacteristicNotification(notifyChar, true) || !subscribe(notifyChar)) {
			throw new IOException("subscribing refused");
		}
		expect("subscribed 0", "subscription");
		gatt.requestConnectionPriority(BluetoothGatt.CONNECTION_PRIORITY_HIGH);
		return "BLE, MTU " + mtu;
	}

	/** The device at {@code address}, once it is heard advertising. */
	private static BluetoothDevice scan(BluetoothAdapter adapter, String address)
			throws IOException, InterruptedException {
		BluetoothLeScanner scanner = adapter.getBluetoothLeScanner();
		if (scanner == null) {
			throw new IOException("Bluetooth LE scanning is not available");
		}
		final BlockingQueue<BluetoothDevice> found = new LinkedBlockingQueue<BluetoothDevice>();
		final BlockingQueue<Integer> failed = new LinkedBlockingQueue<Integer>();
		ScanCallback callback = new ScanCallback() {
			@Override
			public void onScanResult(int callbackType, ScanResult result) {
				found.add(result.getDevice());
			}

			@Override
			public void onScanFailed(int errorCode) {
				failed.add(errorCode);
			}
		};
		ScanFilter filter = new ScanFilter.Builder().setDeviceAddress(address).build();
		ScanSettings settings = new ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY).build();
		scanner.startScan(Collections.singletonList(filter), settings, callback);
		try {
			long until = System.currentTimeMillis() + STEP_TIMEOUT_MS;
			while (System.currentTimeMillis() < until) {
				BluetoothDevice device = found.poll(100, TimeUnit.MILLISECONDS);
				if (device != null) {
					return device;
				}
				Integer error = failed.poll();
				if (error != null) {
					throw new IOException("scanning failed, error " + error);
				}
			}
			throw new IOException(address + " was not heard advertising within " + STEP_TIMEOUT_MS / 1000 + " s");
		} finally {
			scanner.stopScan(callback);
		}
	}

	/** The ATT MTU agreed. */
	public int mtu() {
		return mtu;
	}

	/** Ends the link; the listener hears nothing more. */
	public void close() {
		closed = true;
		BluetoothGatt g = gatt;
		if (g != null) {
			g.disconnect();
			g.close();
		}
	}

	/** One write, in pieces no longer than the ATT payload, each waiting for its callback. */
	public void write(byte[] bytes) throws IOException, InterruptedException {
		if (closed || lost) {
			throw new IOException("link closed");
		}
		int most = Math.max(1, mtu - 3);
		for (int from = 0; from < bytes.length; from += most) {
			writePiece(Arrays.copyOfRange(bytes, from, Math.min(bytes.length, from + most)));
		}
	}

	@SuppressWarnings("deprecation") // the form that runs on Android 7 to 12 as well
	private void writePiece(byte[] piece) throws IOException, InterruptedException {
		if (!operation.tryAcquire(2, TimeUnit.SECONDS)) {
			throw new IOException("the link was busy for 2 s");
		}
		written.clear();
		writeChar.setWriteType(BluetoothGattCharacteristic.WRITE_TYPE_NO_RESPONSE);
		writeChar.setValue(piece);
		if (!gatt.writeCharacteristic(writeChar)) {
			freeOperation();
			throw new IOException("write refused");
		}
		if (written.poll(2, TimeUnit.SECONDS) == null) {
			freeOperation();
			throw new IOException("no write callback within 2 s");
		}
	}

	/** Ends the GATT operation under way, if one is: a late callback after a timeout frees nothing twice. */
	private void freeOperation() {
		synchronized (operation) {
			if (operation.availablePermits() == 0) {
				operation.release();
			}
		}
	}

	@SuppressWarnings("deprecation")
	private boolean subscribe(BluetoothGattCharacteristic c) throws InterruptedException {
		BluetoothGattDescriptor cccd = c.getDescriptor(CCCD);
		if (cccd == null || !operation.tryAcquire(STEP_TIMEOUT_MS, TimeUnit.MILLISECONDS)) {
			return false;
		}
		cccd.setValue(BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE);
		if (!gatt.writeDescriptor(cccd)) {
			freeOperation();
			return false;
		}
		return true;
	}

	/** Waits for the next GATT step; null accepts any. */
	private void expect(String step, String what) throws IOException, InterruptedException {
		String got = steps.poll(STEP_TIMEOUT_MS, TimeUnit.MILLISECONDS);
		if (got == null) {
			throw new IOException("no " + what + " within " + STEP_TIMEOUT_MS / 1000 + " s");
		}
		if (step != null && !step.equals(got)) {
			throw new IOException(what + ": " + got);
		}
	}

	@Override
	public void onConnectionStateChange(BluetoothGatt g, int status, int newState) {
		if (newState == BluetoothProfile.STATE_CONNECTED) {
			steps.add("connected");
		} else if (newState == BluetoothProfile.STATE_DISCONNECTED) {
			String reason = "disconnected, GATT status " + status;
			steps.add(reason);
			freeOperation(); // an operation in flight never hears its callback now
			if (!closed && !lost) {
				lost = true;
				listener.onLost(reason);
			}
		}
	}

	@Override
	public void onMtuChanged(BluetoothGatt g, int newMtu, int status) {
		mtu = newMtu;
		steps.add("mtu " + newMtu);
	}

	@Override
	public void onServicesDiscovered(BluetoothGatt g, int status) {
		steps.add("services " + status);
	}

	@Override
	public void onDescriptorWrite(BluetoothGatt g, BluetoothGattDescriptor d, int status) {
		freeOperation();
		steps.add("subscribed " + status);
	}

	@Override
	public void onCharacteristicWrite(BluetoothGatt g, BluetoothGattCharacteristic c, int status) {
		freeOperation();
		written.add(status);
	}

	/** Android 13 on. */
	@Override
	public void onCharacteristicChanged(BluetoothGatt g, BluetoothGattCharacteristic c, byte[] value) {
		changed(value);
	}

	/** Android 12 and earlier. */
	@Override
	@SuppressWarnings("deprecation")
	public void onCharacteristicChanged(BluetoothGatt g, BluetoothGattCharacteristic c) {
		changed(c.getValue());
	}

	private void changed(byte[] value) {
		if (!closed && value != null && value.length > 0) {
			listener.onBytes(value);
		}
	}
}
