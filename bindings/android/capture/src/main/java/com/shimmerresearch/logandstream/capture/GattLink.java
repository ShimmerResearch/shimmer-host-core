package com.shimmerresearch.logandstream.capture;

import java.io.IOException;
import java.util.Locale;
import java.util.UUID;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.Semaphore;
import java.util.concurrent.TimeUnit;

import com.shimmerresearch.logandstream.LogAndStreamSession;

import android.annotation.SuppressLint;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothGatt;
import android.bluetooth.BluetoothGattCallback;
import android.bluetooth.BluetoothGattCharacteristic;
import android.bluetooth.BluetoothGattDescriptor;
import android.bluetooth.BluetoothGattService;
import android.bluetooth.BluetoothProfile;
import android.content.Context;
import android.os.Build;

/**
 * One BLE link to a Shimmer3 or Shimmer3R over Android's own BluetoothGatt, as a
 * {@link LogAndStreamSession}'s transport: the session's writes go to the device's serial
 * characteristic, and every notification goes to the session. Nothing here knows the protocol.
 * <p>
 * {@link #open} runs the GATT steps one at a time, waiting for each one's callback, so it blocks:
 * call it off the main thread.
 */
@SuppressLint("MissingPermission") // CaptureActivity has the Bluetooth permissions before it scans
final class GattLink extends BluetoothGattCallback implements CaptureLink {

	/** Hears that the MTU, the connection interval or the PHY changed; on a Binder thread. */
	interface Listener {
		void onLinkChanged(GattLink link);
	}

	private static final UUID CCCD = UUID.fromString("00002902-0000-1000-8000-00805f9b34fb");
	private static final long STEP_TIMEOUT_MS = 20000;

	/** The device's serial service over BLE, by its advertised name. */
	private static final class Profile {
		final UUID service;
		final UUID write;
		final UUID notify;

		Profile(String service, String write, String notify) {
			this.service = UUID.fromString(service);
			this.write = UUID.fromString(write);
			this.notify = UUID.fromString(notify);
		}

		static Profile of(String name) {
			if (name.contains("Shimmer3R")) {
				String ca102 = "65333333-a115-11e2-9e9a-0800200ca102";
				return new Profile("65333333-a115-11e2-9e9a-0800200ca100", ca102, ca102);
			}
			// The Shimmer3's RN4678. Its data characteristic offers notifications and indications.
			return new Profile("49535343-fe7d-4ae5-8fa9-9fafd205e455", "49535343-8841-43f4-a8d4-ecbe34729bb3",
					"49535343-1e4d-4bd9-ba61-23c647249616");
		}
	}

	private final Listener mListener;
	private final BlockingQueue<String> mSteps = new LinkedBlockingQueue<String>();
	private final Semaphore mWriteDone = new Semaphore(0);
	private volatile LogAndStreamSession mSession;
	private volatile boolean mClosed;
	private volatile int mMtu = 23;
	private volatile String mInterval = "interval not reported";
	private volatile String mPhy = "PHY not reported";
	private BluetoothGatt mGatt;
	private BluetoothGattCharacteristic mWriteChar;

	GattLink(Listener listener) {
		mListener = listener;
	}

	/**
	 * Connects, asks for an MTU of 517, subscribes to the device's notifications (not indications),
	 * then asks for the PHY and the connection priority given. Blocks until subscribed.
	 */
	void open(Context context, BluetoothDevice device, String name, int priority, boolean phy2m)
			throws IOException, InterruptedException {
		mGatt = device.connectGatt(context, false, this, BluetoothDevice.TRANSPORT_LE);
		expect("connected", "connection");
		mGatt.requestMtu(517);
		expect(null, "MTU");
		if (!mGatt.discoverServices()) {
			throw new IOException("service discovery refused");
		}
		expect("services 0", "services");
		Profile profile = Profile.of(name);
		BluetoothGattService service = mGatt.getService(profile.service);
		if (service == null) {
			throw new IOException("no serial service on " + name);
		}
		mWriteChar = service.getCharacteristic(profile.write);
		BluetoothGattCharacteristic notifyChar = service.getCharacteristic(profile.notify);
		if (mWriteChar == null || notifyChar == null || !mGatt.setCharacteristicNotification(notifyChar, true)) {
			throw new IOException("no serial characteristics on " + name);
		}
		if (!subscribe(notifyChar)) {
			throw new IOException("subscribing refused");
		}
		expect("subscribed 0", "subscription");
		if (Build.VERSION.SDK_INT >= 26) {
			if (phy2m) {
				setPhy2m(true);
			} else {
				mGatt.readPhy();
			}
		}
		setPriority(priority);
	}

	/** Gives the session every notification from now on. */
	@Override
	public void attach(LogAndStreamSession session) {
		mSession = session;
	}

	/** One of BluetoothGatt's CONNECTION_PRIORITY_ values. */
	void setPriority(int priority) {
		BluetoothGatt gatt = mGatt;
		if (gatt != null) {
			gatt.requestConnectionPriority(priority);
		}
	}

