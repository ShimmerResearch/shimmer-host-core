package com.shimmerresearch.hostcore.capture;

import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Date;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.Executor;
import java.util.function.Supplier;

import com.shimmerresearch.hostcore.logandstream.Calibration;
import com.shimmerresearch.hostcore.logandstream.Configuration;

import android.app.Activity;
import android.text.InputType;
import android.widget.EditText;
import android.widget.GridLayout;
import android.widget.LinearLayout;
import android.widget.Spinner;
import android.widget.TextView;

/**
 * The calibration view (bindings/CAPTURE.md, Calibration), a section of the screen: each inertial
 * sensor's calibration at each range, as the library read them, chosen by sensor and range (the
 * range in use marked and chosen first), shown and edited (the offset and sensitivity per axis, the
 * alignment row by row), then written; the defaults put in to write; Revert the calibration in
 * force. The library's warning, where it gives one (a Shimmer3's low-noise accelerometer still on the
 * pre-2025 default), shown above, the values left as stored. On the main thread; the write runs on the app's worker.
 */
final class CalibrationView {

	private static final String[] AXES = { "x", "y", "z" };

	private final Activity mActivity;
	private final Ui mUi;
	private final Executor mWorker;
	private final Supplier<Device> mDevice;
	private final Spinner mSensor;
	private final Spinner mRange;
	private final TextView mStatus;
	/** The library's calibration warnings (calibrationWarnings), shown while there are any. */
	private final TextView mWarning;
	private final EditText[] mFields = new EditText[15];
	private final Map<String, List<Calibration>> mBySensor = new LinkedHashMap<String, List<Calibration>>();
	private List<String> mSensors = new ArrayList<String>();
	private Calibration mShown;
	private int mWritesSeen = -1;
	private Device mFor;
	/** The last write's result, kept under what is shown. */
	private String mResult;

	CalibrationView(Activity activity, Ui ui, Executor worker, Supplier<Device> device, LinearLayout into) {
		mActivity = activity;
		mUi = ui;
		mWorker = worker;
		mDevice = device;
		into.addView(ui.section("Calibration"));
		mWarning = ui.label("");
		mWarning.setTextColor(0xFFB05A00);
		mWarning.setVisibility(android.view.View.GONE);
		into.addView(mWarning);
		mSensor = ui.menu(new String[0]);
		mRange = ui.menu(new String[0]);
		into.addView(ui.row(mSensor, mRange));
		mSensor.setOnItemSelectedListener(new CaptureActivity.Chosen(p -> chooseSensor(p, true)));
		mRange.setOnItemSelectedListener(new CaptureActivity.Chosen(p -> show()));
		GridLayout grid = new GridLayout(activity);
		grid.setColumnCount(4);
		String[] rows = { "Offset", "Sensitivity", "Alignment x", "Alignment y", "Alignment z" };
		for (int r = 0; r < rows.length; r++) {
			grid.addView(ui.label(rows[r]));
			for (int a = 0; a < 3; a++) {
				EditText field = new EditText(activity);
				field.setInputType(InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_FLAG_DECIMAL | InputType.TYPE_NUMBER_FLAG_SIGNED);
				field.setHint(AXES[a]);
				field.setTextSize(13);
				field.setMinEms(4);
				mFields[r * 3 + a] = field;
				grid.addView(field);
			}
		}
		into.addView(grid);
		into.addView(ui.row(ui.button("Write", DeviceFigures::ready, v -> write()),
				ui.button("Put the defaults in", DeviceFigures::connected, v -> fill(mShown == null ? null : mShown.defaults)),
				ui.button("Revert", DeviceFigures::connected, v -> show())));
		mStatus = ui.figures();
		mStatus.setText("The device rebuilds its calibrations from its configuration when one is written: write a "
				+ "calibration after a configuration, not before.");
		into.addView(mStatus);
	}

