package com.shimmerresearch.hostcore.capture;

import java.util.concurrent.Executor;
import java.util.function.Supplier;

import com.shimmerresearch.hostcore.logandstream.Names;

import android.app.Activity;
import android.text.Editable;
import android.text.TextWatcher;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;

/**
 * The names view (bindings/CAPTURE.md, The names), a section of the screen: the names the device
 * advertises, read into four fields, each previewed as typed as the name it makes on this device or
 * why the device would not take it; the platform that wrote the record; written and read back; the stock names restored; the reboot on
 * disconnect armed. The library does the work ({@link NamesCard}); its calls run on the app's
 * worker.
 */
final class NamesView {

	private final Activity mActivity;
	private final Executor mWorker;
	private final Supplier<Device> mDevice;
	private final EditText[] mFields = new EditText[4];
	private final TextView[] mPreviews = new TextView[4];
	private final TextView mStatus;
	private NamesCard mCard;
	private boolean mFilling;

	NamesView(Activity activity, Ui ui, Executor worker, Supplier<Device> device, LinearLayout into) {
		mActivity = activity;
		mWorker = worker;
		mDevice = device;
		into.addView(ui.section("Names"));
		for (int i = 0; i < 4; i++) {
			into.addView(ui.label(NamesCard.LABELS[i]));
			EditText field = new EditText(activity);
			field.setSingleLine(true);
			field.addTextChangedListener(new TextWatcher() {
				@Override
				public void beforeTextChanged(CharSequence s, int start, int count, int after) {
				}

				@Override
				public void onTextChanged(CharSequence s, int start, int before, int count) {
				}

				@Override
				public void afterTextChanged(Editable s) {
					if (!mFilling) {
						typed();
					}
				}
			});
			mFields[i] = field;
			into.addView(field);
			mPreviews[i] = ui.figures();
			into.addView(mPreviews[i]);
		}
		into.addView(ui.row(ui.button("Read", DeviceFigures::ready, v -> run(NamesCard::read)),
				ui.button("Write", f -> f.ready() && mCard != null && mCard.record != null, v -> run(NamesCard::write))));
		into.addView(ui.row(ui.button("Restore the stock names", DeviceFigures::ready, v -> run(NamesCard::restoreStock)),
				ui.button("Reboot on disconnect", DeviceFigures::ready, v -> run(NamesCard::armReboot))));
		mStatus = ui.figures();
		into.addView(mStatus);
	}

	/** The card for the device chosen, a new one for a new device. */
	private NamesCard card() {
		Device device = mDevice.get();
		if (device == null) {
			return null;
		}
		if (mCard == null || mCard.device != device) {
			mCard = new NamesCard(device);
		}
		return mCard;
	}

	/** A call of the card's on the worker: the fields filled from the record it read, and the result shown. */
	private void run(java.util.function.Function<NamesCard, String> call) {
		NamesCard card = card();
		if (card == null) {
			return;
		}
		card.typed = typedNames();
		mStatus.setText("…");
		mWorker.execute(() -> {
			String problem = call.apply(card);
			String described = card.describe();
			String writtenBy = card.writtenBy();
			mActivity.runOnUiThread(() -> {
				fill(card.typed);
				mStatus.setText((problem == null ? card.result : "Not done: " + problem) + "\nThe record: " + described
						+ (writtenBy == null ? "" : "\n" + writtenBy));
				typed();
			});
		});
	}

	private Names typedNames() {
		return new Names(mFields[0].getText().toString(), mFields[1].getText().toString(), mFields[2].getText().toString(),
				mFields[3].getText().toString());
	}

	private void fill(Names names) {
		mFilling = true;
		for (int i = 0; i < 4; i++) {
			mFields[i].setText(names.get(NamesCard.FIELDS[i]));
		}
		mFilling = false;
	}

	/** Under each field, as typed: the name it makes on this device, or why the device would not take it. */
	private void typed() {
		NamesCard card = card();
		if (card == null) {
			return;
		}
		card.typed = typedNames();
		for (int i = 0; i < 4; i++) {
			NamesCard.Check c = card.check(NamesCard.FIELDS[i]);
			mPreviews[i].setText("at most " + c.limit + " characters: "
					+ (c.problem == null ? "shown as \"" + c.preview + "\"" : "not taken, " + c.problem));
		}
	}
}
