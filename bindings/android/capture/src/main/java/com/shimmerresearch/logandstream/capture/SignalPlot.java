package com.shimmerresearch.logandstream.capture;

import java.util.Locale;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Path;
import android.util.AttributeSet;
import android.util.TypedValue;
import android.view.View;

/**
 * The last {@value #CAPACITY} values of one channel, as a line scaled to their own range. Values
 * arrive on the session's event thread; drawing copies them under the same lock.
 */
public final class SignalPlot extends View {

	private static final int CAPACITY = 1024;

	private final double[] mValues = new double[CAPACITY];
	private final double[] mCopy = new double[CAPACITY];
	private int mCount;
	private int mNext;
	private String mUnits = "";

	private final Paint mLine = new Paint(Paint.ANTI_ALIAS_FLAG);
	private final Paint mText = new Paint(Paint.ANTI_ALIAS_FLAG);
	private final Path mPath = new Path();

	public SignalPlot(Context context, AttributeSet attrs) {
		super(context, attrs);
		float density = getResources().getDisplayMetrics().density;
		mLine.setStyle(Paint.Style.STROKE);
		mLine.setStrokeWidth(1.5f * density);
		mLine.setColor(Color.rgb(0xD8, 0x43, 0x15));
		mText.setTextSize(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 12, getResources().getDisplayMetrics()));
		mText.setColor(Color.GRAY);
	}

	synchronized void add(double value) {
		mValues[mNext] = value;
		mNext = (mNext + 1) % CAPACITY;
		if (mCount < CAPACITY) {
			mCount++;
		}
	}

	/** Empties the plot, for a new stream or another channel. */
	void clear(String units) {
		synchronized (this) {
			mCount = 0;
			mNext = 0;
			mUnits = units;
		}
		postInvalidate();
	}

	@Override
	protected void onDraw(Canvas canvas) {
		int n;
		String units;
		synchronized (this) {
			n = mCount;
			units = mUnits;
			for (int i = 0; i < n; i++) {
				mCopy[i] = mValues[(mNext - n + i + CAPACITY) % CAPACITY];
			}
		}
		canvas.drawColor(Color.rgb(0xF4, 0xF4, 0xF4));
		float textHeight = mText.getTextSize();
		if (n < 2) {
			canvas.drawText("No samples yet", textHeight, getHeight() / 2f, mText);
			return;
		}
		double min = mCopy[0];
		double max = mCopy[0];
		for (int i = 1; i < n; i++) {
			min = Math.min(min, mCopy[i]);
			max = Math.max(max, mCopy[i]);
		}
		if (max - min < 1e-9) {
			max += 0.5;
			min -= 0.5;
		}
		float top = textHeight * 1.5f;
		float height = getHeight() - top - textHeight * 1.5f;
		float width = getWidth();
		mPath.reset();
		for (int i = 0; i < n; i++) {
			float x = i * width / (CAPACITY - 1);
			float y = (float) (top + (max - mCopy[i]) / (max - min) * height);
			if (i == 0) {
				mPath.moveTo(x, y);
			} else {
				mPath.lineTo(x, y);
			}
		}
		canvas.drawPath(mPath, mLine);
		canvas.drawText(format(max) + " " + units, textHeight / 2, textHeight * 1.1f, mText);
		canvas.drawText(format(min) + " " + units, textHeight / 2, getHeight() - textHeight / 3, mText);
	}

	private static String format(double value) {
		return String.format(Locale.ROOT, Math.abs(value) >= 1000 ? "%.0f" : "%.3g", value);
	}
}
