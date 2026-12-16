package com.shimmerresearch.hostcore.capture;

import java.awt.BasicStroke;
import java.awt.Color;
import java.awt.Font;
import java.awt.FontMetrics;
import java.awt.Graphics;
import java.awt.Graphics2D;
import java.awt.RenderingHints;
import java.awt.Shape;
import java.awt.geom.Path2D;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.Map;

import javax.swing.JPanel;

import com.shimmerresearch.hostcore.Channel;
import com.shimmerresearch.hostcore.logandstream.EventRecord;

/**
 * The plot of bindings/CAPTURE.md: the chosen device's channels in their panels (see
 * {@link Panels}), several channels to a panel, each in its own colour with a legend, over the
 * last 5, 10 or 30 s, calibrated or raw. Each panel is scaled to the values it shows. The event
 * markers are drawn on every panel as dashed vertical lines in a colour for their input, each with
 * the library's words for it, a label left out where it would sit on the one before.
 */
final class PlotView extends JPanel {

	private static final long serialVersionUID = 1L;

	/** One colour per channel of a panel, in turn; distinct on a light background. */
	private static final Color[] COLOURS = { new Color(0x1F77B4), new Color(0xD62728), new Color(0x2CA02C),
			new Color(0x9467BD), new Color(0xFF7F0E), new Color(0x17BECF), new Color(0x8C564B), new Color(0xE377C2) };
	private static final Color BACKGROUND = new Color(0xF7F7F7);
	private static final Color GRID = new Color(0xDDDDDD);
	private static final Color TEXT = new Color(0x555555);
	/** The event markers' colours: the button's, the TTL input's, and none. */
	private static final Color MARKER_BUTTON = new Color(0xE6550D);
	private static final Color MARKER_TTL = new Color(0x3182BD);
	private static final Color MARKER_NONE = new Color(0x636363);
	/** A label closer than this to the one before it is left out; its line is drawn. */
	static final double LABEL_GAP_PX = 40;
	private static final BasicStroke DASHED = new BasicStroke(1f, BasicStroke.CAP_BUTT, BasicStroke.JOIN_MITER, 10f,
			new float[] { 4f, 3f }, 0f);

	private volatile Device device;
	private volatile long windowMs = 10_000;
	private volatile Channel.Format format = Channel.Format.CALIBRATED;

	PlotView() {
		setBackground(Color.WHITE);
	}

	void show(Device d) {
		device = d;
		repaint();
	}

	void setWindowMs(long ms) {
		windowMs = ms;
		repaint();
	}

	void setFormat(Channel.Format f) {
		format = f;
		repaint();
	}

	@Override
	protected void paintComponent(Graphics graphics) {
		super.paintComponent(graphics);
		Graphics2D g = (Graphics2D) graphics;
		g.setRenderingHint(RenderingHints.KEY_ANTIALIASING, RenderingHints.VALUE_ANTIALIAS_ON);
		g.setFont(getFont().deriveFont(Font.PLAIN, 11f));
		Device d = device;
		List<Channel> channels = d == null ? Collections.<Channel>emptyList() : d.channels();
		Map<String, List<Integer>> groups = Panels.group(channels, format);
		List<PlotBuffer.Point> points = d == null ? Collections.<PlotBuffer.Point>emptyList()
				: d.plot.window(windowMs);
		if (groups.isEmpty() || points.size() < 2) {
			g.setColor(TEXT);
			g.drawString(d == null ? "No device" : "No samples yet", 12, getHeight() / 2);
			return;
		}
		List<PlotBuffer.Marker> markers = d.plot.markers();
		int height = getHeight() / groups.size();
		int top = 0;
		for (Map.Entry<String, List<Integer>> panel : groups.entrySet()) {
			drawPanel(g, panel.getKey(), panel.getValue(), channels, points, markers, top, height - 4);
			top += height;
		}
	}

