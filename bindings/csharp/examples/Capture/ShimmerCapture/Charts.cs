// The plot (the chosen device's channels, in panels by name, over a window, with its event markers)
// and the Reception chart (a point a second for each device), drawn directly.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;
using ShimmerResearch.HostCore.LogAndStream;

namespace ShimmerCapture
{
    internal static class Palette
    {
        private static readonly Color[] Colors =
        {
            Color.FromRgb(0x2F, 0x6F, 0xD0), Color.FromRgb(0xE0, 0x6C, 0x2B), Color.FromRgb(0x2E, 0x9E, 0x4F),
            Color.FromRgb(0xC0, 0x3B, 0x8E), Color.FromRgb(0x7A, 0x5C, 0xC8), Color.FromRgb(0x1F, 0x9C, 0xA8),
            Color.FromRgb(0xB5, 0x8B, 0x00), Color.FromRgb(0x8C, 0x56, 0x3B),
        };

        public static IBrush Brush(int i) => new SolidColorBrush(Colors[i % Colors.Length]);

        public static FormattedText Text(string text, double size, IBrush brush) =>
            new FormattedText(text, CultureInfo.InvariantCulture, FlowDirection.LeftToRight, new Typeface("Inter"), size, brush);

        public static readonly IBrush Grid = new SolidColorBrush(Color.FromArgb(0x30, 0x80, 0x80, 0x80));

        /// <summary>An event marker's colour, by its input: the button, the TTL input, or none.</summary>
        public static IBrush Marker(int channel) => Brush(channel == EventRecord.ChannelButton ? 0 : channel == EventRecord.ChannelTtl ? 1 : 2);
        public static readonly IBrush Ink = new SolidColorBrush(Color.FromRgb(0x88, 0x88, 0x88));
    }

    /// <summary>The chosen device's panels over the window: x in seconds, each panel scaled to its lines.</summary>
    internal sealed class PlotControl : Control
    {
        public IReadOnlyList<PanelData> Panels { get; set; } = Array.Empty<PanelData>();
        /// <summary>The event markers over the window, x as the panels' lines have it.</summary>
        public IReadOnlyList<PlotMarker> Markers { get; set; } = Array.Empty<PlotMarker>();
        public double WindowSeconds { get; set; } = 10;
        public string Empty { get; set; } = "Start a stream to plot it.";

        public override void Render(DrawingContext g)
        {
            var b = Bounds;
            if (Panels.Count == 0)
            {
                g.DrawText(Palette.Text(Empty, 13, Palette.Ink), new Point(12, 12));
                return;
            }
            var h = b.Height / Panels.Count;
            for (var p = 0; p < Panels.Count; p++)
                DrawPanel(g, Panels[p], new Rect(0, p * h, b.Width, h).Deflate(new Thickness(56, 18, 12, 6)));
        }

        private void DrawPanel(DrawingContext g, PanelData panel, Rect r)
        {
            if (r.Width <= 10 || r.Height <= 10) return;
            var ys = panel.Lines.SelectMany(l => l.Points.Select(pt => pt.Y)).Where(y => !double.IsNaN(y) && !double.IsInfinity(y)).ToList();
            var lo = ys.Count == 0 ? 0 : ys.Min();
            var hi = ys.Count == 0 ? 1 : ys.Max();
            if (hi - lo < 1e-9) { lo -= 1; hi += 1; }
            var pad = (hi - lo) * 0.05;
            lo -= pad;
            hi += pad;
            g.DrawRectangle(null, new Pen(Palette.Grid, 1), r);
            var units = panel.Lines.Select(l => l.Units).Distinct().Where(u => u.Length > 0).ToList();
            g.DrawText(Palette.Text(Plot.Title(panel.Panel) + (units.Count > 0 ? $" ({string.Join(", ", units)})" : ""), 11, Palette.Ink), new Point(r.Left, r.Top - 16));
            g.DrawText(Palette.Text(Format(hi), 10, Palette.Ink), new Point(r.Left - 54, r.Top));
            g.DrawText(Palette.Text(Format(lo), 10, Palette.Ink), new Point(r.Left - 54, r.Bottom - 12));
            var legendX = r.Right;
            for (var i = panel.Lines.Count - 1; i >= 0; i--)
            {
                var label = Palette.Text(panel.Lines[i].Name, 10, Palette.Brush(i));
                legendX -= label.Width + 10;
                g.DrawText(label, new Point(legendX, r.Top - 15));
            }
            for (var i = 0; i < panel.Lines.Count; i++)
            {
                var pts = panel.Lines[i].Points;
                if (pts.Count < 2) continue;
                var geometry = new StreamGeometry();
                using (var ctx = geometry.Open())
                {
                    var started = false;
                    foreach (var (x, y) in pts)
                    {
                        if (double.IsNaN(y) || double.IsInfinity(y)) { started = false; continue; }
                        var point = new Point(r.Left + Math.Min(1, x / WindowSeconds) * r.Width, r.Bottom - (y - lo) / (hi - lo) * r.Height);
                        if (!started) { ctx.BeginFigure(point, false); started = true; }
                        else ctx.LineTo(point);
                    }
                }
                g.DrawGeometry(null, new Pen(Palette.Brush(i), 1.2), geometry);
            }
            DrawMarkers(g, r);
        }

