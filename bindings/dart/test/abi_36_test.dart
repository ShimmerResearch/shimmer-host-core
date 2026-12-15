// The calls of C ABI 36 through the Dart binding, beyond what the traces replay: the docked
// device's calibrations, their warnings and the bytes its firmware rewrites, after the
// dock_calibrations_shimmer3r and dock_calibration_warning_stale_ln_accel_default traces' connections.

import 'dart:io';

import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

const traces = '../../conformance/traces';

/// A dock connected to the device a dock trace records: its connect, then each reply it read.
DockProtocol docked(String name) {
  final d = DockProtocol();
  for (final line in File('$traces/$name.trace').readAsLinesSync()) {
    final f = line.split('\t');
    if (f[0] != 'call') continue;
    final m = int.parse(f[2]), w = int.parse(f[3]);
    if (f[1] == 'connect') d.connect(monotonicMs: m, wallMs: w);
    if (f[1] == 'receive') d.receive(bytes(f[4]), monotonicMs: m, wallMs: w);
  }
  expect(d.state, State.ready);
  return d;
}

void main() {
  test('none before the configuration is read', () {
    final d = DockProtocol();
    expect(d.calibrations, isEmpty);
    expect(d.calibrationWarnings, isEmpty);
    expect(d.configRewrittenRanges, isEmpty);
    d.dispose();
  });

  test('the configuration blocks over the defaults, and the bytes the firmware rewrites', () {
    final d = docked('dock_calibrations_shimmer3r');
    expect(d.calibrations, isNotEmpty);
    expect(d.calibrations.any((c) => c.sensor == 'gyro' && c.rangeLabel == '+/- 250dps'), isTrue);
    expect(d.calibrationWarnings, isEmpty);
    expect(
      [for (final r in d.configRewrittenRanges) [r.start, r.length, r.mask]],
      [
        [224, 6, 0xFF],
        [230, 1, 0x01],
      ],
    );
    d.dispose();
  });

  test("the recorded Shimmer3's pre-2025 low-noise accel default is warned of", () {
    final d = docked('dock_calibration_warning_stale_ln_accel_default');
    expect([for (final w in d.calibrationWarnings) w.key], ['stale_ln_accel_default']);
    d.dispose();
  });
}
