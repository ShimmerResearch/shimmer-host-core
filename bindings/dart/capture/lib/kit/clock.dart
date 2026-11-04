// The device's clock against this host's (bindings/CAPTURE.md): one reading, and the drift measured
// over many, fitted by least squares.

import 'recording.dart';

/// The device's clock read once, with this host's at the middle of the round trip.
final class ClockReading {
  ClockReading({required this.deviceMs, required double sentMs, required double backMs})
    : hostMs = (sentMs + backMs) / 2,
      roundTripMs = backMs - sentMs;

  /// The device's clock, in milliseconds since the Unix epoch (UTC).
  final double deviceMs;

  /// This host's, at the middle of the round trip.
  final double hostMs;
  final double roundTripMs;

  /// The device's clock less this host's.
  double get offsetMs => deviceMs - hostMs;
}

final class DriftSample {
  const DriftSample(this.reading, this.fit);
  final ClockReading reading;

  /// Which fit it belongs to, from 0.
  final int fit;
}

/// How fast the device's clock runs against this host's: readings over time, and the least-squares
/// slope of their offsets. A step in this host's own clock (NTP setting it) starts a new fit.
final class ClockDrift {
  ClockDrift({DateTime? startedAt}) : startedAt = startedAt ?? DateTime.now();

  final DateTime startedAt;
  final List<DriftSample> samples = [];
  int fit = 0;

  /// This host's wall clock less its monotonic one, at the last sample.
  double? _base;

  /// Adds a reading. [wallMinusMonotonicMs] is this host's wall clock less its monotonic clock now:
  /// when it moves by more than a second, the wall clock was set, and a new fit starts. The step,
  /// if there was one.
  double? add(ClockReading reading, double wallMinusMonotonicMs) {
    double? step;
    final base = _base;
    if (base != null && (wallMinusMonotonicMs - base).abs() > 1000) {
      step = wallMinusMonotonicMs - base;
      fit++;
    }
    _base = wallMinusMonotonicMs;
    samples.add(DriftSample(reading, fit));
    return step;
  }

  /// The samples of the fit under way.
  List<DriftSample> get current => samples.where((s) => s.fit == fit).toList();

  /// The slope of offset against this host's time, a fraction (1e-6 is 1 ppm); NaN under 3 samples.
  double get slope {
    final points = current.map((s) => (x: s.reading.hostMs, y: s.reading.offsetMs)).toList();
    if (points.length < 3) return double.nan;
    final n = points.length;
    final mx = points.fold<double>(0, (a, p) => a + p.x) / n;
    final my = points.fold<double>(0, (a, p) => a + p.y) / n;
    final sxx = points.fold<double>(0, (a, p) => a + (p.x - mx) * (p.x - mx));
    final sxy = points.fold<double>(0, (a, p) => a + (p.x - mx) * (p.y - my));
    return sxx > 0 ? sxy / sxx : double.nan;
  }

  /// Over how long the fit under way has measured, in seconds.
  double get seconds {
    final c = current;
    return c.isEmpty ? 0 : (c.last.reading.hostMs - c.first.reading.hostMs) / 1000;
  }

  /// A row of names, then a row per sample.
  String csv() {
    final lines = ['host_ms,device_ms,round_trip_ms,offset_ms,fit'];
    for (final s in samples) {
      final r = s.reading;
      lines.add('${[r.hostMs, r.deviceMs, r.roundTripMs, r.offsetMs].map(csvNumber).join(',')},${s.fit + 1}');
    }
    return '${lines.join('\n')}\n';
  }
}

/// A clock difference: "+1.234 s", or past a minute "-31 d 14:16:14.931".
String clockDifference(double ms) {
  final sign = ms >= 0 ? '+' : '-';
  final a = ms.abs() / 1000;
  if (a < 60) return '$sign${a.toStringAsFixed(3)} s';
  final d = a ~/ 86400;
  final h = (a % 86400) ~/ 3600;
  final m = (a % 3600) ~/ 60;
  final s = a % 60;
  return '$sign${d > 0 ? '$d d ' : ''}$h:${m.toString().padLeft(2, '0')}:${s.toStringAsFixed(3).padLeft(6, '0')}';
}
