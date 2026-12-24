// The calls of C ABI 50 through the Dart binding: the clock-drift monitor. The fit, this host's
// clock being set and the device's clock stepping, a new baseline and a reset, the readings, and
// their CSV rows. The same checks as the library's own tests of its C ABI.

import 'dart:io';

import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:test/test.dart';

/// 2025-06-15T15:06:40Z.
const t0 = 1750000000.0;
const names = 'host_iso,host_unix_s,device_unix_s,offset_s,rtt_ms,perf_monotonic_s';

/// [n] readings every [everyS] seconds from [t0], of a device whose clock runs [ppm] fast.
void feed(ClockDriftMonitor drift, int n, double ppm, {double everyS = 300.0}) {
  for (var i = 0; i < n; i++) {
    final since = i * everyS;
    drift.add(
      hostS: t0 + since,
      deviceS: t0 + since + ppm / 1e6 * since,
      roundTripMs: 40.0,
      monotonicMs: since * 1000.0,
    );
  }
}

void main() {
  group('C ABI 50', () {
    test("the binding is at the library's ABI and its codes are the header's", () {
      final header = File('../../include/shimmer_host_core.h').readAsStringSync();
      final define = RegExp(r'^#define (\w+)\s+(\d+)\b', multiLine: true);
      final defined = {for (final m in define.allMatches(header)) m[1]!: int.parse(m[2]!)};
      expect(defined['SHIMMER_HOST_CORE_ABI_VERSION'], 53);
      expect(bindingAbiVersion, 53);
      expect(libraryAbiVersion(), 53);
      final codes = {
        for (final entry in defined.entries)
          if (entry.key.startsWith('SHIMMER_CLOCK_DRIFT_')) entry.key: entry.value,
      };
      expect(codes, {
        'SHIMMER_CLOCK_DRIFT_READING': ClockDriftEventKind.reading.code,
        'SHIMMER_CLOCK_DRIFT_HOST_STEP': ClockDriftEventKind.hostStep.code,
        'SHIMMER_CLOCK_DRIFT_DEVICE_STEP': ClockDriftEventKind.deviceStep.code,
      });
      expect(ClockDriftEventKind.values, hasLength(codes.length));
      // Every call the header declares for the monitor is one the binding declares, and no other.
      final monitorCall = RegExp(r'\bshimmer_host_core_clock_drift_\w+');
      final declared = {for (final m in monitorCall.allMatches(header)) m[0]!};
      final bindings = File('lib/src/native.dart').readAsStringSync();
      expect({for (final m in monitorCall.allMatches(bindings)) m[0]!}, declared);
      expect(declared, hasLength(15));
    });

    test('the fit recovers the rate a device drifts at', () {
      final drift = ClockDriftMonitor();
      expect(drift.ppm, isNull);
      expect(drift.elapsedMinutes, 0);
      feed(drift, 1, 100.0);
      expect(drift.ppm, isNull);
      drift.reset();
      feed(drift, 12, 49.4);
      expect(drift.ppm, closeTo(49.4, 0.0005));
      expect((drift.deviceSteps, drift.hostSteps), (0, 0));
      expect(drift.elapsedMinutes, closeTo(55.0, 55e-6));
      drift.dispose();
    });

    test("a wall clock jump is this host's and starts the series again", () {
      final drift = ClockDriftMonitor();
      feed(drift, 5, 1000.0);
      final last = drift.readings.last;
      // This host's clock is set back 1.4 s while its monotonic clock runs the usual 300 s.
      final event = drift.add(
        hostS: last.hostS + 300 - 1.4,
        deviceS: last.deviceS + 300,
        roundTripMs: 40.0,
        monotonicMs: last.monotonicMs + 300000,
      );
      expect(event.kind, ClockDriftEventKind.hostStep);
      expect(event.stepS, closeTo(-1.4, 1e-6));
      expect((drift.hostSteps, drift.deviceSteps), (1, 0));
      expect(drift.readings, hasLength(1));
      expect(drift.ppm, isNull);
      drift.dispose();
    });

    test('a device clock step is counted and stays in the series', () {
      final drift = ClockDriftMonitor();
      feed(drift, 3, 0.0);
      var last = drift.readings.last;
      var event = drift.add(
        hostS: last.hostS + 300,
        deviceS: last.deviceS + 300 + 2.5,
        roundTripMs: 40.0,
        monotonicMs: last.monotonicMs + 300000,
      );
      expect(event.kind, ClockDriftEventKind.deviceStep);
      expect(event.stepS, closeTo(2.5, 1e-6));
      expect((drift.deviceSteps, drift.hostSteps), (1, 0));
      expect(drift.readings, hasLength(4));
      // A plain reading after it: no step.
      last = drift.readings.last;
      event = drift.add(
        hostS: last.hostS + 300,
        deviceS: last.deviceS + 300,
        roundTripMs: 40.0,
        monotonicMs: last.monotonicMs + 300000,
      );
      expect(event.kind, ClockDriftEventKind.reading);
      expect(event.stepS, 0.0);
      drift.dispose();
    });

    test('a new baseline keeps the step counts and a reset clears them', () {
      final drift = ClockDriftMonitor();
      feed(drift, 3, 0.0);
      final last = drift.readings.last;
      drift.add(
        hostS: last.hostS + 300,
        deviceS: last.deviceS + 302.5,
        roundTripMs: 40.0,
        monotonicMs: last.monotonicMs + 300000,
      );
      drift.rebaseline();
      expect(drift.readings, isEmpty);
      expect(drift.deviceSteps, 1);
      // The first reading after it is never a step, though the offset has moved.
      final event = drift.add(hostS: t0 + 5000, deviceS: t0 + 9000, roundTripMs: 40.0, monotonicMs: 5000000);
      expect(event.kind, ClockDriftEventKind.reading);
      drift.reset();
      expect(drift.readings, isEmpty);
      expect((drift.deviceSteps, drift.hostSteps), (0, 0));
      drift.dispose();
    });

    test("a host's own thresholds", () {
      // One threshold alone, which other bindings refuse, cannot be written here: the constructor
      // requires both.
      var drift = ClockDriftMonitor.withThresholds(deviceStepS: 0.25, hostStepS: 0.125);
      drift.add(hostS: 1024.0, deviceS: 1024.0, roundTripMs: 40.0, monotonicMs: 0.0);
      // Half a second on the device's clock, which the library's own threshold lets through.
      expect(
        drift.add(hostS: 1088.0, deviceS: 1088.5, roundTripMs: 40.0, monotonicMs: 64000.0).kind,
        ClockDriftEventKind.deviceStep,
      );
      expect(
        drift.add(hostS: 1152.25, deviceS: 1152.5, roundTripMs: 40.0, monotonicMs: 128000.0).kind,
        ClockDriftEventKind.hostStep,
      );
      drift.dispose();
      drift = ClockDriftMonitor();
      drift.add(hostS: 1024.0, deviceS: 1024.0, roundTripMs: 40.0, monotonicMs: 0.0);
      expect(
        drift.add(hostS: 1088.0, deviceS: 1088.5, roundTripMs: 40.0, monotonicMs: 64000.0).kind,
        ClockDriftEventKind.reading,
      );
      drift.dispose();
    });

    test('the readings and their CSV rows', () {
      final drift = ClockDriftMonitor();
      expect(drift.csvRows(), [names]);
      feed(drift, 2, 100.0);
      final first = drift.readings[0];
      expect(
        [first.hostS, first.deviceS, first.roundTripMs, first.monotonicMs, first.offsetS],
        [t0, t0, 40.0, 0.0, 0.0],
      );
      final second = drift.readings[1];
      expect([second.hostS, second.roundTripMs, second.monotonicMs], [t0 + 300, 40.0, 300000.0]);
      expect(second.offsetS, closeTo(0.03, 1e-6));
      expect(drift.csvRows(), [
        names,
        '2025-06-15T15:06:40.000Z,1750000000.000,1750000000.00000,0.000,40,0.000',
        '2025-06-15T15:11:40.000Z,1750000300.000,1750000300.03000,0.030,40,300.000',
      ]);
      final rows = drift.csvRows(
        metadata: {'device': 'Shimmer3R 95BC', 'transport': 'ble', 'ppm_fit': 42.1, 'note': '  line1\r\nline2  '},
      );
      expect(rows.sublist(0, 5), [
        '# device: Shimmer3R 95BC',
        '# transport: ble',
        '# ppm_fit: 42.1',
        '# note: line1 line2',
        names,
      ]);
      expect(rows, hasLength(7));
      drift.dispose();
    });

    test('a disposed monitor throws', () {
      final drift = ClockDriftMonitor();
      drift.dispose();
      drift.dispose();
      expect(
        () => drift.add(hostS: t0, deviceS: t0, roundTripMs: 40.0, monotonicMs: 0.0),
        throwsStateError,
        reason: 'a disposed monitor says so',
      );
      expect(() => drift.ppm, throwsStateError);
    });
  });
}
