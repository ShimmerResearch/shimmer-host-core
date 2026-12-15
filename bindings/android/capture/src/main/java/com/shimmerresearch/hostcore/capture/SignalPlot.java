package com.shimmerresearch.hostcore.capture;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

import com.shimmerresearch.hostcore.logandstream.EventRecord;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.DashPathEffect;
import android.graphics.Paint;
import android.graphics.Path;
import android.util.AttributeSet;
import android.util.TypedValue;
import android.view.View;

/**
 * The last {@value #CAPACITY} samples of one panel's channels, each a line in its own colour, all
 * scaled to the panel's range, with a legend; and the event markers the device sent while
 * streaming, each a dashed vertical line at its time in a colour for its input, with the library's
 * words for it, a label left out where it would sit within 40 dp of the one before. Samples and
 * markers arrive on the session's event thread; drawing copies them under the same lock. Clearing
 * the plot empties the markers with the samples.
 */
public final class SignalPlot extends View {

	private static final int CAPACITY = 1024;

	/** One colour per channel, in turn; a panel has at most a few. */
	private static final int[] COLOURS = { Color.rgb(0xD8, 0x43, 0x15), Color.rgb(0x2E, 0x7D, 0x32),
			Color.rgb(0x15, 0x65, 0xC0), Color.rgb(0x8E, 0x24, 0xAA), Color.rgb(0xF9, 0xA8, 0x25),
			Color.rgb(0x00, 0x83, 0x8F) };

	/** The event markers' colours: the button's, the TTL input's, and none. */
	private static final int MARKER_BUTTON = Color.rgb(0xE6, 0x55, 0x0D);
	private static final int MARKER_TTL = Color.rgb(0x31, 0x82, 0xBD);
	private static final int MARKER_NONE = Color.rgb(0x63, 0x63, 0x63);

	private double[][] mValues = new double[0][CAPACITY];
	private double[][] mCopy = new double[0][CAPACITY];
	/** Each sample's time on the time axis (ms), which the markers are placed among. */
	private final double[] mTimes = new double[CAPACITY];
	private final double[] mTimesCopy = new double[CAPACITY];
	private final PlotMarkers mMarkers = new PlotMarkers();
	private String[] mNames = new String[0];
	private int mCount;
	private int mNext;
	private String mUnits = "";

	private final Paint mLine = new Paint(Paint.ANTI_ALIAS_FLAG);
	private final Paint mText = new Paint(Paint.ANTI_ALIAS_FLAG);
	private final Paint mMarker = new Paint(Paint.ANTI_ALIAS_FLAG);
	private final Paint mMarkerText = new Paint(Paint.ANTI_ALIAS_FLAG);
	private final Path mPath = new Path();
	private final float mDensity;

	public SignalPlot(Context context, AttributeSet attrs) {
		super(context, attrs);
		float density = getResources().getDisplayMetrics().density;
		mDensity = density;
		mLine.setStyle(Paint.Style.STROKE);
		mLine.setStrokeWidth(1.5f * density);
		mText.setTextSize(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 12, getResources().getDisplayMetrics()));
		mText.setColor(Color.GRAY);
		mMarker.setStyle(Paint.Style.STROKE);
		mMarker.setStrokeWidth(density);
		mMarker.setPathEffect(new DashPathEffect(new float[] { 4 * density, 3 * density }, 0));
		mMarkerText.setTextSize(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 10, getResources().getDisplayMetrics()));
	}

	/**
	 * One sample of each of the panel's channels, in the order `clear` named them, and where it is on
	 * the time axis (ms).
	 */
	synchronized void add(double[] sample, double timeMs) {
		int lines = Math.min(sample.length, mValues.length);
		for (int i = 0; i < lines; i++) {
			mValues[i][mNext] = sample[i];
		}
		mTimes[mNext] = timeMs;
		mNext = (mNext + 1) % CAPACITY;
		if (mCount < CAPACITY) {
			mCount++;
		}
	}

	/** An event marker at its time on the time axis (ms), drawn on whichever panel is shown. */
	void mark(double timeMs, String label, int channel) {
		mMarkers.add(timeMs, label, channel);
		postInvalidate();
	}

	/** Empties the plot, and its markers with it, for a new stream or another panel: its channels' names, and their units. */
	void clear(String[] names, String units) {
		mMarkers.clear();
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
			for (int i = 0; i < n; i++) {
				mTimesCopy[i] = mTimes[(mNext - n + i + CAPACITY) % CAPACITY];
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
		drawMarkers(canvas, n, top, height, width);
		canvas.drawText(format(max) + " " + units, textHeight / 2, textHeight * 1.1f, mText);
		canvas.drawText(format(min) + " " + units, textHeight / 2, getHeight() - textHeight / 3, mText);
		drawLegend(canvas, names, textHeight);
	}

	/** The markers among the samples drawn: a dashed line each, and its label where it has room. */
	private void drawMarkers(Canvas canvas, int n, float top, float height, float width) {
		List<PlotMarkers.Marker> shown = new ArrayList<PlotMarkers.Marker>();
		List<Float> px = new ArrayList<Float>();
		for (PlotMarkers.Marker m : mMarkers.all()) {
			double at = PlotMarkers.position(mTimesCopy, n, m.timeMs);
			if (!Double.isNaN(at)) {
				shown.add(m);
				px.add((float) (at * width / (CAPACITY - 1)));
			}
		}
		float[] xs = new float[px.size()];
		for (int i = 0; i < xs.length; i++) {
			xs[i] = px.get(i);
		}
		boolean[] labelled = PlotMarkers.labelled(xs, PlotMarkers.LABEL_GAP_DP * mDensity);
		for (int i = 0; i < xs.length; i++) {
			PlotMarkers.Marker m = shown.get(i);
			int colour = m.channel == EventRecord.CHANNEL_BUTTON ? MARKER_BUTTON : m.channel == EventRecord.CHANNEL_TTL ? MARKER_TTL : MARKER_NONE;
			// A path, not a line: a line's dashes are not drawn on every hardware-accelerated canvas.
			mPath.reset();
			mPath.moveTo(xs[i], top);
			mPath.lineTo(xs[i], top + height);
			mMarker.setColor(colour);
			canvas.drawPath(mPath, mMarker);
			if (labelled[i]) {
				mMarkerText.setColor(colour);
				canvas.drawText(m.label, xs[i] + 3 * mDensity, top + mMarkerText.getTextSize(), mMarkerText);
			}
		}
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
