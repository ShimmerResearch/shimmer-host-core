package com.shimmerresearch.logandstream.capture;

import java.io.IOException;
import java.util.Arrays;
import java.util.Locale;
import java.util.UUID;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.Semaphore;
import java.util.concurrent.TimeUnit;
import java.util.function.Consumer;
import java.util.function.IntConsumer;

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
 * On a Shimmer3R it also reaches the Bluetooth module's update service on the same connection
 * ({@link #moduleUpdate()}, bindings/HOST.md).
 * <p>
 * {@link #open} runs the GATT steps one at a time, waiting for each one's callback, so it blocks:
 * call it off the main thread. Android runs one GATT operation at a time, so every write and
 * subscription after it takes {@link #mOperation} until its callback.
 */
@SuppressLint("MissingPermission") // CaptureActivity has the Bluetooth permissions before it scans
final class GattLink extends BluetoothGattCallback implements CaptureLink {

	/** Hears that the MTU, the connection interval or the PHY changed; on a Binder thread. */
	interface Listener {
		void onLinkChanged(GattLink link);
	}

	private static final UUID CCCD = UUID.fromString("00002902-0000-1000-8000-00805f9b34fb");
	private static final long STEP_TIMEOUT_MS = 20000;
	/** The IF820's OTA firmware upgrade service, for plain and for signed images, and its characteristics (bindings/HOST.md). */
	private static final UUID OTA_SERVICE = UUID.fromString("ae5d1e47-5c13-43a0-8635-82ad38a1381f");
	private static final UUID OTA_SECURE_SERVICE = UUID.fromString("c7261110-f425-447a-a1bd-9d7246768bd8");
	private static final UUID OTA_CONTROL_POINT = UUID.fromString("a3dd50bf-f7a7-4e99-838e-570a086c661b");
	private static final UUID OTA_DATA = UUID.fromString("a2e86c7a-d961-4091-b74f-2409e72efe26");

	/**
	 * The most bytes a host writes to a Shimmer3R's IF820 at once (bindings/HOST.md). Its module
	 * firmware v1.4.16.16, on every Shimmer3R shipped, never answers a write of 64 bytes or more: the
	 * command goes unacknowledged and that connection answers nothing more. 20 is what every link
	 * carries.
	 */
	static final int SHIMMER3R_MAX_WRITE = 20;

	/** The device's serial service over BLE, by its advertised name. */
	static final class Profile {
		final UUID service;
		final UUID write;
		final UUID notify;
		/** The most bytes the module takes in one write; MAX_VALUE for no limit of its own. */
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
				return new Profile("65333333-a115-11e2-9e9a-0800200ca100", ca102, ca102, SHIMMER3R_MAX_WRITE);
			}
			// The Shimmer3's RN4678. Its data characteristic offers notifications and indications.
			return new Profile("49535343-fe7d-4ae5-8fa9-9fafd205e455", "49535343-8841-43f4-a8d4-ecbe34729bb3",
					"49535343-1e4d-4bd9-ba61-23c647249616", Integer.MAX_VALUE);
		}
	}

	/**
	 * The most bytes one write carries: the ATT payload of the MTU, and no more than the module takes.
	 */
	static int pieceSize(int mtu, Profile profile) {
		return Math.min(Math.max(1, mtu - 3), profile.maxWrite);
	}

	private final Listener mListener;
	private final BlockingQueue<String> mSteps = new LinkedBlockingQueue<String>();
	/** One GATT operation at a time: taken before each, given back by its callback. */
	private final Semaphore mOperation = new Semaphore(1);
	private final BlockingQueue<Integer> mWritten = new LinkedBlockingQueue<Integer>();
	private volatile LogAndStreamSession mSession;
	private volatile boolean mClosed;
	private volatile int mMtu = 23;
	/** The device's serial service, once open. */
	private volatile Profile mProfile;
	private volatile String mInterval = "interval not reported";
	private volatile String mPhy = "PHY not reported";
	private volatile BluetoothGatt mGatt;
	private BluetoothGattCharacteristic mWriteChar;
	private Context mContext;
	private BluetoothDevice mDevice;
	private String mName;
	private volatile UpdateLink mUpdate;

	GattLink(Listener listener) {
		mListener = listener;
	}

	/**
	 * Connects, asks for an MTU of 517, subscribes to the device's notifications (not indications),
	 * then asks for the PHY and the connection priority given. Blocks until subscribed.
	 */
	void open(Context context, BluetoothDevice device, String name, int priority, boolean phy2m)
			throws IOException, InterruptedException {
		mContext = context;
		mDevice = device;
		mName = name;
		connectAndDiscover();
		Profile profile = Profile.of(name);
		mProfile = profile;
		BluetoothGattService service = mGatt.getService(profile.service);
		if (service == null) {
			throw new IOException("no serial service on " + name);
		}
		mWriteChar = service.getCharacteristic(profile.write);
		BluetoothGattCharacteristic notifyChar = service.getCharacteristic(profile.notify);
		if (mWriteChar == null || notifyChar == null || !mGatt.setCharacteristicNotification(notifyChar, true)) {
			throw new IOException("no serial characteristics on " + name);
		}
		if (!subscribe(notifyChar, true)) {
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

	/** Connects to the device, asks for an MTU of 517 and discovers its services. */
	private void connectAndDiscover() throws IOException, InterruptedException {
		mSteps.clear();
		mGatt = mDevice.connectGatt(mContext, false, this, BluetoothDevice.TRANSPORT_LE);
		expect("connected", "connection");
		mGatt.requestMtu(517);
		expect(null, "MTU");
		if (!mGatt.discoverServices()) {
			throw new IOException("service discovery refused");
		}
		expect("services 0", "services");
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

	/** The Bluetooth module's update channel on this connection; the library says whether the device has one. */
	@Override
	public UpdateChannel moduleUpdate() {
		return new UpdateLink();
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

	/** On the session's protocol thread, one at a time. */
	@Override
	@SuppressWarnings("deprecation") // the form that runs on Android 7 to 12 as well
	public void write(byte[] bytes) throws Exception {
		if (mClosed) {
			throw new IOException("link closed");
		}
		// A write without response longer than the ATT payload is cut short by the stack, and a
		// Shimmer3R's module takes less than that: the write is sent in pieces no longer than either,
		// in order, which the firmware reads as one stream.
		int most = pieceSize(mMtu, mProfile);
		for (int from = 0; from < bytes.length; from += most) {
			writePiece(Arrays.copyOfRange(bytes, from, Math.min(bytes.length, from + most)));
		}
	}

	@SuppressWarnings("deprecation")
	private void writePiece(byte[] piece) throws Exception {
		if (!mOperation.tryAcquire(2, TimeUnit.SECONDS)) {
			throw new IOException("the link was busy for 2 s");
		}
		mWritten.clear();
		mWriteChar.setWriteType(BluetoothGattCharacteristic.WRITE_TYPE_NO_RESPONSE);
		mWriteChar.setValue(piece);
		if (!mGatt.writeCharacteristic(mWriteChar)) {
			freeOperation();
			throw new IOException("write refused");
		}
		if (mWritten.poll(2, TimeUnit.SECONDS) == null) {
			freeOperation();
			throw new IOException("no write callback within 2 s");
		}
	}

	/** Ends the GATT operation under way, if one is: a late callback after a timeout frees nothing twice. */
	private void freeOperation() {
		synchronized (mOperation) {
			if (mOperation.availablePermits() == 0) {
				mOperation.release();
			}
		}
	}

	/** Turns a characteristic's notifications on or off: a GATT operation, whose callback is onDescriptorWrite. */
	@SuppressWarnings("deprecation")
	private boolean subscribe(BluetoothGattCharacteristic c, boolean on) throws InterruptedException {
		BluetoothGattDescriptor cccd = c.getDescriptor(CCCD);
		if (cccd == null) {
			return false;
		}
		if (!mOperation.tryAcquire(STEP_TIMEOUT_MS, TimeUnit.MILLISECONDS)) {
			return false;
		}
		cccd.setValue(on ? BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE : BluetoothGattDescriptor.DISABLE_NOTIFICATION_VALUE);
		if (!mGatt.writeDescriptor(cccd)) {
			freeOperation();
			return false;
		}
		return true;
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
		// A connection the update channel replaced says nothing more.
		if (mGatt != null && g != mGatt) {
			return;
		}
		if (newState == BluetoothProfile.STATE_CONNECTED) {
			mSteps.add("connected");
		} else if (newState == BluetoothProfile.STATE_DISCONNECTED) {
			String reason = "disconnected, GATT status " + status;
			mSteps.add(reason);
			// An operation in flight never hears its callback now.
			freeOperation();
			UpdateLink update = mUpdate;
			if (update != null) {
				update.lost();
			}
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
		freeOperation();
		mSteps.add("subscribed " + status);
	}

	@Override
	public void onCharacteristicWrite(BluetoothGatt g, BluetoothGattCharacteristic c, int status) {
		freeOperation();
		mWritten.add(status);
	}

	/** Android 13 on. */
	@Override
	public void onCharacteristicChanged(BluetoothGatt g, BluetoothGattCharacteristic c, byte[] value) {
		changed(c, value);
	}

	/** Android 12 and earlier. */
	@Override
	@SuppressWarnings("deprecation")
	public void onCharacteristicChanged(BluetoothGatt g, BluetoothGattCharacteristic c) {
		changed(c, c.getValue());
	}

	private void changed(BluetoothGattCharacteristic c, byte[] value) {
		if (OTA_CONTROL_POINT.equals(c.getUuid())) {
			UpdateLink update = mUpdate;
			if (update != null && value != null && value.length > 0) {
				update.status(value[0] & 0xFF);
			}
			return;
		}
		LogAndStreamSession session = mSession;
		if (session != null) {
			session.onBytes(value);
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

	/**
	 * The update channel on this link (bindings/HOST.md): its operations run one at a time on a
	 * thread of its own, each GATT operation waiting for its callback, and answer through theirs.
	 */
	private final class UpdateLink implements UpdateChannel {
		private final ExecutorService mThread = Executors.newSingleThreadExecutor(r -> {
			Thread t = new Thread(r, "GattUpdateChannel");
			t.setDaemon(true);
			return t;
		});
		private volatile IntConsumer mOnStatus;
		private volatile Runnable mOnLost;
		private BluetoothGattCharacteristic mControl;
		private BluetoothGattCharacteristic mData;

		@Override
		public void open(IntConsumer onStatus, Runnable onLost, Opened then) {
			mOnStatus = onStatus;
			mOnLost = onLost;
			mThread.execute(() -> find(then));
		}

		@Override
		public void reconnect(Opened then) {
			mThread.execute(() -> {
				try {
					BluetoothGatt old = mGatt;
					if (old != null) {
						old.close();
					}
					freeOperation();
					connectAndDiscover();
				} catch (IOException e) {
					then.failed("the device did not connect again: " + e.getMessage(), true);
					return;
				} catch (InterruptedException e) {
					Thread.currentThread().interrupt();
					then.failed("interrupted", true);
					return;
				}
				find(then);
			});
		}

		/** Finds either service and its characteristics, and subscribes to the control point. */
		private void find(Opened then) {
			BluetoothGatt gatt = mGatt;
			if (gatt == null || mClosed) {
				then.failed("the link is closed", true);
				return;
			}
			boolean secure = false;
			BluetoothGattService service = gatt.getService(OTA_SERVICE);
			if (service == null) {
				service = gatt.getService(OTA_SECURE_SERVICE);
				secure = service != null;
			}
			if (service == null) {
				then.failed("the device has no Bluetooth module update service", false);
				return;
			}
			mControl = service.getCharacteristic(OTA_CONTROL_POINT);
			mData = service.getCharacteristic(OTA_DATA);
			if (mControl == null || mData == null) {
				then.failed("the update service lacks its characteristics", false);
				return;
			}
			mUpdate = this;
			try {
				mSteps.clear();
				if (!gatt.setCharacteristicNotification(mControl, true) || !subscribe(mControl, true)) {
					then.failed("subscribing to the control point was refused", true);
					return;
				}
				expect("subscribed 0", "the control point's subscription");
			} catch (IOException e) {
				then.failed(e.getMessage(), true);
				return;
			} catch (InterruptedException e) {
				Thread.currentThread().interrupt();
				then.failed("interrupted", true);
				return;
			}
			then.opened(secure);
		}

		@Override
		@SuppressWarnings("deprecation")
		public void write(boolean toData, byte[] bytes, Consumer<Boolean> then) {
			mThread.execute(() -> {
				BluetoothGatt gatt = mGatt;
				BluetoothGattCharacteristic c = toData ? mData : mControl;
				boolean ok = false;
				try {
					if (gatt != null && c != null && mOperation.tryAcquire(STEP_TIMEOUT_MS, TimeUnit.MILLISECONDS)) {
						mWritten.clear();
						c.setWriteType(BluetoothGattCharacteristic.WRITE_TYPE_DEFAULT);
						c.setValue(bytes);
						if (gatt.writeCharacteristic(c)) {
							Integer status = mWritten.poll(STEP_TIMEOUT_MS, TimeUnit.MILLISECONDS);
							ok = status != null && status == BluetoothGatt.GATT_SUCCESS;
						} else {
							freeOperation();
						}
					}
				} catch (InterruptedException e) {
					Thread.currentThread().interrupt();
				}
				then.accept(ok);
			});
		}

		@Override
		public void drop() {
			BluetoothGatt gatt = mGatt;
			if (gatt != null) {
				gatt.disconnect();
			}
		}

		@Override
		public void close() {
			mThread.execute(() -> {
				BluetoothGatt gatt = mGatt;
				BluetoothGattCharacteristic c = mControl;
				mUpdate = null;
				if (gatt != null && c != null && !mClosed) {
					gatt.setCharacteristicNotification(c, false);
					try {
						subscribe(c, false);
					} catch (InterruptedException e) {
						Thread.currentThread().interrupt();
					}
				}
			});
			mThread.shutdown();
		}

		void status(int status) {
			IntConsumer onStatus = mOnStatus;
			if (onStatus != null) {
				onStatus.accept(status);
			}
		}

		void lost() {
			Runnable onLost = mOnLost;
			if (onLost != null) {
				onLost.run();
			}
		}
	}
}
