package com.shimmerresearch.hostcore.capture;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

import com.shimmerresearch.hostcore.Channel;
import com.shimmerresearch.hostcore.RecordedDevice;
import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.logandstream.ShimmerNames;

import android.Manifest;
import android.annotation.SuppressLint;
import android.app.Activity;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothGatt;
import android.bluetooth.BluetoothManager;
import android.bluetooth.le.BluetoothLeScanner;
import android.bluetooth.le.ScanCallback;
import android.bluetooth.le.ScanRecord;
import android.bluetooth.le.ScanResult;
import android.bluetooth.le.ScanSettings;
import android.content.Context;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelUuid;
import android.text.TextUtils;
import android.util.Log;
import android.view.View;
import android.view.WindowManager;
import android.widget.AdapterView;
import android.widget.ArrayAdapter;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.LinearLayout;
import android.widget.Spinner;
import android.widget.TextView;

/**
 * Shimmer Capture: a Shimmer3 or Shimmer3R over Android's own Bluetooth, or the recorded
 * sensor, through the shimmer-host-core library, doing what bindings/CAPTURE.md has every
 * Capture app do.
 * <p>
 * The library runs the protocol; {@link Device} runs the binding's session over a link
 * ({@link GattLink}, {@link RecordedSensor}) and keeps what it reports, and this shows it. Commands
 * block until the device answers, so they run on {@link #mWorker}, one at a time; whatever touches
 * a view goes through {@link #runOnUiThread}.
 */
@SuppressLint("MissingPermission") // the Bluetooth permissions are granted before the first scan
public final class CaptureActivity extends Activity implements Device.Listener, GattLink.Listener {

	private static final String TAG = "ShimmerCapture";
	private static final long SCAN_MS = 15000;
	private static final int[] RATE_TEST_S = { 5, 10, 30 };
	private static final double[] DRIFT_EVERY_S = { 1, 10, 30, 60 };
	private static final long REFRESH_MS = 40;
	private static final int LOG_LINES = 200;
	private static final String[] PRIORITY_NAMES = { "high", "balanced", "low power" };
	private static final int[] PRIORITIES = { BluetoothGatt.CONNECTION_PRIORITY_HIGH,
			BluetoothGatt.CONNECTION_PRIORITY_BALANCED, BluetoothGatt.CONNECTION_PRIORITY_LOW_POWER };

	private final Handler mUi = new Handler(Looper.getMainLooper());
	private final ExecutorService mWorker = Executors.newSingleThreadExecutor();
	private final Map<String, TextView> mFound = new HashMap<String, TextView>();
	private final ArrayDeque<LogEntry> mLogLines = new ArrayDeque<LogEntry>();
	private BluetoothAdapter mAdapter;
	private boolean mScanning;

	private volatile Device mDevice;
	/** On the main thread: a connection is under way, and the device whose ended session is being closed. */
	private boolean mConnecting;
	private Device mReleasing;
	/** The channels the panel menu was made for, to make it again when they change. */
	private List<Channel> mPanelsFor;
	/**
	 * The columns the plot shows, and for each of the panel menu's items, its channels' columns,
	 * names and units (bindings/CAPTURE.md's panels).
	 */
	private volatile int[] mPlotColumns = new int[0];
	/** The calibrated Timestamp's column: each sample's place on the plot's time axis; -1 if none. */
	private volatile int mTimeColumn = -1;
	private List<int[]> mPanelColumns = new ArrayList<int[]>();
	private List<String[]> mPanelNames = new ArrayList<String[]>();
	private List<String> mPanelUnits = new ArrayList<String>();

	private Button mScanButton;
	private Button mDisconnectButton;
	private Button mStartButton;
	private Button mStopButton;
	private Button mRateButton;
	private Spinner mPriority;
	private CheckBox mPhy2m;
	private Spinner mChannel;
	private SignalPlot mPlot;
	private TextView mLinkState;
	private TextView mLinkInfo;
	private TextView mDeviceInfo;
	private TextView mDeviceMore;
	private TextView mStreamStats;
	private TextView mRateResult;
	private TextView mLog;
	private LinearLayout mDeviceList;
	private Spinner mRateSeconds;
	private Ui mUiViews;
	private TextView mFactoryReport;
	private Button mShareReport;
	private volatile java.io.File mLastReport;
	private long mShownReportAt;
	private TextView mRecordingText;
	private ConfigureView mConfigure;
	private CalibrationView mCalibration;
	private SdCardView mSdCard;
	private EventsView mEvents;
	private static final int CHOOSE_IMAGE = 2;
	/** The event markers and audio view's Open a file. */
	static final int OPEN_EVENT_OR_AUDIO_FILE = 3;
	/** The configuration editor's Load .bin. */
	static final int LOAD_CONFIGURATION_IMAGE = 4;
	private volatile byte[] mImage;
	private volatile String mImageName;
	/** The image chosen, as the card shows it: its name, its size and its CRC-32. */
	private volatile String mImageLine;
	private TextView mModuleText;
	/** The recorded sensor: one device, kept across connections (bindings/CAPTURE.md). Made at the first, on the worker. */
	private RecordedDevice mRecorded;
	/** Reconnecting automatically (bindings/CAPTURE.md): the setting, the banner, and the reconnect under way, if one. */
	private CheckBox mAutoReconnect;
	private View mReconnectBanner;
	private TextView mReconnectText;
	private Button mReconnectCancel;
	private volatile AutoReconnect mReconnect;
	/** A reconnect was cancelled: nothing is reconnected until the next connect the user starts. On the main thread. */
	private boolean mReconnectCancelled;

