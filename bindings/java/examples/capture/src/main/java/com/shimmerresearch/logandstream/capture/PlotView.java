package com.shimmerresearch.logandstream.capture;

import java.awt.BasicStroke;
import java.awt.Color;
import java.awt.Font;
import java.awt.FontMetrics;
import java.awt.Graphics;
import java.awt.Graphics2D;
import java.awt.RenderingHints;
import java.awt.geom.Path2D;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.Map;

import javax.swing.JPanel;

import com.shimmerresearch.logandstream.Channel;

/**
 * The plot of bindings/CAPTURE.md: the chosen device's channels in their panels (see
 * {@link Panels}), several channels to a panel, each in its own colour with a legend, over the
 * last 5, 10 or 30 s, calibrated or raw. Each panel is scaled to the values it shows.
 */
final class PlotView extends JPanel {

	private static final long serialVersionUID = 1L;

	/** One colour per channel of a panel, in turn; distinct on a light background. */
	private static final Color[] COLOURS = { new Color(0x1F77B4), new Color(0xD62728), new Color(0x2CA02C),
			new Color(0x9467BD), new Color(0xFF7F0E), new Color(0x17BECF), new Color(0x8C564B), new Color(0xE377C2) };
	private static final Color BACKGROUND = new Color(0xF7F7F7);
	private static final Color GRID = new Color(0xDDDDDD);
	private static final Color TEXT = new Color(0x555555);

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
		int height = getHeight() / groups.size();
		int top = 0;
		for (Map.Entry<String, List<Integer>> panel : groups.entrySet()) {
			drawPanel(g, panel.getKey(), panel.getValue(), channels, points, top, height - 4);
			top += height;
		}
	}

	private void drawPanel(Graphics2D g, String title, List<Integer> indexes, List<Channel> channels,
			List<PlotBuffer.Point> points, int top, int height) {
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
	}

	private static String label(double value) {
		return String.format(Locale.ROOT, Math.abs(value) >= 1000 ? "%.0f" : "%.3g", value);
	}
}