	/** Asks for the 2M PHY, or back to 1M; Android 8 on. */
	void setPhy2m(boolean phy2m) {
		BluetoothGatt gatt = mGatt;
		if (gatt != null && Build.VERSION.SDK_INT >= 26) {
			int mask = phy2m ? BluetoothDevice.PHY_LE_2M_MASK : BluetoothDevice.PHY_LE_1M_MASK;
			gatt.setPreferredPhy(mask, mask, BluetoothDevice.PHY_OPTION_NO_PREFERRED);
		}
	}

	/** The link as it is now: BLE, the MTU, the connection interval and the PHY. */
	@Override
	public String describe() {
		return "BLE, MTU " + mMtu + ", " + mInterval + ", " + mPhy;
	}

	@Override
	public UpdateChannel moduleUpdate() {
		return null;
	}

	/** Ends the link; the session hears nothing more from it. */
	@Override
	public void close() {
		mClosed = true;
		mSession = null;
		BluetoothGatt gatt = mGatt;
		if (gatt != null) {
			gatt.disconnect();
			gatt.close();
		}
	}

	/** On the session's protocol thread, one at a time: Android runs one GATT operation at once. */
	@Override
	@SuppressWarnings("deprecation") // the form that runs on Android 7 to 12 as well
	public void write(byte[] bytes) throws Exception {
		if (mClosed) {
			throw new IOException("link closed");
		}
		mWriteChar.setWriteType(BluetoothGattCharacteristic.WRITE_TYPE_NO_RESPONSE);
		mWriteChar.setValue(bytes);
		if (!mGatt.writeCharacteristic(mWriteChar)) {
			throw new IOException("write refused");
		}
		if (!mWriteDone.tryAcquire(2, TimeUnit.SECONDS)) {
			throw new IOException("no write callback within 2 s");
		}
	}

	@SuppressWarnings("deprecation")
	private boolean subscribe(BluetoothGattCharacteristic notifyChar) {
		BluetoothGattDescriptor cccd = notifyChar.getDescriptor(CCCD);
		if (cccd == null) {
			return false;
		}
		cccd.setValue(BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE);
		return mGatt.writeDescriptor(cccd);
	}

	/** Waits for the next GATT step; null accepts any. */
	private void expect(String step, String what) throws IOException, InterruptedException {
		String got = mSteps.poll(STEP_TIMEOUT_MS, TimeUnit.MILLISECONDS);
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
			mSteps.add("connected");
		} else if (newState == BluetoothProfile.STATE_DISCONNECTED) {
			String reason = "disconnected, GATT status " + status;
			mSteps.add(reason);
			LogAndStreamSession session = mSession;
			if (session != null && !mClosed) {
				session.onLinkLost(reason);
			}
		}
	}

	@Override
	public void onMtuChanged(BluetoothGatt g, int mtu, int status) {
		mMtu = mtu;
		mSteps.add("mtu " + mtu);
		mListener.onLinkChanged(this);
	}

	@Override
	public void onServicesDiscovered(BluetoothGatt g, int status) {
		mSteps.add("services " + status);
	}

	@Override
	public void onDescriptorWrite(BluetoothGatt g, BluetoothGattDescriptor d, int status) {
		mSteps.add("subscribed " + status);
	}

	@Override
	public void onCharacteristicWrite(BluetoothGatt g, BluetoothGattCharacteristic c, int status) {
		mWriteDone.release();
	}

	/** Android 13 on. */
	@Override
	public void onCharacteristicChanged(BluetoothGatt g, BluetoothGattCharacteristic c, byte[] value) {
		LogAndStreamSession session = mSession;
		if (session != null) {
			session.onBytes(value);
		}
	}

	/** Android 12 and earlier. */
	@Override
	@SuppressWarnings("deprecation")
	public void onCharacteristicChanged(BluetoothGatt g, BluetoothGattCharacteristic c) {
		LogAndStreamSession session = mSession;
		if (session != null) {
			session.onBytes(c.getValue());
		}
	}

	@Override
	public void onPhyUpdate(BluetoothGatt g, int txPhy, int rxPhy, int status) {
		onPhyRead(g, txPhy, rxPhy, status);
	}

	@Override
	public void onPhyRead(BluetoothGatt g, int txPhy, int rxPhy, int status) {
		mPhy = txPhy == rxPhy ? "PHY " + phyName(txPhy)
				: "PHY " + phyName(txPhy) + " out, " + phyName(rxPhy) + " in";
		mListener.onLinkChanged(this);
	}

	/**
	 * Android 8 on calls this when the connection parameters change. It is hidden from the SDK,
	 * so it cannot be marked as an override, but it is called on any subclass that has it.
	 */
	public void onConnectionUpdated(BluetoothGatt g, int interval, int latency, int timeout, int status) {
		mInterval = String.format(Locale.ROOT, "%.2f ms interval", interval * 1.25);
		mListener.onLinkChanged(this);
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
			return String.valueOf(phy);
		}
	}
}