	/** Each refresh: the calibrations listed afresh for a new device, and after every configuration or calibration write. */
	void refresh(Device device, DeviceFigures f) {
		List<String> warnings = device != null && f.connected() ? f.calibrationWarnings : java.util.Collections.<String>emptyList();
		mWarning.setVisibility(warnings.isEmpty() ? android.view.View.GONE : android.view.View.VISIBLE);
		mWarning.setText(android.text.TextUtils.join("\n", warnings));
		if (device == null || !f.connected()) {
			return;
		}
		if (device == mFor && f.configurationWrites == mWritesSeen) {
			return;
		}
		boolean same = device == mFor;
		mFor = device;
		mWritesSeen = f.configurationWrites;
		List<Calibration> all = device.calibrations();
		if (all.isEmpty()) {
			return;
		}
		mBySensor.clear();
		for (Calibration c : all) {
			List<Calibration> ranges = mBySensor.get(c.sensor);
			if (ranges == null) {
				ranges = new ArrayList<Calibration>();
				mBySensor.put(c.sensor, ranges);
			}
			ranges.add(c);
		}
		String was = mShown == null ? null : mShown.sensor;
		int wasRange = mShown == null ? -1 : mShown.range;
		mSensors = new ArrayList<String>(mBySensor.keySet());
		String[] names = new String[mSensors.size()];
		for (int i = 0; i < names.length; i++) {
			names[i] = Text.sensorName(mSensors.get(i));
		}
		mSensor.setAdapter(mUi.adapter(names));
		int at = same && was != null ? Math.max(0, mSensors.indexOf(was)) : 0;
		mSensor.setSelection(at, false);
		chooseSensor(at, !same);
		if (same && wasRange >= 0) {
			List<Calibration> ranges = mBySensor.get(mSensors.get(at));
			for (int i = 0; i < ranges.size(); i++) {
				if (ranges.get(i).range == wasRange) {
					mRange.setSelection(i, false);
				}
			}
			show();
		}
	}

	/** The sensor's ranges, the range in use marked, and chosen first unless {@code inUseFirst} is false. */
	private void chooseSensor(int position, boolean inUseFirst) {
		if (position < 0 || position >= mSensors.size()) {
			return;
		}
		String sensor = mSensors.get(position);
		List<Calibration> ranges = mBySensor.get(sensor);
		long inUse = rangeInUse(sensor);
		String[] labels = new String[ranges.size()];
		int chosen = 0;
		for (int i = 0; i < labels.length; i++) {
			boolean used = ranges.get(i).range == inUse;
			labels[i] = ranges.get(i).rangeLabel + (used ? " (in use)" : "");
			if (used) {
				chosen = i;
			}
		}
		mRange.setAdapter(mUi.adapter(labels));
		mRange.setSelection(inUseFirst ? chosen : Math.min(mRange.getSelectedItemPosition(), labels.length - 1), false);
		show();
	}

	/** The range the configuration has in use for a sensor, by its range setting; -1 if not known. */
	private long rangeInUse(String sensor) {
		String setting = Text.RANGE_SETTINGS.get(sensor);
		Device device = mFor;
		if (setting == null || device == null) {
			return -1;
		}
		try (Configuration c = device.editConfiguration()) {
			return c == null ? -1 : c.get(setting);
		} catch (IllegalArgumentException none) {
			return -1;
		}
	}

	/** The calibration chosen, in force, and where it came from. */
	private void show() {
		int s = mSensor.getSelectedItemPosition();
		int r = mRange.getSelectedItemPosition();
		if (s < 0 || s >= mSensors.size()) {
			return;
		}
		List<Calibration> ranges = mBySensor.get(mSensors.get(s));
		if (r < 0 || r >= ranges.size()) {
			return;
		}
		mShown = ranges.get(r);
		fill(mShown.inForce);
		String whence = mShown.own ? "the device's own, from " + Text.calibrationSource(mShown.source)
				+ (mShown.calibratedAtMs > 0
						? ", calibrated " + new SimpleDateFormat("yyyy-MM-dd HH:mm", Locale.ROOT).format(new Date((long) mShown.calibratedAtMs))
						: "")
				: "the defaults: the device was never calibrated at this range";
		mStatus.setText(Text.sensorName(mShown.sensor) + ", " + mShown.rangeLabel + ": " + whence
				+ (mResult == null ? "" : System.lineSeparator() + mResult));
	}

	private void fill(double[] values) {
		if (values == null) {
			return;
		}
		for (int i = 0; i < 15; i++) {
			mFields[i].setText(CsvFiles.number(values[i]));
		}
	}

	private void write() {
		Calibration c = mShown;
		Device device = mFor;
		if (c == null || device == null) {
			return;
		}
		CalibrationEdit edit = new CalibrationEdit(c.inForce);
		for (int i = 0; i < 15; i++) {
			String problem = edit.set(i, mFields[i].getText().toString());
			if (problem != null) {
				mStatus.setText("Not written: " + problem);
				return;
			}
		}
		mStatus.setText("Writing the calibration (rounded to what the device stores)…");
		mWorker.execute(() -> {
			boolean ok = device.writeCalibration(c, edit.offset, edit.sensitivity, edit.alignment);
			String result = device.figures().configurationResult;
			mActivity.runOnUiThread(() -> {
				mResult = (ok ? "Written: " : "Not written: ") + result;
				mStatus.setText(mResult);
			});
		});
	}
}