	/** What a connect is made on, kept so that a reconnect makes the same one: a BLE device as the platform knows it, or the recorded sensor. */
	private interface Target {
		String name();

		/** What the banner calls the link: {@code BLE}, {@code Recorded}. */
		String link();

		/** A new link to it, not yet open. */
		CaptureLink make();

		/** Opens the link; one that does not open is closed, and the reason thrown. */
		void open(CaptureLink link) throws Exception;
	}

	/** One try of a reconnect: its link, and its device once the link is open. */
	private static final class Try {
		volatile CaptureLink link;
		volatile Device device;
	}

	/** The recorded sensor's traces, from the app's assets, in the order it answers from them. */
	static List<String> recordedTraces(Context context) throws IOException {
		List<String> traces = new ArrayList<String>();
		for (String name : RecordedSensor.CAPTURE_TRACES) {
			try (InputStream in = context.getAssets().open("traces/" + name + ".trace")) {
				ByteArrayOutputStream text = new ByteArrayOutputStream();
				byte[] buffer = new byte[64 * 1024];
				for (int n = in.read(buffer); n >= 0; n = in.read(buffer)) {
					text.write(buffer, 0, n);
				}
				traces.add(new String(text.toByteArray(), StandardCharsets.UTF_8));
			}
		}
		return traces;
	}

	@Override
	protected void onCreate(Bundle state) {
		super.onCreate(state);
		setContentView(R.layout.activity_capture);
		getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
		mScanButton = findViewById(R.id.scan);
		mDisconnectButton = findViewById(R.id.disconnect);
		mStartButton = findViewById(R.id.start);
		mStopButton = findViewById(R.id.stop);
		mRateButton = findViewById(R.id.rate_test);
		mPriority = findViewById(R.id.priority);
		mPhy2m = findViewById(R.id.phy_2m);
		mChannel = findViewById(R.id.channel);
		mPlot = findViewById(R.id.plot);
		mLinkState = findViewById(R.id.link_state);
		mLinkInfo = findViewById(R.id.link_info);
		mDeviceInfo = findViewById(R.id.device_info);
		mDeviceMore = findViewById(R.id.device_more);
		mStreamStats = findViewById(R.id.stream_stats);
		mRateResult = findViewById(R.id.rate_result);
		mLog = findViewById(R.id.log);
		mDeviceList = findViewById(R.id.device_list);
		mRateSeconds = findViewById(R.id.rate_seconds);
		mUiViews = new Ui(this);
		makeCommands(findViewById(R.id.commands));
		makeRecording(findViewById(R.id.recording));
		LinearLayout views = findViewById(R.id.views);
		mConfigure = new ConfigureView(this, mUiViews, mWorker, () -> mDevice, views);
		mCalibration = new CalibrationView(this, mUiViews, mWorker, () -> mDevice, views);
		mEvents = new EventsView(this, mUiViews, mWorker, () -> mDevice, views);
		new NamesView(this, mUiViews, mWorker, () -> mDevice, views);
		mSdCard = new SdCardView(this, mUiViews, mWorker, () -> mDevice, views);
		makeModuleUpdate(views);

		mAdapter = ((BluetoothManager) getSystemService(BLUETOOTH_SERVICE)).getAdapter();
		mPriority.setAdapter(menu(PRIORITY_NAMES));
		mChannel.setAdapter(menu(new String[0]));

		mAutoReconnect = findViewById(R.id.auto_reconnect);
		mReconnectBanner = findViewById(R.id.reconnect_banner);
		mReconnectText = findViewById(R.id.reconnect_text);
		mReconnectCancel = findViewById(R.id.reconnect_cancel);
		android.content.SharedPreferences remembered = getPreferences(MODE_PRIVATE);
		mAutoReconnect.setChecked(AutoReconnect.settingOn(remembered.getString(AutoReconnect.SETTING_KEY, null)));
		mAutoReconnect.setOnCheckedChangeListener(
				(v, on) -> remembered.edit().putString(AutoReconnect.SETTING_KEY, AutoReconnect.remembered(on)).apply());
		mReconnectCancel.setOnClickListener(v -> cancelReconnect());

		mScanButton.setOnClickListener(v -> scan());
		mDisconnectButton.setOnClickListener(v -> {
			// While a reconnect runs, this is its Cancel.
			if (mReconnect != null) {
				cancelReconnect();
			} else {
				command(Device::disconnect);
			}
		});
		mStartButton.setOnClickListener(v -> {
			showPanel(mChannel.getSelectedItemPosition());
			command(Device::startStreaming);
		});
		mStopButton.setOnClickListener(v -> command(Device::stopStreaming));
		String[] seconds = new String[RATE_TEST_S.length];
		for (int i = 0; i < seconds.length; i++) {
			seconds[i] = RATE_TEST_S[i] + " s";
		}
		mRateSeconds.setAdapter(menu(seconds));
		mRateButton.setOnClickListener(v -> {
			mRateResult.setText("Measuring…");
			int s = RATE_TEST_S[mRateSeconds.getSelectedItemPosition()];
			command(d -> d.dataRateTest(s));
		});
		mPriority.setOnItemSelectedListener(new Chosen(position -> {
			GattLink link = gattLink();
			if (link != null) {
				link.setPriority(PRIORITIES[position]);
				say("Asked for " + PRIORITY_NAMES[position] + " priority");
			}
		}));
		mPhy2m.setOnCheckedChangeListener((v, checked) -> {
			GattLink link = gattLink();
			if (link != null) {
				link.setPhy2m(checked);
				say("Asked for the " + (checked ? "2M" : "1M") + " PHY");
			}
		});
		mChannel.setOnItemSelectedListener(new Chosen(this::showPanel));
		listRecordedSensor();
		showState();
		mUi.post(mRefresh);
		say("Ready: scan for a Shimmer3 or Shimmer3R, or connect the recorded sensor");
	}