        /// <summary>
        /// Each event marker as a dashed vertical line in its input's colour, with the library's words for
        /// it at the top, but where that would sit on the label before it.
        /// </summary>
        private void DrawMarkers(DrawingContext g, Rect r)
        {
            var xs = Markers.Select(m => r.Left + Math.Min(1, m.Time / WindowSeconds) * r.Width).ToList();
            var labelled = Plot.Labelled(xs);
            using (g.PushClip(r))
            {
                for (var i = 0; i < Markers.Count; i++)
                {
                    var brush = Palette.Marker(Markers[i].Channel);
                    g.DrawLine(new Pen(brush, 1, new DashStyle(new double[] { 4, 3 }, 0)), new Point(xs[i], r.Top), new Point(xs[i], r.Bottom));
                    if (labelled[i]) g.DrawText(Palette.Text(Markers[i].Label, 10, Palette.Ink), new Point(xs[i] + 3, r.Top + 2));
                }
            }
        }

        private static string Format(double v) =>
            Math.Abs(v) >= 1e5 || (Math.Abs(v) < 1e-2 && v != 0) ? v.ToString("0.##E+0", CultureInfo.InvariantCulture) : v.ToString("0.###", CultureInfo.InvariantCulture);
    }

    /// <summary>A point a second for each device: the samples received in that second; and, per device, the reception and the worst delay.</summary>
    internal sealed class ReceptionChart : Control
    {
        public IReadOnlyList<(string Name, IReadOnlyList<ReceptionPoint> Points)> Series { get; set; } = Array.Empty<(string, IReadOnlyList<ReceptionPoint>)>();

        public override void Render(DrawingContext g)
        {
            var r = Bounds.Deflate(new Thickness(56, 24 + 16 * Math.Max(1, Series.Count), 12, 24));
            if (Series.All(s => s.Points.Count == 0))
            {
                g.DrawText(Palette.Text("Connect a device: a point a second, for up to ten minutes.", 13, Palette.Ink), new Point(12, 12));
                return;
            }
            if (r.Width <= 10 || r.Height <= 10) return;
            var all = Series.SelectMany(s => s.Points).ToList();
            var t0 = all.Min(p => p.At);
            var t1 = Math.Max(t0 + 10, all.Max(p => p.At));
            var hi = Math.Max(1, all.Max(p => p.Rate)) * 1.1;
            g.DrawRectangle(null, new Pen(Palette.Grid, 1), r);
            g.DrawText(Palette.Text("samples / s", 10, Palette.Ink), new Point(r.Left - 54, r.Top - 14));
            g.DrawText(Palette.Text(hi.ToString("0", CultureInfo.InvariantCulture), 10, Palette.Ink), new Point(r.Left - 54, r.Top));
            g.DrawText(Palette.Text("0", 10, Palette.Ink), new Point(r.Left - 54, r.Bottom - 12));
            g.DrawText(Palette.Text($"the last {(t1 - t0) / 60:0.#} min", 10, Palette.Ink), new Point(r.Left, r.Bottom + 4));
            for (var i = 0; i < Series.Count; i++)
            {
                var (name, points) = Series[i];
                var last = points.Count > 0 ? points[points.Count - 1] : null;
                var worst = points.Count == 0 ? double.NaN : points.Where(p => !double.IsNaN(p.WorstDelayMs)).Select(p => p.WorstDelayMs).DefaultIfEmpty(double.NaN).Max();
                var received = points.Sum(p => p.Samples);
                var missing = points.Sum(p => p.Missing);
                var text = $"{name}: {Text.Number(last?.Rate ?? double.NaN, 1)} /s now, reception {Text.Number(ShimmerCapture.Text.Percent(received, missing), 2)} %, worst delay {Text.Number(worst, 0)} ms";
                g.DrawText(Palette.Text(text, 11, Palette.Brush(i)), new Point(r.Left, 6 + 16 * i));
                if (points.Count < 2) continue;
                var geometry = new StreamGeometry();
                using (var ctx = geometry.Open())
                {
                    for (var k = 0; k < points.Count; k++)
                    {
                        var p = new Point(r.Left + (points[k].At - t0) / (t1 - t0) * r.Width, r.Bottom - points[k].Rate / hi * r.Height);
                        if (k == 0) ctx.BeginFigure(p, false); else ctx.LineTo(p);
                    }
                }
                g.DrawGeometry(null, new Pen(Palette.Brush(i), 1.5), geometry);
            }
        }
    }
}
