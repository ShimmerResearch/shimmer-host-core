package com.shimmerresearch.hostcore.capture;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.Executor;
import java.util.function.Supplier;

import com.shimmerresearch.hostcore.Setting;
import com.shimmerresearch.hostcore.SettingOption;
import com.shimmerresearch.hostcore.logandstream.Configuration;

import android.app.Activity;
import android.text.InputType;
import android.view.View;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.RadioButton;
import android.widget.RadioGroup;
import android.widget.Spinner;
import android.widget.TextView;

/**
 * The configuration editor (bindings/CAPTURE.md, The configuration), a section of the screen: the
 * device's configuration through the library's {@link Configuration}, taken from what the device
 * holds, edited (each sensor on or off with the library's rules, every setting), then written, or
 * taken afresh. Nothing reaches the device until Write. On the main thread; Write runs on the
 * app's worker: the firmware's own checks made on the edit, the question asked first where its
 * Audio Recording keeps raw audio and the device's does not already, then the write. The edit is
 * the worker's alone meanwhile: the editor shows nothing to change until it ends.
 * <p>
 * On an ExG board the ExG card (bindings/CAPTURE.md, "The ExG card") shows the ExG sensors as modes,
 * and the ExG settings, which the sensors and the settings list leave to it ({@link ExgCard}). The
 * sensors the board does not carry are shown held with the library's reason, the settings it holds
 * back with why, and each enabled sensor's rate against the sampling rate ({@link FormRows}).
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
	private int mProbesSeen;
	/** Write is under way: the worker has the edit, and nothing else touches it. */
	private boolean mWriting;
	private String mSaid = "";
	/** The file the edit was loaded from, which Write asks about first; null for an edit of the device's own. */
	private String mLoaded;
	/** Whether the ExG card's Advanced part is open: folded by default, and kept as the editor is listed afresh. */
	private boolean mExgAdvanced;

	ConfigureView(Activity activity, Ui ui, Executor worker, Supplier<Device> device, LinearLayout into) {
		mActivity = activity;
		mUi = ui;
		mWorker = worker;
		mDevice = device;
		into.addView(ui.section("Configuration"));
		into.addView(ui.row(ui.button("Edit", DeviceFigures::connected, v -> take("taken from the device")),
				ui.button("Revert", DeviceFigures::connected, v -> take("taken afresh")),
				ui.button("Write", DeviceFigures::ready, v -> write())));
		into.addView(ui.row(ui.button("Read from device", DeviceFigures::ready, v -> read()),
				ui.button("Save .bin", DeviceFigures::connected, v -> saveImage()),
				ui.button("Load .bin", DeviceFigures::ready, v -> loadImage())));
		mStatus = ui.figures();
		into.addView(mStatus);
		mBody = new LinearLayout(activity);
		mBody.setOrientation(LinearLayout.VERTICAL);
		into.addView(mBody);
	}

	/**
	 * Each refresh: a configuration write ended, or the firmware said whether it has the event
	 * markers and audio recording (which decide the settings it has), so the configuration is taken
	 * afresh; a device gone, the editor closes.
	 */
	void refresh(Device device, DeviceFigures f) {
		if (mEditing == null || mWriting) {
			return;
		}
		if (device != mEditing || f.ended) {
			close();
			mStatus.setText("The device is gone: edit again once one is connected");
			return;
		}
		if (f.configurationWrites != mWritesSeen) {
			mWritesSeen = f.configurationWrites;
			mSaid = (f.configurationResult == null ? "" : "Written: " + f.configurationResult)
					+ (f.configurationImage == null ? "" : "\n" + f.configurationImage);
			take("taken afresh after the write");
		} else if (f.probes != mProbesSeen) {
			mSaid = "";
			take("taken afresh: the device said whether it has the event markers and audio recording");
		}
	}

	private void take(String why) {
		if (mWriting) {
			return;
		}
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
		DeviceFigures f = device.figures();
		mWritesSeen = f.configurationWrites;
		mProbesSeen = f.probes;
		show("The configuration, " + why);
	}

	private void close() {
		if (mEdit != null) {
			mEdit.close();
			mEdit = null;
		}
		mEditing = null;
		mLoaded = null;
		mBody.removeAllViews();
	}

	/** Save .bin: the edit's bytes, as they stand, to a file where recordings go, then offered to share. */
	private void saveImage() {
		Device device = mEditing;
		Configuration edit = mEdit;
		if (device == null || edit == null || mWriting) {
			mStatus.setText("Edit the configuration first");
			return;
		}
		try {
			java.io.File file = device.saveConfigurationImage(SharedFiles.folder(mActivity), edit.getBytes());
			mSaid = "Saved as " + file.getName();
			show("The configuration, as edited");
			mActivity.startActivity(SharedFiles.share(mActivity, file));
		} catch (java.io.IOException e) {
			mSaid = "Not saved: " + e.getMessage();
			device.note(LogEntry.Level.ERROR, "the configuration image was not saved: " + e.getMessage());
			show("The configuration, as edited");
		}
	}

	/** Load .bin: a file picked with the system's file picker; {@link #loaded} takes it. */
	private void loadImage() {
		if (mEdit == null || mWriting) {
			mStatus.setText("Edit the configuration first");
			return;
		}
		android.content.Intent pick = new android.content.Intent(android.content.Intent.ACTION_OPEN_DOCUMENT)
				.addCategory(android.content.Intent.CATEGORY_OPENABLE).setType("*/*");
		mActivity.startActivityForResult(pick, CaptureActivity.LOAD_CONFIGURATION_IMAGE);
	}

	/**
	 * Load .bin, once a file is picked: its bytes in place of the edit. A file of another length than
	 * this sensor's configuration is refused and changes nothing. Nothing is written until Write,
	 * which asks first.
	 */
	void loaded(android.net.Uri uri) {
		Device device = mEditing;
		if (device == null || mEdit == null || mWriting) {
			return;
		}
		String last = uri.getLastPathSegment();
		String name = last == null ? "file" : last.substring(last.lastIndexOf('/') + 1);
		byte[] bytes;
		try (java.io.InputStream in = mActivity.getContentResolver().openInputStream(uri)) {
			if (in == null) {
				throw new java.io.IOException("it cannot be opened");
			}
			java.io.ByteArrayOutputStream read = new java.io.ByteArrayOutputStream();
			byte[] buffer = new byte[64 * 1024];
			for (int n = in.read(buffer); n >= 0; n = in.read(buffer)) {
				read.write(buffer, 0, n);
			}
			bytes = read.toByteArray();
		} catch (java.io.IOException e) {
			mSaid = "Not loaded: " + name + ": " + e.getMessage();
			show("The configuration, as edited");
			return;
		}
		try {
			Configuration next = device.loadConfigurationImage(name, bytes);
			mEdit.close();
			mEdit = next;
			mLoaded = name;
			mSaid = "Loaded from " + name + ": nothing is written until Write";
			show("The configuration, as loaded");
		} catch (IllegalArgumentException refused) {
			mSaid = "Not loaded: " + refused.getMessage();
			show("The configuration, as edited");
		}
	}

	/**
	 * Write (bindings/CAPTURE.md, The configuration), on the worker: the firmware's own checks made
	 * on the edit, and how many bytes they changed shown; where the edit keeps raw audio and the
	 * device's configuration does not already, the question asked first, as the module's update asks,
	 * and nothing written on a no; then the ExG registers if they changed, and the configuration.
	 */
	private void write() {
		write(false);
	}

	/** Write; {@code asked}, the question about a loaded image has been answered yes. */
	private void write(boolean asked) {
		Device device = mEditing;
		Configuration edit = mEdit;
		if (device == null || edit == null) {
			mStatus.setText("Edit the configuration first");
			return;
		}
		if (mWriting) {
			return;
		}
		String from = mLoaded;
		if (from != null && !asked) {
			// A loaded image reaches the device only by a Write that was asked about.
			int differ = Text.changedBytes(edit.getBytes(), device.deviceConfiguration());
			new android.app.AlertDialog.Builder(mActivity).setTitle("Write a loaded image").setMessage(ConfigImage.writeQuestion(from, differ))
					.setPositiveButton("Write", (d, w) -> {
						if (mEdit == edit) {
							write(true);
						}
					}).setNegativeButton("Do not write", (d, w) -> device.note(LogEntry.Level.INFO,
							"the image loaded from " + from + " was not written, as the answer was no"))
					.show();
			return;
		}
		mWriting = true;
		mBody.removeAllViews();
		mStatus.setText("Writing: the firmware's checks first, then the ExG registers if they changed, then the configuration…");
		mWorker.execute(() -> {
			Device.EditCheck check = device.checkEdit(edit);
			if (check != null && !check.speech) {
				written(device, check, device.writeConfiguration(check.bytes));
				return;
			}
			mActivity.runOnUiThread(() -> {
				if (check == null) {
					ended(device, "Not written: the firmware's checks could not be made");
					return;
				}
				new android.app.AlertDialog.Builder(mActivity).setTitle("Raw audio records speech").setMessage(Text.SPEECH_QUESTION)
						.setPositiveButton("Write",
								(d, w) -> mWorker.execute(() -> written(device, check, device.writeConfiguration(check.bytes))))
						.setNegativeButton("Do not write", (d, w) -> declined(device, check))
						.setOnCancelListener(d -> declined(device, check)).show();
			});
		});
	}

	/**
	 * Read from device (bindings/CAPTURE.md, The configuration): the configuration read again from the
	 * sensor, the bytes that differ from the app's copy said, and the edit taken afresh from it. With
	 * unsaved edits, which the read replaces, it asks first, and reads nothing on a no.
	 */
	private void read() {
		Device device = mDevice.get();
		if (device == null || mWriting) {
			return;
		}
		int unsaved = mEdit != null && mEditing == device ? Text.changedBytes(mEdit.getBytes(), device.deviceConfiguration()) : 0;
		String question = ConfigImage.readQuestion(unsaved);
		if (question == null) {
			readNow(device);
			return;
		}
		new android.app.AlertDialog.Builder(mActivity).setTitle("Read from device").setMessage(question)
				.setPositiveButton("Read", (d, w) -> readNow(device))
				.setNegativeButton("Keep the edits", (d, w) -> device.note(LogEntry.Level.INFO, ConfigImage.READ_CANCELLED)).show();
	}

	/** On the main thread: the read, on the worker, then the edit taken afresh with what it found. */
	private void readNow(Device device) {
		if (mWriting) {
			return;
		}
		mWriting = true;
		mBody.removeAllViews();
		mStatus.setText("Reading the configuration from the device\u2026");
		mWorker.execute(() -> {
			ConfigImage.Verdict verdict = device.readConfiguration();
			mActivity.runOnUiThread(() -> {
				mWriting = false;
				mSaid = verdict != null ? verdict.text : "Not read: " + device.figures().lastError;
				if (device.figures().ended || mDevice.get() != device) {
					close();
					mStatus.setText(mSaid + "\nThe device is gone: edit again once one is connected");
				} else {
					take("taken afresh after the read");
				}
			});
		});
	}

	/** On the main thread: the answer was no, so nothing is written. */
	private void declined(Device device, Device.EditCheck check) {
		device.speechDeclined();
		ended(device, "Not written: raw audio records speech, and the answer was no. " + corrected(check));
	}

	/** On the worker: the write ended. */
	private void written(Device device, Device.EditCheck check, boolean ok) {
		String result = device.figures().configurationResult;
		String image = device.figures().configurationImage;
		mActivity.runOnUiThread(() -> ended(device,
				(ok ? "Written: " : "Not written: ") + result + ". " + corrected(check) + (image == null ? "" : "\n" + image)));
	}

	private static String corrected(Device.EditCheck check) {
		return "The firmware's checks changed " + check.corrected + " byte(s) of the edit";
	}

	/** On the main thread: Write is over. After a write the configuration is taken afresh; otherwise the edit is shown again, as the checks left it. */
	private void ended(Device device, String said) {
		mWriting = false;
		mSaid = said;
		if (mEditing != device) {
			mStatus.setText(said);
			return;
		}
		DeviceFigures f = device.figures();
		if (f.ended) {
			close();
			mStatus.setText(said + "\nThe device is gone: edit again once one is connected");
		} else if (f.configurationWrites != mWritesSeen) {
			take("taken afresh after the write");
		} else {
			show("The configuration, as edited");
		}
	}

	/**
	 * Lists the sensors (on an ExG board the ExG card in place of its sensors), the sensors the board
	 * does not carry, the settings and those the library holds back, the rate rows, the problems and
	 * the bytes changed, as the configuration stands.
	 */
	private void show(String heading) {
		mBody.removeAllViews();
		Configuration c = mEdit;
		Device device = mEditing;
		if (c == null || device == null || mWriting) {
			return;
		}
		int changed = Text.changedBytes(c.getBytes(), device.deviceConfiguration());
		List<String> problems = c.getProblems();
		mStatus.setText(heading + (mSaid.isEmpty() ? "" : "\n" + mSaid) + "\nChanges " + changed + " byte(s) of the device's"
				+ "\nProblems: " + (problems.isEmpty() ? "none" : join("; ", problems)));
		boolean card = ExgCard.shown(c);
		mBody.addView(mUi.label("Sensors"));
		for (String key : c.getSensors()) {
			// On an ExG board the ExG card shows its sensors, as modes.
			if (card && ExgCard.isExgSensor(key)) {
				continue;
			}
			CheckBox box = new CheckBox(mActivity);
			box.setText(Text.sensorName(key));
			box.setChecked(c.isSensorEnabled(key));
			box.setOnCheckedChangeListener((v, on) -> change(() -> {
				List<String> notes = c.setSensorEnabled(key, on);
				return Text.sensorName(key) + (on ? " on" : " off") + (notes.isEmpty() ? "" : ": " + join("; ", notes));
			}));
			mBody.addView(box);
		}
		if (card) {
			exgCard(c, device);
		}
		// What the board does not carry, held with the library's reason.
		List<FormRows.Held> heldSensors = FormRows.heldSensors(c, card, Text::sensorName);
		if (!heldSensors.isEmpty()) {
			mBody.addView(mUi.label("Not on this board"));
			for (FormRows.Held h : heldSensors) {
				CheckBox box = new CheckBox(mActivity);
				box.setText(h.why == null ? h.name : h.name + " (" + h.why + ")");
				box.setEnabled(false);
				mBody.addView(box);
			}
		}
		mBody.addView(mUi.label("Settings"));
		for (Setting s : c.getSettings()) {
			// On an ExG board the ExG card shows the ExG settings.
			if (!ExgCard.onCard(card, s.key)) {
				mBody.addView(setting(c, s));
			}
		}
		// The settings the library holds back, and why: the event channel, audio and the TCXO.
		List<FormRows.Held> heldSettings = FormRows.heldSettings(c);
		if (!heldSettings.isEmpty()) {
			TextView held = mUi.figures();
			held.setText("Held back:\n" + join("\n", heldSettings));
			mBody.addView(held);
		}
		// Each enabled sensor's own rate against the sampling rate.
		List<String> rates = FormRows.rates(c, Text::sensorName);
		if (!rates.isEmpty()) {
			TextView t = mUi.figures();
			t.setText("Sensor rates:\n" + join("\n", rates));
			mBody.addView(t);
		}
	}

	/**
	 * The ExG card (bindings/CAPTURE.md, "The ExG card"): Off and the board's modes, what the chips
	 * hold, the gain and resolution, then under Advanced (folded until its header is tapped) the rest
	 * of the library's ExG settings and the two chips' register banks as hex. Every value is the
	 * edit's, so the card, the sensors and the banks agree.
	 */
	private void exgCard(Configuration c, Device device) {
		mBody.addView(mUi.label("ECG/EMG (ExG)"));
		RadioGroup modes = new RadioGroup(mActivity);
		modes.setOrientation(RadioGroup.VERTICAL);
		for (ExgCard.Choice m : ExgCard.choices(c)) {
			RadioButton radio = new RadioButton(mActivity);
			radio.setText(m.label);
			modes.addView(radio);
			radio.setChecked(m.chosen);
			radio.setOnCheckedChangeListener((v, on) -> {
				if (on && c.getExgMode() != m.at) {
					change(() -> {
						List<String> notes = c.setExgMode(m.at);
						return "ExG " + m.label + (notes.isEmpty() ? "" : ": " + join("; ", notes));
					});
				}
			});
		}
		mBody.addView(modes);
		TextView holds = mUi.figures();
		holds.setText(ExgCard.holds(c, Text::sensorName));
		mBody.addView(holds);
		for (Setting s : ExgCard.front(c)) {
			mBody.addView(setting(c, s));
		}
		TextView fold = mUi.label((mExgAdvanced ? "\u25BE " : "\u25B8 ") + "Advanced");
		LinearLayout advanced = new LinearLayout(mActivity);
		advanced.setOrientation(LinearLayout.VERTICAL);
		advanced.setVisibility(mExgAdvanced ? View.VISIBLE : View.GONE);
		fold.setOnClickListener(v -> {
			mExgAdvanced = !mExgAdvanced;
			fold.setText((mExgAdvanced ? "\u25BE " : "\u25B8 ") + "Advanced");
			advanced.setVisibility(mExgAdvanced ? View.VISIBLE : View.GONE);
		});
		for (Setting s : ExgCard.advanced(c)) {
			advanced.addView(setting(c, s));
		}
		byte[] bytes = c.getBytes();
		for (int chip = 0; chip < 2; chip++) {
			int which = chip;
			EditText bank = new EditText(mActivity);
			bank.setText(ExgCard.bankHex(bytes, chip));
			bank.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
			bank.setTypeface(android.graphics.Typeface.MONOSPACE);
			Button set = new Button(mActivity);
			set.setText("Set");
			set.setAllCaps(false);
			set.setOnClickListener(v -> change(() -> {
				// The edit taken again from its own bytes with this bank in; refused, it changes nothing.
				DeviceFigures f = device.figures();
				Configuration next = ExgCard.withBank(c, which, bank.getText().toString(),
						ExgCard.taker(device.identity(), f.eventChannel, f.audio));
				c.close();
				mEdit = next;
				return "ExG chip " + (which + 1) + "'s registers set";
			}));
			advanced.addView(mUi.label("Chip " + (chip + 1) + " registers (bytes " + (10 + chip * 10) + "-" + (19 + chip * 10) + ")"));
			LinearLayout row = mUi.row(bank);
			row.addView(set);
			advanced.addView(row);
		}
		mBody.addView(fold);
		mBody.addView(advanced);
	}

	private static String join(String between, List<?> items) {
		StringBuilder s = new StringBuilder();
		for (Object item : items) {
			if (s.length() > 0) {
				s.append(between);
			}
			s.append(item);
		}
		return s.toString();
	}

	/** One setting: a choice of its options, a number or text; a read-only one shown with why. */
	private View setting(Configuration c, Setting s) {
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
			for (SettingOption o : s.options) {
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

	private static String value(Setting s, long value) {
		for (SettingOption o : s.options) {
			if (o.value == value) {
				return o.label;
			}
		}
		return Long.toString(value);
	}

	/** A change: what it did, or the library's refusal, which changes nothing; then the lists again, as a change can change them. */
	private void change(Supplier<String> edit) {
		if (mWriting) {
			return;
		}
		try {
			mSaid = edit.get();
		} catch (IllegalArgumentException refused) {
			mSaid = "Refused: " + refused.getMessage();
		}
		mBody.post(() -> show("The configuration, as edited"));
	}
}