	@Override
	protected void onDestroy() {
		mUi.removeCallbacksAndMessages(null);
		stopScan();
		cancelReconnect();
		Device device = mDevice;
		if (device != null) {
			mWorker.execute(device::disconnect);
		}
		mWorker.execute(() -> {
			if (mRecorded != null) {
				mRecorded.close();
			}
		});
		mWorker.shutdown();
		super.onDestroy();
	}

	// Scanning

	private String[] permissionsNeeded() {
		if (Build.VERSION.SDK_INT >= 31) {
			return new String[] { Manifest.permission.BLUETOOTH_SCAN, Manifest.permission.BLUETOOTH_CONNECT };
		}
		return new String[] { Manifest.permission.ACCESS_FINE_LOCATION };
	}

	private void scan() {
		for (String permission : permissionsNeeded()) {
			if (checkSelfPermission(permission) != PackageManager.PERMISSION_GRANTED) {
				requestPermissions(permissionsNeeded(), 1);
				return;
			}
		}
		if (mAdapter == null || !mAdapter.isEnabled()) {
			say("Bluetooth is off: turn it on, then scan again");
			return;
		}
		BluetoothLeScanner scanner = mAdapter.getBluetoothLeScanner();
		mFound.clear();
		mDeviceList.removeAllViews();
		listRecordedSensor();
		scanner.startScan(null, new ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY).build(),
				mScanCallback);
		mScanning = true;
		mScanButton.setText("Scanning…");
		mScanButton.setEnabled(false);
		mUi.postDelayed(this::stopScan, SCAN_MS);
		say("Scanning for " + SCAN_MS / 1000 + " s" + (Build.VERSION.SDK_INT < 31 ? " (needs location on)" : ""));
	}

	@Override
	public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] results) {
		for (int result : results) {
			if (result != PackageManager.PERMISSION_GRANTED) {
				say("Without the Bluetooth permissions the app cannot scan");
				return;
			}
		}
		scan();
	}

	private void stopScan() {
		if (mScanning) {
			mScanning = false;
			if (mAdapter != null && mAdapter.isEnabled()) {
				mAdapter.getBluetoothLeScanner().stopScan(mScanCallback);
			}
			mScanButton.setText("Scan");
			showState();
		}
	}

	/** The recorded sensor, first in the device list: a Shimmer3R answered from the conformance traces. */
	private void listRecordedSensor() {
		TextView row = deviceRow();
		row.setText(RecordedSensor.NAME + "    no hardware    connect ›");
		row.setOnClickListener(v -> connectRecorded());
		mDeviceList.addView(row);
	}

	private TextView deviceRow() {
		TextView row = new TextView(this);
		row.setTextSize(16);
		row.setPadding(8, 24, 8, 24);
		return row;
	}

	/** On the main thread. */
	private final ScanCallback mScanCallback = new ScanCallback() {
		@Override
		public void onScanResult(int callbackType, ScanResult result) {
			// Either name (bindings/HOST.md): a Shimmer3 advertises S3BLE-XXXX while its device name is
			// Shimmer3-XXXX; a renamed Shimmer3R still advertises its service.
			ScanRecord record = result.getScanRecord();
			String advertised = record != null ? record.getDeviceName() : null;
			String deviceName = result.getDevice().getName();
			List<String> services = new ArrayList<>();
			if (record != null && record.getServiceUuids() != null) {
				for (ParcelUuid u : record.getServiceUuids()) {
					services.add(u.toString());
				}
			}
			if (!ShimmerNames.isShimmer(advertised, deviceName, services)) {
				return;
			}
			String name = ShimmerNames.shown(advertised, deviceName);
			if (name == null) {
				name = result.getDevice().getAddress();
			}
			BluetoothDevice device = result.getDevice();
			TextView row = mFound.get(device.getAddress());
			if (row == null) {
				row = deviceRow();
				String chosen = name;
				row.setOnClickListener(v -> connect(device, chosen));
				mFound.put(device.getAddress(), row);
				mDeviceList.addView(row);
			}
			row.setText(name + "    " + result.getRssi() + " dBm    connect ›");
		}

		@Override
		public void onScanFailed(int errorCode) {
			say("Scan failed, error " + errorCode);
			stopScan();
		}
	};

	// The link

	/** Whether a device is connected or connecting: then Connect only says so (bindings/CAPTURE.md, each device once). */
	private boolean alreadyConnected(String name) {
		if (mReconnect != null) {
			say("Reconnecting: Cancel it before connecting " + name);
			return true;
		}
		if (mConnecting) {
			say("Still connecting: " + name + " is not connected until that ends");
			return true;
		}
		Device device = mDevice;
		if (device == null || device.figures().ended) {
			return false;
		}
		say((device.name.equals(name) ? name + " is already connected"
				: device.name + " is connected: disconnect it first, as the app connects one device at a time"));
		return true;
	}

	private void connect(BluetoothDevice target, String name) {
		if (alreadyConnected(name)) {
			return;
		}
		stopScan();
		int priority = PRIORITIES[mPriority.getSelectedItemPosition()];
		boolean phy2m = mPhy2m.isChecked();
		connecting(name);
		say("Connecting to " + name + " (" + target.getAddress() + ")");
		Target kept = new Target() {
			@Override
			public String name() {
				return name;
			}

			@Override
			public String link() {
				return "BLE";
			}

			@Override
			public CaptureLink make() {
				return new GattLink(CaptureActivity.this);
			}

			@Override
			public void open(CaptureLink link) throws Exception {
				try {
					((GattLink) link).open(CaptureActivity.this, target, name, priority, phy2m);
				} catch (Exception e) {
					link.close();
					throw e;
				}
			}
		};
		mWorker.execute(() -> {
			CaptureLink link = kept.make();
			try {
				kept.open(link);
			} catch (Exception e) {
				say("Could not connect to " + name + ": " + e.getMessage());
				runOnUiThread(this::connected);
				return;
			}
			handshake(new Device(name, link, this), kept);
		});
	}

	private void connectRecorded() {
		if (alreadyConnected(RecordedSensor.NAME)) {
			return;
		}
		stopScan();
		connecting(RecordedSensor.NAME);
		mWorker.execute(() -> {
			if (mRecorded == null) {
				try {
					mRecorded = new RecordedDevice(recordedTraces(this));
				} catch (IOException e) {
					say("The recorded sensor's traces are missing: " + e.getMessage());
					runOnUiThread(this::connected);
					return;
				}
			}
			Target kept = new Target() {
				@Override
				public String name() {
					return RecordedSensor.NAME;
				}

				@Override
				public String link() {
					return "Recorded";
				}

				@Override
				public CaptureLink make() {
					return new RecordedSensor(mRecorded);
				}

				@Override
				public void open(CaptureLink link) {
					// Opened by the session's attach.
				}
			};
			handshake(new Device(RecordedSensor.NAME, kept.make(), this), kept);
		});
	}

	private void connecting(String name) {
		mConnecting = true;
		mReconnectCancelled = false;
		showBanner(null);
		mLinkState.setText("Connecting to " + name + "…");
		mScanButton.setEnabled(false);
		mDeviceInfo.setText("–");
		mRateResult.setText("");
		mStreamStats.setText("");
	}

	/** On the worker: the handshake over a link already open. Connected, its drop is heard, to reconnect on {@code kept}. */
	private void handshake(Device device, Target kept) {
		Device before = mDevice;
		if (before != null) {
			before.release();
		}
		mDevice = device;
		if (!device.connect()) {
			say("Could not connect to " + device.name + ": " + device.figures().lastError);
		} else {
			hearDrop(device, kept);
		}
		runOnUiThread(this::connected);
	}

	// Reconnecting automatically (bindings/CAPTURE.md)
	//
	// The rules and the timing are AutoReconnect's, over the library's Reconnector. The activity gives it
	// a try, which is the connect a device's row runs on the device it kept, shows its banner, and has
	// the device that came back put back what was running (Device.resume).

	private void hearDrop(Device device, Target kept) {
		device.onDropped((reason, before, byUpdate) -> runOnUiThread(() -> dropped(device, kept, reason, before, byUpdate)));
	}

	/** On the main thread: the link of the device shown dropped. Reconnected, unless the module's update dropped it, a reconnect was cancelled, or the setting is off. */
	private void dropped(Device device, Target kept, String reason, AutoReconnect.Before before, boolean byUpdate) {
		if (device != mDevice || mReconnect != null || isFinishing() || isDestroyed()) {
			return;
		}
		String held = AutoReconnect.heldReason(mAutoReconnect.isChecked(), false, byUpdate, mReconnectCancelled);
		if (held != null) {
			say("The sensor disconnected (" + reason + "); " + held);
			return;
		}
		sayLine(AutoReconnect.droppedLine(reason, kept.link()));
		final Map<Integer, Try> tries = new ConcurrentHashMap<Integer, Try>();
		mReconnect = AutoReconnect.start(kept.link(), new AutoReconnect.Host() {
			@Override
			public void connect(int attempt) throws Exception {
				Try t = new Try();
				tries.put(attempt, t);
				t.link = kept.make();
				kept.open(t.link);
				Device next = new Device(kept.name(), t.link, CaptureActivity.this);
				t.device = next;
				Device old = mDevice;
				if (old != null) {
					// An ended session still holds its link: closed on the worker, as showState does.
					mWorker.execute(old::release);
				}
				mDevice = next;
				if (!next.connect()) {
					throw new Exception(String.valueOf(next.figures().lastError));
				}
			}

			@Override
			public void release(int attempt, boolean late) {
				Try t = tries.get(attempt);
				if (t == null) {
					return;
				}
				// Off the reconnect's lock: a device is disconnected, a link still opening is closed, which ends its connect.
				new Thread(() -> {
					Device made = t.device;
					CaptureLink link = t.link;
					if (made != null) {
						made.disconnect();
					} else if (link != null) {
						link.close();
					}
				}, "ShimmerCapture-release").start();
			}

			@Override
			public void banner(String text) {
				runOnUiThread(() -> {
					if (mReconnect != null) {
						showBanner(text);
					}
				});
			}

			@Override
			public void log(String line) {
				sayLine(line);
			}

			@Override
			public void finished(AutoReconnect.Result result) {
				runOnUiThread(() -> reconnected(result, tries.get(result.attempts), kept, before));
			}
		});
		showBanner(AutoReconnect.bannerStart(kept.link()));
		showState();
	}

	/** Cancel, for the whole reconnect: it ends for good, and the link a cancelled try makes after that is closed. On the main thread. */
	private void cancelReconnect() {
		AutoReconnect r = mReconnect;
		if (r != null) {
			mReconnectCancelled = true;
			r.cancel();
		}
	}

	/** On the main thread: the reconnect is over. Connected, what was running is put back; given up, connecting is left to the user. */
	private void reconnected(AutoReconnect.Result result, Try back, Target kept, AutoReconnect.Before before) {
		mReconnect = null;
		showBanner(null);
		Device device = back == null ? null : back.device;
		if (result.outcome == com.shimmerresearch.hostcore.ReconnectAction.Outcome.CONNECTED && device != null) {
			// The link that came back can be reconnected in its turn.
			hearDrop(device, kept);
			mWorker.execute(() -> {
				say(device.resume(before, SharedFiles.folder(this)));
				runOnUiThread(this::showState);
			});
		} else if (result.outcome == com.shimmerresearch.hostcore.ReconnectAction.Outcome.GAVE_UP) {
			showBanner(AutoReconnect.GAVE_UP);
		}
		showState();
	}

	/** The banner's words, with Cancel while a reconnect runs; null hides it. On the main thread. */
	private void showBanner(String text) {
		if (mReconnectBanner == null) {
			return;
		}
		mReconnectText.setText(text == null ? "" : text);
		mReconnectCancel.setVisibility(mReconnect != null ? View.VISIBLE : View.GONE);
		mReconnectBanner.setVisibility(text != null ? View.VISIBLE : View.GONE);
	}

	/** A line as the shared rules give it, "WARN " or "ERROR " before a warning or an error, in the event log at its level. Any thread. */
	private void sayLine(String line) {
		LogEntry.Level level = line.startsWith("ERROR ") ? LogEntry.Level.ERROR
				: line.startsWith("WARN ") ? LogEntry.Level.WARNING : LogEntry.Level.INFO;
		String text = level == LogEntry.Level.ERROR ? line.substring(6) : level == LogEntry.Level.WARNING ? line.substring(5) : line;
		onLog(new LogEntry(System.currentTimeMillis(), "", level, text));
	}

	/** On the main thread: the connection under way has ended, made or not. */
	private void connected() {
		mConnecting = false;
		showState();
	}

	private GattLink gattLink() {
		Device device = mDevice;
		return device != null && device.link instanceof GattLink ? (GattLink) device.link : null;
	}

	@Override
	public void onLinkChanged(GattLink link) {
		String text = link.describe();
		runOnUiThread(() -> mLinkInfo.setText(text));
	}

	// The device's log and samples, on its session's event thread

	@Override
	public void onLog(LogEntry entry) {
		Log.i(TAG, entry.line());
		runOnUiThread(() -> {
			mLogLines.addFirst(entry);
			while (mLogLines.size() > LOG_LINES) {
				mLogLines.removeLast();
			}
			List<String> lines = new ArrayList<String>();
			for (LogEntry e : mLogLines) {
				lines.add(e.line());
			}
			mLog.setText(TextUtils.join("\n", lines));
		});
	}

	@Override
	public void onSample(double[] values) {
		int[] columns = mPlotColumns;
		if (columns.length > 0) {
			double[] sample = new double[columns.length];
			for (int k = 0; k < columns.length; k++) {
				sample[k] = columns[k] < values.length ? values[columns[k]] : 0;
			}
			int time = mTimeColumn;
			mPlot.add(sample, time >= 0 && time < values.length ? values[time] : Double.NaN);
		}
	}

	@Override
	public void onMarker(double timeMs, String label, int channel) {
		mPlot.mark(timeMs, label, channel);
	}

	/** What the app did, in the event log. Any thread. */
	private void say(String line) {
		onLog(new LogEntry(System.currentTimeMillis(), "", LogEntry.Level.INFO, line));
	}

	// Commands

	/** A command on the chosen device, on the worker, then the screen brought up to date. */
	private void command(java.util.function.Consumer<Device> command) {
		Device device = mDevice;
		if (device == null) {
			return;
		}
		mWorker.execute(() -> {
			command.accept(device);
			runOnUiThread(this::showState);
		});
	}

	/**
	 * The commands of bindings/CAPTURE.md that act on the chosen device besides streaming: the
	 * battery and status, the red LED, the Bluetooth module, the sampling rate, the clock and its
	 * drift, SD logging and its configuration file, and the factory self-test. Each runs on the worker
	 * and waits for the device; another waits behind it.
	 */
	private void makeCommands(LinearLayout into) {
		Ui ui = mUiViews;
		java.util.function.Predicate<DeviceFigures> ready = DeviceFigures::ready;
		java.util.function.Predicate<DeviceFigures> readyOrStreaming = f -> f.ready() || f.streaming();
		into.addView(ui.section("Commands"));
		into.addView(ui.row(ui.button("Read battery", readyOrStreaming, v -> command(Device::readBattery)),
				ui.button("Read status", readyOrStreaming, v -> command(Device::readStatus))));
		into.addView(ui.row(ui.button("Toggle red LED", readyOrStreaming, v -> command(Device::toggleLed)),
				ui.button("Read Bluetooth module", ready, v -> command(Device::readBluetoothModule))));

		String[] rates = new String[Device.SAMPLING_RATES.length];
		for (int i = 0; i < rates.length; i++) {
			rates[i] = CsvFiles.number(Device.SAMPLING_RATES[i]) + " Hz";
		}
		Spinner rate = ui.menu(rates);
		into.addView(ui.row(rate, ui.button("Write the sampling rate", ready, v -> {
			double hz = Device.SAMPLING_RATES[rate.getSelectedItemPosition()];
			command(d -> d.setSamplingRate(hz));
		})));

		into.addView(ui.section("Clock"));
		into.addView(ui.row(ui.button("Read clock", ready, v -> command(Device::readClock)),
				ui.button("Set from this phone", ready, v -> command(Device::setClock))));
		String[] every = new String[DRIFT_EVERY_S.length];
		for (int i = 0; i < every.length; i++) {
			every[i] = "every " + CsvFiles.number(DRIFT_EVERY_S[i]) + " s";
		}
		Spinner drift = ui.menu(every);
		into.addView(ui.row(drift, ui.button("Measure drift", f -> f.connected() && !f.measuringDrift,
				v -> mDevice.startDrift(DRIFT_EVERY_S[drift.getSelectedItemPosition()]))));
		into.addView(ui.row(ui.button("Stop drift", f -> f.measuringDrift, v -> mDevice.stopDrift()),
				ui.button("Save drift", f -> f.driftSamples > 0, v -> command(d -> {
					try {
						shareLater(d.saveDrift(SharedFiles.folder(this)));
					} catch (IOException e) {
						say("Could not save the clock drift: " + e.getMessage());
					}
				}))));

		into.addView(ui.section("SD logging"));
		into.addView(ui.row(ui.button("Start logging", ready, v -> command(Device::startLogging)),
				ui.button("Stop logging", ready, v -> command(Device::stopLogging))));
		into.addView(ui.button("Update the SD configuration file", ready, v -> command(Device::updateSdLogConfig)));

		into.addView(ui.section("Factory self-test"));
		Spinner suite = ui.menu(Text.FACTORY_TEST_SUITES);
		into.addView(ui.row(suite, ui.button("Run", ready, v -> {
			int s = suite.getSelectedItemPosition();
			say("The factory test holds the device until its report ends; every other command waits");
			command(d -> {
				if (d.factoryTest(s)) {
					try {
						mLastReport = d.saveFactoryReport(SharedFiles.folder(this));
					} catch (IOException e) {
						say("Could not save the report: " + e.getMessage());
					}
				}
			});
		})));
		mShareReport = ui.button("Share the report", f -> mLastReport != null, v -> {
			if (mLastReport != null) {
				startActivity(SharedFiles.share(this, mLastReport));
			}
		});
		into.addView(mShareReport);
		mFactoryReport = ui.figures();
		into.addView(mFactoryReport);
	}

	/**
	 * Record to CSV (bindings/CAPTURE.md, Files): a file per recording in the app's storage, the
	 * folder the SD card's downloads go under too, written as it records and closed when it stops, when the stream stops or when the
	 * link drops; then shared from here.
	 */
	private void makeRecording(LinearLayout into) {
		Ui ui = mUiViews;
		into.addView(ui.row(ui.button("Record to CSV", f -> f.streaming() && !f.recordingNow, v -> {
			Device d = mDevice;
			try {
				d.startRecording(SharedFiles.folder(this));
			} catch (IOException e) {
				say("Could not record: " + e.getMessage());
			}
		}), ui.button("Stop recording", f -> f.recordingNow, v -> mDevice.stopRecording())));
		into.addView(ui.button("Share the last recording", f -> !f.recordingNow && f.recording != null, v -> {
			String file = mDevice.figures().recording;
			if (file != null) {
				startActivity(SharedFiles.share(this, new java.io.File(file)));
			}
		}));
		mRecordingText = ui.figures();
		into.addView(mRecordingText);
	}

	/**
	 * The Bluetooth module's update (bindings/CAPTURE.md): a Shimmer3R's IF820 updated over this BLE
	 * link with an image the person picks (shown by its name, its size and its CRC-32), after asking;
	 * its progress, what it is doing, Cancel (before VERIFY), and its result. Every other command
	 * waits behind it on the worker.
	 */
	private void makeModuleUpdate(LinearLayout into) {
		Ui ui = mUiViews;
		into.addView(ui.section("Bluetooth module's update"));
		into.addView(ui.row(ui.button("Choose the image", null, v -> {
			android.content.Intent pick = new android.content.Intent(android.content.Intent.ACTION_OPEN_DOCUMENT)
					.addCategory(android.content.Intent.CATEGORY_OPENABLE).setType("*/*");
			startActivityForResult(pick, CHOOSE_IMAGE);
		}), ui.button("Update", f -> f.ready() && mImage != null && !f.updatingModule, v -> confirmModuleUpdate()),
				ui.button("Cancel", f -> f.updatingModule, v -> mDevice.cancelModuleUpdate())));
		mModuleText = ui.figures();
		into.addView(mModuleText);
	}

	@Override
	protected void onActivityResult(int requestCode, int resultCode, android.content.Intent data) {
		super.onActivityResult(requestCode, resultCode, data);
		if (resultCode != RESULT_OK || data == null || data.getData() == null) {
			return;
		}
		if (requestCode == OPEN_EVENT_OR_AUDIO_FILE) {
			mEvents.opened(data.getData());
			return;
		}
		if (requestCode == LOAD_CONFIGURATION_IMAGE) {
			mConfigure.loaded(data.getData());
			return;
		}
		if (requestCode != CHOOSE_IMAGE) {
			return;
		}
		android.net.Uri uri = data.getData();
		try (InputStream in = getContentResolver().openInputStream(uri)) {
			ByteArrayOutputStream bytes = new ByteArrayOutputStream();
			byte[] buffer = new byte[64 * 1024];
			for (int n = in.read(buffer); n >= 0; n = in.read(buffer)) {
				bytes.write(buffer, 0, n);
			}
			byte[] image = bytes.toByteArray();
			// The file's own name, not the provider's ID for it ("video:834").
			String name = EventsView.displayName(getContentResolver(), uri);
			mImageLine = ModuleUpdate.imageLine(name, image);
			mImage = image;
			mImageName = name;
			say("The module's image: " + mImageLine);
		} catch (IOException | NullPointerException e) {
			say("Could not read the image: " + e.getMessage());
		}
	}

	private void confirmModuleUpdate() {
		Device device = mDevice;
		byte[] image = mImage;
		if (device == null || image == null) {
			return;
		}
		mWorker.execute(() -> {
			String blocked = device.moduleUpdateBlocked();
			runOnUiThread(() -> {
				if (blocked != null) {
					mModuleText.setText("Cannot update: " + blocked);
					return;
				}
				new android.app.AlertDialog.Builder(this).setTitle("Update the Bluetooth module?")
						.setMessage("Update " + device.name + "'s Bluetooth module with " + mImageName + " (" + image.length
								+ " bytes)? The module restarts afterwards, which ends the session: connect again to read its version.")
						.setPositiveButton("Update", (d, w) -> command(x -> x.updateModule(image)))
						.setNegativeButton("Cancel", null).show();
			});
		});
	}

	/** Offers a file just saved to share, on the main thread. */
	private void shareLater(java.io.File file) {
		runOnUiThread(() -> startActivity(SharedFiles.share(this, file)));
	}

	/** The factory test's report, its PASS, FAIL and WARNING lines picked out. */
	private static CharSequence markedReport(String report) {
		android.text.SpannableStringBuilder s = new android.text.SpannableStringBuilder();
		for (String line : report.split("\n", -1)) {
			int start = s.length();
			s.append(line).append('\n');
			int colour = Text.reportMark(line);
			if (colour != 0) {
				s.setSpan(new android.text.style.ForegroundColorSpan(colour), start, s.length(), 0);
			}
		}
		return s;
	}

	/** The plot's panels for the channels the stream has: the menu, each panel's columns, names and units. */
	private void makePanels(List<Channel> channels) {
		// Each panel's calibrated channels, in the library's order; the panels in CAPTURE.md's.
		List<List<Integer>> byPanel = new ArrayList<List<Integer>>();
		for (int p = 0; p < Panels.ALL.length; p++) {
			byPanel.add(new ArrayList<Integer>());
		}
		int time = -1;
		for (int i = 0; i < channels.size(); i++) {
			Channel c = channels.get(i);
			if (c.format == Channel.Format.RAW) {
				continue;
			}
			if (time < 0 && c.name.equals("Timestamp")) {
				time = i;
			}
			String panel = Panels.of(c.name);
			if (panel != null) {
				byPanel.get(Arrays.asList(Panels.ALL).indexOf(panel)).add(i);
			}
		}
		mTimeColumn = time;
		List<String> menuItems = new ArrayList<String>();
		mPanelColumns = new ArrayList<int[]>();
		mPanelNames = new ArrayList<String[]>();
		mPanelUnits = new ArrayList<String>();
		int preferred = -1;
		for (int p = 0; p < Panels.ALL.length; p++) {
			List<Integer> members = byPanel.get(p);
			if (members.isEmpty()) {
				continue;
			}
			int[] cols = new int[members.size()];
			String[] names = new String[members.size()];
			Set<String> units = new LinkedHashSet<String>();
			for (int k = 0; k < cols.length; k++) {
				Channel c = channels.get(members.get(k));
				cols[k] = members.get(k);
				names[k] = c.name;
				units.add(c.units);
			}
			if (preferred < 0 && Panels.ALL[p].contains("accel")) {
				preferred = menuItems.size();
			}
			menuItems.add(Panels.ALL[p] + " (" + cols.length + ")");
			mPanelColumns.add(cols);
			mPanelNames.add(names);
			mPanelUnits.add(TextUtils.join(", ", units));
		}
		int chosen = Math.max(preferred, 0);
		mChannel.setAdapter(menu(menuItems.toArray(new String[0])));
		if (!menuItems.isEmpty()) {
			mChannel.setSelection(chosen);
		}
		showPanel(chosen);
	}

	/** Plots the panel the menu's item names, emptied: its channels' columns, names and units. */
	private void showPanel(int position) {
		if (position < 0 || position >= mPanelColumns.size()) {
			mPlotColumns = new int[0];
			mPlot.clear(new String[0], "");
			return;
		}
		mPlotColumns = mPanelColumns.get(position);
		mPlot.clear(mPanelNames.get(position), mPanelUnits.get(position));
	}

	// The screen

	private void showState() {
		Device device = mDevice;
		DeviceFigures f = device == null ? null : device.figures();
		boolean linked = f != null && (f.connected() || f.connecting);
		State state = f == null || f.state == null ? State.DISCONNECTED : f.state;
		mScanButton.setEnabled(!mScanning);
		// For the whole reconnect Disconnect reads Cancel, and connecting is held (alreadyConnected).
		boolean reconnecting = mReconnect != null;
		mDisconnectButton.setEnabled(linked || reconnecting);
		mDisconnectButton.setText(reconnecting ? "Cancel" : "Disconnect");
		mStartButton.setEnabled(linked && state == State.READY);
		mStopButton.setEnabled(linked && state == State.STREAMING);
		mRateButton.setEnabled(linked && state == State.READY);
		mUiViews.enable(f != null && !f.ended ? f : null);
		if (f != null && f.ended && mReleasing != device) {
			// A session that ended on its own still holds its link: closed after the command under way.
			mReleasing = device;
			mWorker.execute(device::release);
		}
		if (f == null) {
			mLinkState.setText("Not connected");
		} else {
			mLinkState.setText(f.name + ": " + (f.ended ? "ended" : state));
			mLinkInfo.setText(f.link);
		}
	}

	private final Runnable mRefresh = new Runnable() {
		private long mLastWindow;
		private long mLastFigures;

		@Override
		public void run() {
			Device device = mDevice;
			if (device != null) {
				long now = System.currentTimeMillis();
				if (now - mLastWindow >= 1000) {
					mLastWindow = now;
					device.endWindow();
				}
				List<Channel> channels = device.channels();
				if (channels != mPanelsFor) {
					mPanelsFor = channels;
					makePanels(channels);
				}
				DeviceFigures f = device.figures();
				if (f.streaming()) {
					mPlot.invalidate();
				}
				if (now - mLastFigures >= 250) {
					mLastFigures = now;
					showFigures(f);
				}
			}
			mUi.postDelayed(this, REFRESH_MS);
		}
	};

	private void showFigures(DeviceFigures f) {
		showState();
		mConfigure.refresh(mDevice, f);
		mCalibration.refresh(mDevice, f);
		mEvents.refresh(mDevice, f);
		mSdCard.refresh();
		String image = mImageLine;
		mModuleText.setText(f.updatingModule
				? "Updating: " + f.moduleSent + " of " + f.moduleTotal + " bytes taken" + (f.moduleStatus == null ? "" : ", " + f.moduleStatus)
				: f.moduleResult != null ? "The last update: " + f.moduleResult + (image == null ? "" : "\n" + image)
						: image == null ? "Choose an image: nothing is bundled" : image);
		mDeviceInfo.setText(FiguresText.figures(f));
		mDeviceMore.setText(FiguresText.chosen(f));
		mRecordingText.setText(f.recording == null ? "Not recorded yet"
				: (f.recordingNow ? "Recording " : "Recorded ") + f.recordedRows + " samples to " + new java.io.File(f.recording).getName());
		mStreamStats.setText(f.samples + " samples · " + Text.number(f.rxPerSecond, 1) + " Hz received · " + f.missing
				+ " missing");
		if (f.dataRate != null) {
			mRateResult.setText(f.dataRate + (f.dataRateMessage == null ? "" : "\n" + f.dataRateMessage)
					+ (Double.isNaN(f.dataRateSteadyKiBs) ? "" : "\nsteady from 1 s in: " + Text.number(f.dataRateSteadyKiBs, 2) + " KiB/s"));
		}
		if (f.factoryTestReport != null && f.factoryTestAtMs != mShownReportAt) {
			mShownReportAt = f.factoryTestAtMs;
			mFactoryReport.setText(markedReport(f.factoryTestReport));
		}
	}

	private ArrayAdapter<String> menu(String[] items) {
		ArrayAdapter<String> adapter = new ArrayAdapter<String>(this, android.R.layout.simple_spinner_item, items);
		adapter.setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item);
		return adapter;
	}

	/** A menu choice, without the nothing-selected case. */
	static final class Chosen implements AdapterView.OnItemSelectedListener {
		interface Choice {
			void chosen(int position);
		}

		private final Choice mChoice;

		Chosen(Choice choice) {
			mChoice = choice;
		}

		@Override
		public void onItemSelected(AdapterView<?> parent, View view, int position, long id) {
			mChoice.chosen(position);
		}

		@Override
		public void onNothingSelected(AdapterView<?> parent) {
		}
	}
}
