package com.shimmerresearch.logandstream.capture;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.Executor;
import java.util.function.Supplier;

import com.shimmerresearch.logandstream.Configuration;

import android.app.Activity;
import android.text.InputType;
import android.view.View;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.Spinner;
import android.widget.TextView;

/**
 * The configuration editor (bindings/CAPTURE.md, The configuration), a section of the screen: the
 * device's configuration through the library's {@link Configuration}, taken from what the device
 * holds, edited (each sensor on or off with the library's rules, every setting), then written, or
 * taken afresh. Nothing reaches the device until Write. On the main thread; the write runs on the
 * app's worker.
 */
final class ConfigureView {

	private final Activity mActivity;
	private final Ui mUi;
	private final Executor mWorker;
	private final Supplier<Device> mDevice;
	private final LinearLayout mBody;
	private final TextView mStatus;
	private Configuration mEdit;
	private Device mEditing;
	private int mWritesSeen;
	private String mSaid = "";

	ConfigureView(Activity activity, Ui ui, Executor worker, Supplier<Device> device, LinearLayout into) {
		mActivity = activity;
		mUi = ui;
		mWorker = worker;
		mDevice = device;
		into.addView(ui.section("Configuration"));
		into.addView(ui.row(ui.button("Edit", DeviceFigures::connected, v -> take("taken from the device")),
				ui.button("Revert", DeviceFigures::connected, v -> take("taken afresh")),
				ui.button("Write", DeviceFigures::ready, v -> write())));
		mStatus = ui.figures();
		into.addView(mStatus);
		mBody = new LinearLayout(activity);
		mBody.setOrientation(LinearLayout.VERTICAL);
		into.addView(mBody);
	}

	/** Each refresh: a configuration write ended, so the configuration is taken afresh; a device gone, the editor closes. */
	void refresh(Device device, DeviceFigures f) {
		if (mEditing == null) {
			return;
		}
		if (device != mEditing || f.ended) {
			close();
			mStatus.setText("The device is gone: edit again once one is connected");
			return;
		}
		if (f.configurationWrites != mWritesSeen) {
			mWritesSeen = f.configurationWrites;
			mSaid = f.configurationResult == null ? "" : "Written: " + f.configurationResult;
			take("taken afresh after the write");
		}
	}

	private void take(String why) {
		Device device = mDevice.get();
		close();
		if (device == null) {
			return;
		}
		mEdit = device.editConfiguration();
		if (mEdit == null) {
			mStatus.setText("No configuration yet: the handshake reads it");
			return;
		}
		mEditing = device;
		mWritesSeen = device.figures().configurationWrites;
		show("The configuration, " + why);
	}

	private void close() {
		if (mEdit != null) {
			mEdit.close();
			mEdit = null;
		}
		mEditing = null;
		mBody.removeAllViews();
	}

	private void write() {
		Device device = mEditing;
		if (device == null || mEdit == null) {
			mStatus.setText("Edit the configuration first");
			return;
		}
		byte[] bytes = mEdit.getBytes();
		mStatus.setText("Writing: the ExG registers first if they changed, then the configuration…");
		mWorker.execute(() -> {
			boolean ok = device.writeConfiguration(bytes);
			String result = device.figures().configurationResult;
			mActivity.runOnUiThread(() -> {
				mSaid = (ok ? "Written: " : "Not written: ") + result;
				mStatus.setText(mSaid);
			});
		});
	}

	/** Lists the sensors, the settings, the problems and the bytes changed, as the configuration stands. */
	private void show(String heading) {
		mBody.removeAllViews();
		Configuration c = mEdit;
		Device device = mEditing;
		if (c == null || device == null) {
			return;
		}
		int changed = Text.changedBytes(c.getBytes(), device.deviceConfiguration());
		List<String> problems = c.getProblems();
		mStatus.setText(heading + (mSaid.isEmpty() ? "" : "\n" + mSaid) + "\nChanges " + changed + " byte(s) of the device's"
				+ "\nProblems: " + (problems.isEmpty() ? "none" : String.join("; ", problems)));
		mBody.addView(mUi.label("Sensors"));
		for (String key : c.getSensors()) {
			CheckBox box = new CheckBox(mActivity);
			box.setText(Text.sensorName(key));
			box.setChecked(c.isSensorEnabled(key));
			box.setOnCheckedChangeListener((v, on) -> change(() -> {
				List<String> notes = c.setSensorEnabled(key, on);
				return Text.sensorName(key) + (on ? " on" : " off") + (notes.isEmpty() ? "" : ": " + String.join("; ", notes));
			}));
			mBody.addView(box);
		}
		mBody.addView(mUi.label("Settings"));
		for (Configuration.Setting s : c.getSettings()) {
			mBody.addView(setting(c, s));
		}
	}

	/** One setting: a choice of its options, a number or text; a read-only one shown with why. */
	private View setting(Configuration c, Configuration.Setting s) {
		String label = Text.plainLabel(s.label);
		if (s.readOnly != null) {
			TextView t = mUi.figures();
			t.setText(label + ": " + (s.isText ? c.getText(s.key) : value(s, c.get(s.key))) + " (read-only: " + s.readOnly + ")");
			return t;
		}
		if (!s.options.isEmpty()) {
			long now = c.get(s.key);
			List<String> labels = new ArrayList<String>();
			List<Long> values = new ArrayList<Long>();
			int at = -1;
			for (Configuration.SettingOption o : s.options) {
				if (o.value == now) {
					at = labels.size();
				}
				labels.add(o.label);
				values.add(o.value);
			}
			if (at < 0) {
				// A value that is not among the options is shown as itself.
				at = labels.size();
				labels.add(Long.toString(now));
				values.add(now);
			}
			Spinner menu = mUi.menu(labels.toArray(new String[0]));
			menu.setSelection(at, false);
			menu.setOnItemSelectedListener(new CaptureActivity.Chosen(position -> {
				long value = values.get(position);
				if (value != c.get(s.key)) {
					change(() -> {
						c.set(s.key, value);
						return label + " set to " + labels.get(position);
					});
				}
			}));
			return mUi.row(mUi.label(label), menu);
		}
		EditText field = new EditText(mActivity);
		field.setText(s.isText ? c.getText(s.key) : Long.toString(c.get(s.key)));
		field.setInputType(s.isText ? InputType.TYPE_CLASS_TEXT : InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_FLAG_SIGNED);
		Button set = new Button(mActivity);
		set.setText("Set");
		set.setAllCaps(false);
		set.setOnClickListener(v -> change(() -> {
			String typed = field.getText().toString();
			if (s.isText) {
				c.setText(s.key, typed);
			} else {
				long value;
				try {
					value = Long.parseLong(typed.trim());
				} catch (NumberFormatException e) {
					throw new IllegalArgumentException("\"" + typed + "\" is not a whole number");
				}
				c.set(s.key, value);
			}
			return label + " set to " + typed;
		}));
		LinearLayout row = mUi.row(mUi.label(label), field);
		row.addView(set);
		return row;
	}

	private static String value(Configuration.Setting s, long value) {
		for (Configuration.SettingOption o : s.options) {
			if (o.value == value) {
				return o.label;
			}
		}
		return Long.toString(value);
	}

	/** A change: what it did, or the library's refusal, which changes nothing; then the lists again, as a change can change them. */
	private void change(Supplier<String> edit) {
		try {
			mSaid = edit.get();
		} catch (IllegalArgumentException refused) {
			mSaid = "Refused: " + refused.getMessage();
		}
		mBody.post(() -> show("The configuration, as edited"));
	}
}
