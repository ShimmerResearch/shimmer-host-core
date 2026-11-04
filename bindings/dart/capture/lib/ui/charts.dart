// The plot (the chosen device's channels in panels, over a window of 5, 10 or 30 s, calibrated or
// raw) and the Reception chart (a point a second per device: the samples received, the reception and
// the worst delay, for up to ten minutes), drawn with CustomPaint.

import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:shimmer_logandstream/shimmer_logandstream.dart' as sls;

import '../kit/capture_model.dart';
import '../kit/figures.dart';
import '../kit/plot.dart';

const _palette = [
  Color(0xFF1F77B4),
  Color(0xFFD62728),
  Color(0xFF2CA02C),
  Color(0xFFFF7F0E),
  Color(0xFF9467BD),
  Color(0xFF8C564B),
  Color(0xFFE377C2),
  Color(0xFF17BECF),
];

class PlotView extends StatefulWidget {
  const PlotView(this.model, {super.key});
  final CaptureModel model;

  @override
  State<PlotView> createState() => _PlotViewState();
}

class _PlotViewState extends State<PlotView> {
  double window = 10;
  bool calibrated = true;

  @override
  Widget build(BuildContext context) {
    final d = widget.model.selected;
    final channels = d?.channels ?? const <sls.Channel>[];
    final format = calibrated ? sls.Format.calibrated : sls.Format.raw;
    final samples = d?.ring.recent(window, 600) ?? const [];
    final panels = <PlotPanel, List<int>>{};
    for (var i = 0; i < channels.length; i++) {
      final c = channels[i];
      if (c.format != format) continue;
      final panel = plotPanel(c.name);
      if (panel != null) panels.putIfAbsent(panel, () => []).add(i);
    }
    final ordered = PlotPanel.values.where(panels.containsKey).toList();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.all(8),
          child: Wrap(
            spacing: 8,
            runSpacing: 8,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              SegmentedButton<double>(
                segments: const [
                  ButtonSegment(value: 5, label: Text('5 s')),
                  ButtonSegment(value: 10, label: Text('10 s')),
                  ButtonSegment(value: 30, label: Text('30 s')),
                ],
                selected: {window},
                onSelectionChanged: (s) => setState(() => window = s.first),
              ),
              SegmentedButton<bool>(
                segments: const [
                  ButtonSegment(value: true, label: Text('Calibrated')),
                  ButtonSegment(value: false, label: Text('Raw')),
                ],
                selected: {calibrated},
                onSelectionChanged: (s) => setState(() => calibrated = s.first),
              ),
              OutlinedButton(onPressed: d == null ? null : () => setState(d.ring.clear), child: const Text('Clear')),
              if (d != null) Text(d.target.name, style: Theme.of(context).textTheme.bodySmall),
            ],
          ),
        ),
        Expanded(
          child: samples.isEmpty
              ? const Center(child: Text('Start a stream to plot it.'))
              : ListView(
                  padding: const EdgeInsets.symmetric(horizontal: 8),
                  children: [
                    for (final panel in ordered)
                      _Panel(
                        title: panel.title,
                        names: [for (final i in panels[panel]!) '${channels[i].name} (${channels[i].units})'],
                        series: [
                          for (final i in panels[panel]!)
                            [for (final s in samples) Offset(s.time - samples.last.time, s.values[i])],
                        ],
                        xRange: (-window, 0),
                      ),
                  ],
                ),
        ),
      ],
    );
  }
}

