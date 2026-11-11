package com.shimmerresearch.logandstream.capture;

import java.text.SimpleDateFormat;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Date;
import java.util.HashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

import com.shimmerresearch.logandstream.Channel;
import com.shimmerresearch.logandstream.Event;
import com.shimmerresearch.logandstream.LogAndStreamProtocol.State;
import com.shimmerresearch.logandstream.LogAndStreamSession;
import com.shimmerresearch.logandstream.ShimmerNames;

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
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelUuid;
import android.os.SystemClock;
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
 * LogAndStream Capture: one Shimmer3 or Shimmer3R over Android's own Bluetooth, through the
 * shimmer-logandstream library. Scan, connect, stream with a live plot, and run the firmware's
 * data-rate test.
 * <p>
 * The library runs the protocol; this app moves bytes ({@link GattLink}) and shows what the
 * session reports. The session's events arrive on its event thread, so whatever touches a view
 * goes through {@link #runOnUiThread}. Opening and closing the link block, so they run on
 * {@link #mWorker}.
 */
@SuppressLint("MissingPermission") // the Bluetooth permissions are granted before the first scan
public final class CaptureActivity extends Activity implements LogAndStreamSession.Listener, GattLink.Listener {

	private static final String TAG = "LogAndStreamCapture";
	private static final long SCAN_MS = 15000;
	private static final int RATE_TEST_MS = 5000;
	private static final long REFRESH_MS = 40;
	private static final int LOG_LINES = 200;
	private static final String[] PRIORITY_NAMES = { "high", "balanced", "low power" };
	private static final int[] PRIORITIES = { BluetoothGatt.CONNECTION_PRIORITY_HIGH,
			BluetoothGatt.CONNECTION_PRIORITY_BALANCED, BluetoothGatt.CONNECTION_PRIORITY_LOW_POWER };

	private final Handler mUi = new Handler(Looper.getMainLooper());
	private final ExecutorService mWorker = Executors.newSingleThreadExecutor();
	private final Map<String, TextView> mFound = new HashMap<String, TextView>();
	private final ArrayDeque<String> mLogLines = new ArrayDeque<String>();
	private BluetoothAdapter mAdapter;
	private boolean mScanning;

	private volatile GattLink mLink;
	private volatile LogAndStreamSession mSession;
	private volatile String mDeviceName;
	private volatile State mState = State.DISCONNECTED;

	// The stream, counted on the session's event thread.
	private final Object mStats = new Object();
	private long mSamples;
	private long mMissing;
	private long mFirstSampleMs;
	private long mLastSampleMs;
	private long mLastTimestamp = -1;
	private volatile int mTimestampColumn = -1;
	private volatile long mTicksPerPacket;
	/**
	 * The columns the plot shows, and for each of the panel menu's items, its channels' columns,
	 * names and units (bindings/CAPTURE.md's panels).
	 */
	private volatile int[] mPlotColumns = new int[0];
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
	private TextView mStreamStats;
	private TextView mRateResult;
	private TextView mLog;
	private LinearLayout mDeviceList;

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
		mStreamStats = findViewById(R.id.stream_stats);
		mRateResult = findViewById(R.id.rate_result);
		mLog = findViewById(R.id.log);
		mDeviceList = findViewById(R.id.device_list);

		mAdapter = ((BluetoothManager) getSystemService(BLUETOOTH_SERVICE)).getAdapter();
		mPriority.setAdapter(menu(PRIORITY_NAMES));
		mChannel.setAdapter(menu(new String[0]));

		mScanButton.setOnClickListener(v -> scan());
		mDisconnectButton.setOnClickListener(v -> mWorker.execute(this::closeLink));
		mStartButton.setOnClickListener(v -> startStreaming());
		mStopButton.setOnClickListener(v -> {
			LogAndStreamSession session = mSession;
			if (session != null) {
				session.stopStreaming();
			}
		});
		mRateButton.setOnClickListener(v -> startRateTest());
		mPriority.setOnItemSelectedListener(new Chosen(position -> {
			GattLink link = mLink;
			if (link != null) {
				link.setPriority(PRIORITIES[position]);
				log("Asked for " + PRIORITY_NAMES[position] + " priority");
			}
		}));
		mPhy2m.setOnCheckedChangeListener((v, checked) -> {
			GattLink link = mLink;
			if (link != null) {
				link.setPhy2m(checked);
				log("Asked for the " + (checked ? "2M" : "1M") + " PHY");
			}
		});
		mChannel.setOnItemSelectedListener(new Chosen(this::showPanel));
		showState(State.DISCONNECTED);
		mUi.post(mRefresh);
		log("Ready: scan for a Shimmer3 or Shimmer3R");
	}

	@Override
	protected void onDestroy() {
		mUi.removeCallbacksAndMessages(null);
		stopScan();
		mWorker.execute(this::closeLink);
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
			log("Bluetooth is off: turn it on, then scan again");
			return;
		}
		BluetoothLeScanner scanner = mAdapter.getBluetoothLeScanner();
		mFound.clear();
		mDeviceList.removeAllViews();
		scanner.startScan(null, new ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY).build(),
				mScanCallback);
		mScanning = true;
		mScanButton.setText("Scanning…");
		mScanButton.setEnabled(false);
		mUi.postDelayed(this::stopScan, SCAN_MS);
		log("Scanning for " + SCAN_MS / 1000 + " s" + (Build.VERSION.SDK_INT < 31 ? " (needs location on)" : ""));
	}

	@Override
	public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] results) {
		for (int result : results) {
			if (result != PackageManager.PERMISSION_GRANTED) {
				log("Without the Bluetooth permissions the app cannot scan");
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
			showState(mState);
		}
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
				row = new TextView(CaptureActivity.this);
				row.setTextSize(16);
				row.setPadding(8, 24, 8, 24);
				String chosen = name;
				row.setOnClickListener(v -> connect(device, chosen));
				mFound.put(device.getAddress(), row);
				mDeviceList.addView(row);
			}
			row.setText(name + "    " + result.getRssi() + " dBm    connect ›");
		}

		@Override
		public void onScanFailed(int errorCode) {
			log("Scan failed, error " + errorCode);
			stopScan();
		}
	};

	// The link

	private void connect(BluetoothDevice device, String name) {
		stopScan();
		mFound.clear();
		mDeviceList.removeAllViews();
		mDeviceName = name;
		int priority = PRIORITIES[mPriority.getSelectedItemPosition()];
		boolean phy2m = mPhy2m.isChecked();
		mLinkState.setText("Connecting to " + name + "…");
		mScanButton.setEnabled(false);
		mDeviceInfo.setText("–");
		mRateResult.setText("");
		mStreamStats.setText("");
		log("Connecting to " + name + " (" + device.getAddress() + ")");
		mWorker.execute(() -> {
			GattLink link = new GattLink(this);
			mLink = link;
			try {
				link.open(this, device, name, priority, phy2m);
				LogAndStreamSession session = new LogAndStreamSession(link, this);
				mSession = session;
				link.attach(session);
				session.connect();
			} catch (Exception e) {
				log("Could not connect to " + name + ": " + e.getMessage());
				closeLink();
			}
		});
	}

	/** On the worker. Stops a stream first, so the device is not left streaming. */
	private void closeLink() {
		LogAndStreamSession session = mSession;
		GattLink link = mLink;
		if (session != null && session.getState() == State.STREAMING) {
			session.stopStreaming();
			for (int i = 0; i < 20 && session.getState() != State.READY; i++) {
				SystemClock.sleep(100);
			}
		}
		mSession = null;
		mLink = null;
		if (session != null) {
			session.close();
		}
		if (link != null) {
			link.close();
			log("Disconnected");
		}
		runOnUiThread(() -> {
			mLinkInfo.setText("");
			showState(State.DISCONNECTED);
		});
	}

	@Override
	public void onLinkChanged(GattLink link) {
		String text = link.describe();
		runOnUiThread(() -> mLinkInfo.setText(text));
	}

	// The session's events, on its event thread

	@Override
	public void onEvent(Event e) {
		switch (e.type) {
		case STATE_CHANGED:
			mState = e.state;
			runOnUiThread(() -> showState(e.state));
			break;
		case INITIALISED:
			initialised(e.message);
			break;
		case SAMPLE:
			sample(e.values);
			break;
		case DATA_RATE_PROGRESS:
			String soFar = "So far: " + e.dataRate;
			runOnUiThread(() -> mRateResult.setText(soFar));
			break;
		case DATA_RATE_RESULT:
			GattLink link = mLink;
			String result = e.message + (link != null ? "\n" + link.describe() : "");
			runOnUiThread(() -> mRateResult.setText(result));
			log("Data-rate test: " + e.message);
			break;
		case LINK_LOST:
			log("Link lost: " + e.message);
			mWorker.execute(this::closeLink);
			break;
		case ERROR:
			log("Error: " + e.message);
			break;
		case DISCARDED:
			log("Discarded: " + e.message);
			break;
		default:
			break;
		}
	}

	private void initialised(String description) {
		LogAndStreamSession session = mSession;
		if (session == null) {
			return;
		}
		List<Channel> channels = session.getChannels();
		int timestamp = -1;
		// Each panel's calibrated channels, in the library's order; the panels in CAPTURE.md's.
		List<List<Integer>> byPanel = new ArrayList<List<Integer>>();
		for (int p = 0; p < Panels.ALL.length; p++) {
			byPanel.add(new ArrayList<Integer>());
		}
		for (int i = 0; i < channels.size(); i++) {
			Channel c = channels.get(i);
			if (c.format == Channel.Format.RAW) {
				if (c.name.equals("Timestamp")) {
					timestamp = i;
				}
				continue;
			}
			String panel = Panels.of(c.name);
			if (panel != null) {
				byPanel.get(Arrays.asList(Panels.ALL).indexOf(panel)).add(i);
			}
		}
		List<String> menuItems = new ArrayList<String>();
		List<int[]> panelColumns = new ArrayList<int[]>();
		List<String[]> panelNames = new ArrayList<String[]>();
		List<String> panelUnits = new ArrayList<String>();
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
			String unit = String.join(", ", units);
			if (preferred < 0 && Panels.ALL[p].contains("accel")) {
				preferred = menuItems.size();
			}
			menuItems.add(Panels.ALL[p] + " (" + cols.length + ")");
			panelColumns.add(cols);
			panelNames.add(names);
			panelUnits.add(unit);
		}
		mTimestampColumn = timestamp;
		mTicksPerPacket = Math.round(32768 / session.getSamplingRate());
		int chosen = Math.max(preferred, 0);
		runOnUiThread(() -> {
			mPanelColumns = panelColumns;
			mPanelNames = panelNames;
			mPanelUnits = panelUnits;
			mChannel.setAdapter(menu(menuItems.toArray(new String[0])));
			if (!menuItems.isEmpty()) {
				mChannel.setSelection(chosen);
				showPanel(chosen);
			}
			mDeviceInfo.setText(description);
			mLinkState.setText("Connected to " + mDeviceName);
		});
		log("Initialised: " + description + "; " + channels.size() + " columns");
	}

	private void sample(double[] values) {
		synchronized (mStats) {
			long now = SystemClock.elapsedRealtime();
			if (mSamples == 0) {
				mFirstSampleMs = now;
			}
			mLastSampleMs = now;
			mSamples++;
			int ts = mTimestampColumn;
			if (ts >= 0 && mTicksPerPacket > 0) {
				long timestamp = (long) values[ts];
				if (mLastTimestamp >= 0) {
					long step = (timestamp - mLastTimestamp) & 0xFFFFFF;
					if (step > mTicksPerPacket) {
						mMissing += step / mTicksPerPacket - 1;
					}
				}
				mLastTimestamp = timestamp;
			}
		}
		int[] columns = mPlotColumns;
		if (columns.length > 0) {
			double[] sample = new double[columns.length];
			for (int k = 0; k < columns.length; k++) {
				sample[k] = columns[k] < values.length ? values[columns[k]] : 0;
			}
			mPlot.add(sample);
		}
	}

	// Commands

	private void startStreaming() {
		LogAndStreamSession session = mSession;
		if (session == null) {
			return;
		}
		synchronized (mStats) {
			mSamples = 0;
			mMissing = 0;
			mLastTimestamp = -1;
		}
		showPanel(mChannel.getSelectedItemPosition());
		session.startStreaming();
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

	private void startRateTest() {
		LogAndStreamSession session = mSession;
		if (session != null) {
			mRateResult.setText("Measuring…");
			session.startDataRateTest(RATE_TEST_MS);
		}
	}

	// The screen

	private void showState(State state) {
		boolean linked = mLink != null;
		mScanButton.setEnabled(!linked && !mScanning);
		mDisconnectButton.setEnabled(linked);
		mStartButton.setEnabled(state == State.READY);
		mStopButton.setEnabled(state == State.STREAMING);
		mRateButton.setEnabled(state == State.READY);
		if (!linked) {
			mLinkState.setText("Not connected");
		} else if (mDeviceName != null) {
			mLinkState.setText(mDeviceName + ": " + state);
		}
	}

	private final Runnable mRefresh = new Runnable() {
		@Override
		public void run() {
			if (mState == State.STREAMING || mState == State.STOPPING) {
				long samples;
				long missing;
				long spanMs;
				synchronized (mStats) {
					samples = mSamples;
					missing = mMissing;
					spanMs = mLastSampleMs - mFirstSampleMs;
				}
				double rate = samples > 1 && spanMs > 0 ? (samples - 1) * 1000.0 / spanMs : 0;
				mStreamStats.setText(String.format(Locale.ROOT, "%d samples · %.1f Hz received · %d missing", samples,
						rate, missing));
				mPlot.invalidate();
			}
			mUi.postDelayed(this, REFRESH_MS);
		}
	};

	private ArrayAdapter<String> menu(String[] items) {
		ArrayAdapter<String> adapter = new ArrayAdapter<String>(this, android.R.layout.simple_spinner_item, items);
		adapter.setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item);
		return adapter;
	}

	/** Any thread. */
	private void log(String line) {
		Log.i(TAG, line);
		String stamped = new SimpleDateFormat("HH:mm:ss", Locale.ROOT).format(new Date()) + "  " + line;
		runOnUiThread(() -> {
			mLogLines.addFirst(stamped);
			while (mLogLines.size() > LOG_LINES) {
				mLogLines.removeLast();
			}
			mLog.setText(TextUtils.join("\n", mLogLines));
		});
	}

	/** A menu choice, without the nothing-selected case. */
	private static final class Chosen implements AdapterView.OnItemSelectedListener {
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
