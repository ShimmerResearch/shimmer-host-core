package com.shimmerresearch.hostcore.capture;

import java.io.File;
import java.util.concurrent.Executor;
import java.util.function.Supplier;

import com.shimmerresearch.hostcore.logandstream.SdEntry;

import android.app.Activity;
import android.app.AlertDialog;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.LinearLayout;
import android.widget.TextView;

/**
 * The SD card view (bindings/CAPTURE.md, The SD card), a section of the screen: a Shimmer3R's card
 * over Bluetooth, its free space and folders, each entry ticked to download (a folder's name opens
 * it), the download into the app's storage under "SD card/" in Consensys' backup layout or the
 * card's, with its progress, Abort and Resume; each file verified; the verified deleted from the card
 * after a confirmation. The files written beside a data file go with it where the layout is off;
 * with it on, the view says how many stayed on the card. The library does the work
 * ({@link SdCard}); its calls run on the app's worker, but for Abort.
 */
final class SdCardView {

	private final Activity mActivity;
	private final Ui mUi;
	private final Executor mWorker;
	private final Supplier<Device> mDevice;
	private final LinearLayout mPath;
	private final LinearLayout mEntries;
	private final TextView mStatus;
	private final TextView mProgress;
	private final CheckBox mConsensys;
	private SdCard mCard;

	SdCardView(Activity activity, Ui ui, Executor worker, Supplier<Device> device, LinearLayout into) {
		mActivity = activity;
		mUi = ui;
		mWorker = worker;
		mDevice = device;
		into.addView(ui.section("SD card"));
		into.addView(ui.button("Read the card", DeviceFigures::ready, v -> run("Reading the card…", SdCard::open)));
		mPath = new LinearLayout(activity);
		mPath.setOrientation(LinearLayout.HORIZONTAL);
		android.widget.HorizontalScrollView path = new android.widget.HorizontalScrollView(activity);
		path.addView(mPath);
		into.addView(path);
		mEntries = new LinearLayout(activity);
		mEntries.setOrientation(LinearLayout.VERTICAL);
		into.addView(mEntries);
		mConsensys = new CheckBox(activity);
		mConsensys.setText("Consensys backup layout");
		mConsensys.setChecked(true);
		into.addView(mConsensys);
		into.addView(ui.row(ui.button("Download selected", DeviceFigures::ready, v -> {
			SdCard card = card();
			if (card != null) {
				card.consensys = mConsensys.isChecked();
				run("Downloading…", c -> c.download(new File(SharedFiles.folder(mActivity), "SD card")));
			}
		}), ui.button("Abort", f -> mCard != null && mCard.progress != null, v -> mCard.abort())));
		into.addView(ui.row(ui.button("Resume", f -> f.ready() && mCard != null && mCard.resumable(), v -> run("Resuming…", SdCard::resume)),
				ui.button("Delete verified", f -> f.ready() && mCard != null && mCard.run != null && !mCard.run.verified.isEmpty(),
						v -> confirmDelete())));
		mProgress = ui.figures();
		into.addView(mProgress);
		mStatus = ui.figures();
		into.addView(mStatus);
	}

	/** Each refresh: the download's progress. */
	void refresh() {
		SdCard card = mCard;
		SdCard.Progress p = card == null ? null : card.progress;
		mProgress.setText(p == null ? "" : p.describe());
	}

	/** The card for the device chosen; a reconnection keeps the download, to resume. */
	private SdCard card() {
		Device device = mDevice.get();
		if (device == null) {
			return null;
		}
		if (mCard == null) {
			mCard = new SdCard(device);
		} else {
			mCard.attach(device);
		}
		return mCard;
	}

	private void run(String doing, java.util.function.Function<SdCard, String> call) {
		SdCard card = card();
		if (card == null) {
			return;
		}
		mStatus.setText(doing);
		mWorker.execute(() -> {
			String problem = call.apply(card);
			mActivity.runOnUiThread(() -> {
				mStatus.setText(problem == null ? summary(card) : "Not done: " + problem);
				list(card);
			});
		});
	}

	private static String summary(SdCard card) {
		String free = card.free == null ? "" : Text.bytes((long) card.free[0] * 1024) + " free of " + Text.bytes((long) card.free[1] * 1024);
		SdCard.Run r = card.run;
		return free + (r == null ? "" : (free.isEmpty() ? "" : "; ") + r.done.size() + " of " + r.files.size() + " file(s) downloaded, "
				+ r.verified.size() + " verified and not yet deleted" + (r.consensys ? "; " + r.companionsLeft
						+ " file(s) written beside them (events/, audio/) left on the card, which Consensys does not read" : ""));
	}

	/** The path, each part opening its folder, then the entries of the folder shown. */
	private void list(SdCard card) {
		mPath.removeAllViews();
		mEntries.removeAllViews();
		String at = card.at;
		mPath.addView(pathButton(card, "/", "/"));
		if (!at.equals("/")) {
			String sofar = "";
			for (String part : at.split("/")) {
				sofar = sofar.isEmpty() ? part : sofar + "/" + part;
				mPath.addView(pathButton(card, part + "/", sofar));
			}
		}
		for (SdEntry e : card.entries()) {
			String path = SdCard.child(at, e.name);
			LinearLayout row = new LinearLayout(mActivity);
			row.setOrientation(LinearLayout.HORIZONTAL);
			CheckBox tick = new CheckBox(mActivity);
			// A name the card cut at 64 characters cannot be opened by it, nor ticked.
			tick.setEnabled(!e.nameTruncated);
			tick.setChecked(card.selected.contains(path));
			tick.setOnCheckedChangeListener((v, on) -> {
				if (on) {
					card.selected.add(path);
				} else {
					card.selected.remove(path);
				}
			});
			row.addView(tick);
			TextView name = mUi.figures();
			name.setText(e.name + (e.directory ? "/" : "") + "  " + (e.directory ? "" : Text.bytes(e.size) + "  ") + SdCard.modified(e));
			if (e.directory && !e.nameTruncated) {
				name.setTextColor(0xFF1565C0);
				name.setTextIsSelectable(false);
				name.setOnClickListener(v -> run("Opening " + path + "…", c -> c.openFolder(path)));
			}
			row.addView(name);
			mEntries.addView(row);
		}
	}

	private Button pathButton(SdCard card, String text, String path) {
		Button b = new Button(mActivity);
		b.setText(text);
		b.setAllCaps(false);
		b.setOnClickListener(v -> run("Opening " + path + "…", c -> c.openFolder(path)));
		return b;
	}

	private void confirmDelete() {
		SdCard card = mCard;
		if (card == null || card.run == null) {
			return;
		}
		new AlertDialog.Builder(mActivity).setTitle("Delete verified from the card?")
				.setMessage(card.run.verified.size() + " file(s) downloaded and verified, then the folders inside data/, events/ and audio/ "
						+ "they leave empty. "
						+ "This cannot be undone on the card.")
				.setPositiveButton("Delete", (d, w) -> run("Deleting…", SdCard::deleteVerified)).setNegativeButton("Cancel", null).show();
	}
}