class _Panel extends StatelessWidget {
  const _Panel({required this.title, required this.names, required this.series, required this.xRange});
  final String title;
  final List<String> names;
  final List<List<Offset>> series;
  final (double, double) xRange;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: 10),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Wrap(
            spacing: 12,
            children: [
              Text(title, style: theme.textTheme.labelLarge),
              for (var i = 0; i < names.length; i++)
                Text(names[i], style: theme.textTheme.bodySmall?.copyWith(color: _palette[i % _palette.length])),
            ],
          ),
          SizedBox(
            height: 140,
            child: CustomPaint(
              size: Size.infinite,
              painter: LinePainter(
                series: series,
                colors: _palette,
                xRange: xRange,
                grid: theme.colorScheme.outlineVariant,
                text: theme.colorScheme.onSurfaceVariant,
                font: theme.typography.black.bodySmall?.fontFamily,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// Lines over a shared x range, the y range fitted to the finite values, with a light grid and the
/// y axis's limits written.
class LinePainter extends CustomPainter {
  LinePainter({
    required this.series,
    required this.colors,
    required this.xRange,
    required this.grid,
    required this.text,
    this.font,
    this.yRange,
  });
  final List<List<Offset>> series;
  final List<Color> colors;
  final (double, double) xRange;
  final (double, double)? yRange;
  final Color grid;
  final Color text;

  /// The theme's font, for the axis labels.
  final String? font;

  @override
  void paint(Canvas canvas, Size size) {
    const left = 56.0;
    final plot = Rect.fromLTWH(left, 4, size.width - left - 4, size.height - 18);
    var lo = double.infinity, hi = -double.infinity;
    if (yRange != null) {
      (lo, hi) = yRange!;
    } else {
      for (final s in series) {
        for (final p in s) {
          if (p.dy.isFinite) {
            lo = math.min(lo, p.dy);
            hi = math.max(hi, p.dy);
          }
        }
      }
    }
    if (!lo.isFinite) return;
    if (hi - lo < 1e-9) {
      lo -= 1;
      hi += 1;
    }
    final pad = (hi - lo) * 0.05;
    lo -= pad;
    hi += pad;
    final (x0, x1) = xRange;
    Offset at(Offset p) =>
        Offset(plot.left + (p.dx - x0) / (x1 - x0) * plot.width, plot.bottom - (p.dy - lo) / (hi - lo) * plot.height);
    final gridPaint = Paint()
      ..color = grid
      ..strokeWidth = 0.5;
    for (var k = 0; k <= 4; k++) {
      final y = plot.top + plot.height * k / 4;
      canvas.drawLine(Offset(plot.left, y), Offset(plot.right, y), gridPaint);
    }
    canvas.drawRect(plot, gridPaint..style = PaintingStyle.stroke);
    void label(String s, Offset o) {
      final tp = TextPainter(
        text: TextSpan(
          text: s,
          style: TextStyle(color: text, fontSize: 10, fontFamily: font),
        ),
        textDirection: TextDirection.ltr,
      )..layout(maxWidth: left - 4);
      tp.paint(canvas, o - Offset(tp.width, tp.height / 2));
    }

    label(_short(hi), Offset(left - 4, plot.top));
    label(_short(lo), Offset(left - 4, plot.bottom));
    label('${x0.toStringAsFixed(0)} s', Offset(plot.left + 24, plot.bottom + 8));
    canvas.save();
    canvas.clipRect(plot);
    for (var i = 0; i < series.length; i++) {
      final path = Path();
      var started = false;
      for (final p in series[i]) {
        if (!p.dy.isFinite) {
          started = false;
          continue;
        }
        final q = at(p);
        if (started) {
          path.lineTo(q.dx, q.dy);
        } else {
          path.moveTo(q.dx, q.dy);
          started = true;
        }
      }
      canvas.drawPath(
        path,
        Paint()
          ..color = colors[i % colors.length]
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.2,
      );
    }
    canvas.restore();
  }

  String _short(double v) =>
      v.abs() >= 1e5 || (v != 0 && v.abs() < 1e-2) ? v.toStringAsExponential(2) : v.toStringAsFixed(2);

  @override
  bool shouldRepaint(LinePainter old) => true;
}

/// A point a second for each device: the samples received in that second, and the reception and
/// the worst delay over it.
class ReceptionView extends StatelessWidget {
  const ReceptionView(this.model, {super.key});
  final CaptureModel model;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final devices = model.reception.keys.where(model.devices.contains).toList();
    if (devices.isEmpty) return const Center(child: Text('Connect a device: a point a second, for ten minutes.'));
    final now = devices.expand((d) => model.reception[d]!).fold<double>(0, (a, p) => math.max(a, p.at));
    final span = (now - 600, now);
    Widget chart(String title, double Function(ReceptionPoint p) y, {(double, double)? yRange}) => Padding(
      padding: const EdgeInsets.only(bottom: 10),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(title, style: theme.textTheme.labelLarge),
          SizedBox(
            height: 130,
            child: CustomPaint(
              size: Size.infinite,
              painter: LinePainter(
                series: [
                  for (final d in devices) [for (final p in model.reception[d]!) Offset(p.at, y(p))],
                ],
                colors: _palette,
                xRange: (span.$1, span.$2),
                yRange: yRange,
                grid: theme.colorScheme.outlineVariant,
                text: theme.colorScheme.onSurfaceVariant,
                font: theme.typography.black.bodySmall?.fontFamily,
              ),
            ),
          ),
        ],
      ),
    );
    return ListView(
      padding: const EdgeInsets.all(8),
      children: [
        Wrap(
          spacing: 12,
          children: [
            for (var i = 0; i < devices.length; i++)
              Text(
                devices[i].target.name,
                style: theme.textTheme.bodySmall?.copyWith(color: _palette[i % _palette.length]),
              ),
          ],
        ),
        const SizedBox(height: 6),
        chart('Samples received a second', (p) => p.samples.toDouble()),
        chart('Reception %', (p) => p.reception, yRange: (0, 100)),
        chart('Worst delay ms', (p) => p.worstDelayMs),
        Text('The last ${formatted(math.min(600, now), 0)} s.', style: theme.textTheme.bodySmall),
      ],
    );
  }
}