	private void drawPanel(Graphics2D g, String title, List<Integer> indexes, List<Channel> channels,
			List<PlotBuffer.Point> points, List<PlotBuffer.Marker> markers, int top, int height) {
		FontMetrics fm = g.getFontMetrics();
		int line = fm.getHeight();
		int left = 70;
		int width = getWidth() - left - 8;
		int plotTop = top + line + 2;
		int plotHeight = height - line - 4;
		if (width < 10 || plotHeight < 10) {
			return;
		}
		g.setColor(BACKGROUND);
		g.fillRect(left, plotTop, width, plotHeight);
		g.setColor(GRID);
		g.drawRect(left, plotTop, width, plotHeight);

		// The title, then the legend: each channel's name in its colour.
		g.setColor(Color.BLACK);
		g.drawString(title, 4, top + fm.getAscent());
		int x = Math.max(left, 4 + fm.stringWidth(title) + 12);
		for (int k = 0; k < indexes.size(); k++) {
			Channel c = channels.get(indexes.get(k));
			g.setColor(COLOURS[k % COLOURS.length]);
			g.fillRect(x, top + line / 2 - 2, 10, 4);
			g.drawString(c.name, x + 14, top + fm.getAscent());
			x += 14 + fm.stringWidth(c.name) + 12;
		}

		double min = Double.POSITIVE_INFINITY;
		double max = Double.NEGATIVE_INFINITY;
		for (PlotBuffer.Point p : points) {
			for (int i : indexes) {
				double v = p.values[i];
				if (!Double.isNaN(v) && !Double.isInfinite(v)) {
					min = Math.min(min, v);
					max = Math.max(max, v);
				}
			}
		}
		if (min > max) {
			return;
		}
		if (max - min < 1e-9) {
			max += 0.5;
			min -= 0.5;
		}
		// The units, where the panel's channels share them (Other's need not).
		String units = channels.get(indexes.get(0)).units;
		for (int i : indexes) {
			if (!channels.get(i).units.equals(units)) {
				units = "";
				break;
			}
		}
		g.setColor(TEXT);
		g.drawString(label(max), 4, plotTop + fm.getAscent());
		g.drawString(label(min), 4, plotTop + plotHeight);
		g.drawString(units, 4, plotTop + plotHeight / 2 + fm.getAscent() / 2);

		double end = points.get(points.size() - 1).timeMs;
		double start = end - windowMs;
		// At most two points a pixel: a long window at a high rate draws a stride of its samples.
		int stride = Math.max(1, points.size() / Math.max(1, 2 * width));
		g.setStroke(new BasicStroke(1.2f));
		for (int k = 0; k < indexes.size(); k++) {
			int i = indexes.get(k);
			Path2D.Double path = new Path2D.Double();
			boolean drawing = false;
			for (int n = 0; n < points.size(); n += stride) {
				PlotBuffer.Point p = points.get(n);
				double v = p.values[i];
				if (Double.isNaN(v) || Double.isInfinite(v)) {
					drawing = false;
					continue;
				}
				double px = left + (p.timeMs - start) / windowMs * width;
				double py = plotTop + (max - v) / (max - min) * plotHeight;
				if (drawing) {
					path.lineTo(px, py);
				} else {
					path.moveTo(px, py);
					drawing = true;
				}
			}
			g.setColor(COLOURS[k % COLOURS.length]);
			g.draw(path);
		}
		drawMarkers(g, markers, start, left, width, plotTop, plotHeight);
	}

	/** The event markers in the window: a dashed line each, and its label where it has room. */
	private void drawMarkers(Graphics2D g, List<PlotBuffer.Marker> markers, double start, int left, int width, int plotTop,
			int plotHeight) {
		List<PlotBuffer.Marker> shown = new ArrayList<PlotBuffer.Marker>();
		for (PlotBuffer.Marker m : markers) {
			if (m.timeMs >= start && m.timeMs <= start + windowMs) {
				shown.add(m);
			}
		}
		double[] px = new double[shown.size()];
		for (int i = 0; i < px.length; i++) {
			px[i] = left + (shown.get(i).timeMs - start) / windowMs * width;
		}
		boolean[] labelled = labelled(px);
		FontMetrics fm = g.getFontMetrics();
		Shape clip = g.getClip();
		g.clipRect(left, plotTop, width + 1, plotHeight + 1);
		for (int i = 0; i < px.length; i++) {
			PlotBuffer.Marker m = shown.get(i);
			int x = (int) Math.round(px[i]);
			g.setColor(m.channel == EventRecord.CHANNEL_BUTTON ? MARKER_BUTTON
					: m.channel == EventRecord.CHANNEL_TTL ? MARKER_TTL : MARKER_NONE);
			g.setStroke(DASHED);
			g.drawLine(x, plotTop, x, plotTop + plotHeight);
			if (labelled[i]) {
				g.drawString(m.label, x + 3, plotTop + fm.getAscent() + 1);
			}
		}
		g.setClip(clip);
	}

	/**
	 * Which markers, at these x positions in pixels in time order, have their label: each but one
	 * closer than {@value #LABEL_GAP_PX} pixels to the last labelled before it.
	 */
	static boolean[] labelled(double[] px) {
		boolean[] out = new boolean[px.length];
		double last = Double.NEGATIVE_INFINITY;
		for (int i = 0; i < px.length; i++) {
			if (px[i] - last >= LABEL_GAP_PX) {
				out[i] = true;
				last = px[i];
			}
		}
		return out;
	}

	private static String label(double value) {
		return String.format(Locale.ROOT, Math.abs(value) >= 1000 ? "%.0f" : "%.3g", value);
	}
}
