package com.shimmerresearch.logandstream.capture;

import java.util.ArrayList;
import java.util.List;
import java.util.function.Predicate;

import android.content.Context;
import android.graphics.Typeface;
import android.util.TypedValue;
import android.view.View;
import android.view.ViewGroup;
import android.widget.ArrayAdapter;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.Spinner;
import android.widget.TextView;

/**
 * Plain Android views made in code, as the layout's own are, for the sections the app fills in as
 * it goes; and the buttons each enabled while the device's figures allow them.
 */
final class Ui {

	private final Context mContext;
	private final List<Button> mButtons = new ArrayList<Button>();
	private final List<Predicate<DeviceFigures>> mWhen = new ArrayList<Predicate<DeviceFigures>>();

	Ui(Context context) {
		mContext = context;
	}

	/** A button, enabled while {@code when} holds of the chosen device's figures (always, if null). */
	Button button(String text, Predicate<DeviceFigures> when, View.OnClickListener onClick) {
		Button b = new Button(mContext);
		b.setText(text);
		b.setAllCaps(false);
		b.setOnClickListener(onClick);
		mButtons.add(b);
		mWhen.add(when);
		return b;
	}

	/** Views side by side, sharing the width. */
	LinearLayout row(View... views) {
		LinearLayout row = new LinearLayout(mContext);
		row.setOrientation(LinearLayout.HORIZONTAL);
		for (View v : views) {
			row.addView(v, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
		}
		return row;
	}

	/** A section's heading, as the layout's. */
	TextView section(String text) {
		TextView t = new TextView(mContext);
		t.setText(text);
		t.setTextSize(18);
		t.setTypeface(Typeface.DEFAULT_BOLD);
		t.setTextColor(0xFF212121);
		t.setPadding(0, dp(20), 0, dp(4));
		return t;
	}

	/** Figures in a fixed-width font, selectable. */
	TextView figures() {
		TextView t = new TextView(mContext);
		t.setTextSize(13);
		t.setTypeface(Typeface.MONOSPACE);
		t.setTextColor(0xFF424242);
		t.setTextIsSelectable(true);
		t.setPadding(0, dp(4), 0, 0);
		return t;
	}

	/** A label. */
	TextView label(String text) {
		TextView t = new TextView(mContext);
		t.setText(text);
		t.setTextSize(15);
		t.setTextColor(0xFF424242);
		return t;
	}

	Spinner menu(String[] items) {
		Spinner s = new Spinner(mContext);
		s.setAdapter(adapter(items));
		return s;
	}

	ArrayAdapter<String> adapter(String[] items) {
		ArrayAdapter<String> adapter = new ArrayAdapter<String>(mContext, android.R.layout.simple_spinner_item, items);
		adapter.setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item);
		return adapter;
	}

	/** Each button enabled or not, by the chosen device's figures (null: none chosen). */
	void enable(DeviceFigures f) {
		for (int i = 0; i < mButtons.size(); i++) {
			Predicate<DeviceFigures> when = mWhen.get(i);
			mButtons.get(i).setEnabled(when == null || (f != null && when.test(f)));
		}
	}

	int dp(int dp) {
		return (int) TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, dp, mContext.getResources().getDisplayMetrics());
	}
}
