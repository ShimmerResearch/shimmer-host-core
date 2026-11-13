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
 * The last {@value #CAPACITY} samples of one panel's channels, each a line in its own colour, all
 * scaled to the panel's range, with a legend. Samples arrive on the session's event thread;
 * drawing copies them under the same lock.
 */
public final class SignalPlot extends View {

	private static final int CAPACITY = 1024;

	/** One colour per channel, in turn; a panel has at most a few. */
	private static final int[] COLOURS = { Color.rgb(0xD8, 0x43, 0x15), Color.rgb(0x2E, 0x7D, 0x32),
			Color.rgb(0x15, 0x65, 0xC0), Color.rgb(0x8E, 0x24, 0xAA), Color.rgb(0xF9, 0xA8, 0x25),
			Color.rgb(0x00, 0x83, 0x8F) };

	private double[][] mValues = new double[0][CAPACITY];
	private double[][] mCopy = new double[0][CAPACITY];
	private String[] mNames = new String[0];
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
		mText.setTextSize(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 12, getResources().getDisplayMetrics()));
		mText.setColor(Color.GRAY);
	}

	/** One sample of each of the panel's channels, in the order `clear` named them. */
	synchronized void add(double[] sample) {
		int lines = Math.min(sample.length, mValues.length);
		for (int i = 0; i < lines; i++) {
			mValues[i][mNext] = sample[i];
		}
		mNext = (mNext + 1) % CAPACITY;
		if (mCount < CAPACITY) {
			mCount++;
		}
	}

	/** Empties the plot, for a new stream or another panel: its channels' names, and their units. */
	void clear(String[] names, String units) {
		synchronized (this) {
			mNames = names.clone();
			mValues = new double[names.length][CAPACITY];
			mCopy = new double[names.length][CAPACITY];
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
		String[] names;
		double[][] copy;
		synchronized (this) {
			n = mCount;
			units = mUnits;
			names = mNames;
			copy = mCopy;
			for (int line = 0; line < copy.length; line++) {
				for (int i = 0; i < n; i++) {
					copy[line][i] = mValues[line][(mNext - n + i + CAPACITY) % CAPACITY];
				}
			}
		}
		canvas.drawColor(Color.rgb(0xF4, 0xF4, 0xF4));
		float textHeight = mText.getTextSize();
		if (n < 2 || copy.length == 0) {
			canvas.drawText("No samples yet", textHeight, getHeight() / 2f, mText);
			return;
		}
		double min = copy[0][0];
		double max = copy[0][0];
		for (double[] line : copy) {
			for (int i = 0; i < n; i++) {
				min = Math.min(min, line[i]);
				max = Math.max(max, line[i]);
			}
		}
		if (max - min < 1e-9) {
			max += 0.5;
			min -= 0.5;
		}
		float top = textHeight * 1.5f;
		float height = getHeight() - top - textHeight * 1.5f;
		float width = getWidth();
		for (int line = 0; line < copy.length; line++) {
			mPath.reset();
			for (int i = 0; i < n; i++) {
				float x = i * width / (CAPACITY - 1);
				float y = (float) (top + (max - copy[line][i]) / (max - min) * height);
				if (i == 0) {
					mPath.moveTo(x, y);
				} else {
					mPath.lineTo(x, y);
				}
			}
			mLine.setColor(COLOURS[line % COLOURS.length]);
			canvas.drawPath(mPath, mLine);
		}
		canvas.drawText(format(max) + " " + units, textHeight / 2, textHeight * 1.1f, mText);
		canvas.drawText(format(min) + " " + units, textHeight / 2, getHeight() - textHeight / 3, mText);
		drawLegend(canvas, names, textHeight);
	}

	/** Each channel's name in its line's colour, right-aligned along the top. */
	private void drawLegend(Canvas canvas, String[] names, float textHeight) {
		int textColour = mText.getColor();
		float x = getWidth() - textHeight / 2;
		for (int line = names.length - 1; line >= 0; line--) {
			x -= mText.measureText(names[line]);
			mText.setColor(COLOURS[line % COLOURS.length]);
			canvas.drawText(names[line], x, textHeight * 1.1f, mText);
			x -= textHeight;
		}
		mText.setColor(textColour);
	}

	private static String format(double value) {
		return String.format(Locale.ROOT, Math.abs(value) >= 1000 ? "%.0f" : "%.3g", value);
	}
}
