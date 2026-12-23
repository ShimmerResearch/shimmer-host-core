// The clock drift (C ABI 50): how fast a device's clock runs against this host's, measured over a
// live link, as the core fits it.

import 'dart:ffi';

import 'package:ffi/ffi.dart';

import 'core.dart';
import 'errors.dart';
import 'native.dart';

final _finalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerClockDrift>)>>(
    shimmer_host_core_clock_drift_free,
  ).cast(),
);

/// What a reading showed when it was added (the C ABI's `SHIMMER_CLOCK_DRIFT_*`).
enum ClockDriftEventKind {
  /// One more reading in the series.
  reading(SHIMMER_CLOCK_DRIFT_READING),

  /// This host's wall clock was set: the series starts again from this reading.
  hostStep(SHIMMER_CLOCK_DRIFT_HOST_STEP),

  /// The device's clock stepped. The reading is in the series.
  deviceStep(SHIMMER_CLOCK_DRIFT_DEVICE_STEP);

  const ClockDriftEventKind(this.code);
  final int code;
}

/// What [ClockDriftMonitor.add] found.
final class ClockDriftEvent {
  const ClockDriftEvent(this.kind, this.stepS);

  final ClockDriftEventKind kind;

  /// How far this host's clock was set ([ClockDriftEventKind.hostStep]) or the device's stepped
  /// ([ClockDriftEventKind.deviceStep]), in seconds; 0 for a [ClockDriftEventKind.reading].
  final double stepS;
}

/// The device's clock read once.
final class ClockDriftReading {
  const ClockDriftReading(this.hostS, this.deviceS, this.roundTripMs, this.monotonicMs, this.offsetS);

  /// This host's wall clock at the middle of the read's round trip, in seconds since the Unix epoch.
  final double hostS;

  /// The device's clock as read, in seconds since the Unix epoch.
  final double deviceS;

  /// The read's round trip, in milliseconds.
  final double roundTripMs;

  /// This host's monotonic clock at the read, in milliseconds.
  final double monotonicMs;

  /// The device's clock less this host's, in seconds.
  final double offsetS;
}

/// The readings of one measurement of a device's clock against this host's, and what they show,
/// with no I/O and no clock (see the C header, "The clock drift"). The host reads the device's
/// clock every so often and gives each reading to [add], with its own wall clock at the middle of
/// the read's round trip and its monotonic clock. The fit ([ppm]) is the least-squares slope of
/// (device less host) against the host's time. Two things would spoil it, and [add] says which a
/// reading showed: this host's wall clock being set, which starts the series again from that
/// reading, and the device's clock stepping, which is counted with the reading kept. A host that
/// writes the device's clock calls [rebaseline].
final class ClockDriftMonitor implements Finalizable {
  /// A monitor with the core's thresholds: an offset that jumps by more than 1 s is the device's
  /// clock stepping, and this host's wall and monotonic clocks disagreeing by more than 0.5 s is
  /// its clock being set.
  ClockDriftMonitor() : this._(afterAbiCheck(() => shimmer_host_core_clock_drift_new()));

  /// A monitor with the host's own thresholds, both in seconds.
  ClockDriftMonitor.withThresholds({required double deviceStepS, required double hostStepS})
    : this._(afterAbiCheck(() => shimmer_host_core_clock_drift_new_with_thresholds(deviceStepS, hostStepS)));

  ClockDriftMonitor._(this._m) {
    if (_m == nullptr) throw StateError('the shimmer-host-core library could not make a clock-drift monitor');
    _finalizer.attach(this, _m.cast(), detach: this);
  }

  Pointer<ShimmerClockDrift> _m;

  /// Frees the core's monitor now. The object cannot be used afterwards.
  void dispose() {
    if (_m == nullptr) return;
    _finalizer.detach(this);
    shimmer_host_core_clock_drift_free(_m);
    _m = nullptr;
  }

  Pointer<ShimmerClockDrift> get _handle {
    if (_m == nullptr) throw StateError('this clock-drift monitor has been disposed of');
    return _m;
  }

  /// Adds a reading: this host's wall clock at the middle of the read's round trip ([hostS]) and
  /// the device's clock ([deviceS]), both in seconds since the Unix epoch; the round trip in
  /// milliseconds; and this host's monotonic clock in milliseconds. Returns what the reading
  /// showed.
  ClockDriftEvent add({
    required double hostS,
    required double deviceS,
    required double roundTripMs,
    required double monotonicMs,
  }) {
    final m = _handle;
    final kind = shimmer_host_core_clock_drift_add(m, hostS, deviceS, roundTripMs, monotonicMs);
    check(kind);
    return ClockDriftEvent(
      ClockDriftEventKind.values.firstWhere((k) => k.code == kind, orElse: () => throw UnknownEvent(kind)),
      shimmer_host_core_clock_drift_last_step_s(m),
    );
  }

  /// Drops the readings and keeps the step counts. For when the device's clock is written: the
  /// write moves the offset, so the fit must not run across it.
  void rebaseline() => check(shimmer_host_core_clock_drift_rebaseline(_handle));

  /// Drops the readings and both step counts: a new measurement.
  void reset() => check(shimmer_host_core_clock_drift_reset(_handle));

  /// The drift in ppm, positive for a device that runs fast; null until the series has two
  /// readings at different times.
  double? get ppm {
    final fit = shimmer_host_core_clock_drift_ppm(_handle);
    return fit.isNaN ? null : fit;
  }

  /// How long the series under way spans, in minutes; 0 with fewer than two readings.
  double get elapsedMinutes => shimmer_host_core_clock_drift_elapsed_minutes(_handle);

  /// How many times the device's clock stepped, over the whole measurement.
  int get deviceSteps => shimmer_host_core_clock_drift_device_steps(_handle);

  /// How many times this host's clock was set, over the whole measurement.
  int get hostSteps => shimmer_host_core_clock_drift_host_steps(_handle);

  /// The readings of the series under way, oldest first.
  List<ClockDriftReading> get readings {
    final m = _handle;
    return using((a) {
      final count = a<Uint32>();
      final out = <ClockDriftReading>[];
      final n = shimmer_host_core_clock_drift_reading_count(m);
      for (var i = 0; i < n; i++) {
        final v = doublesOf(shimmer_host_core_clock_drift_reading(m, i, count), count.value);
        if (v.length < 5) {
          throw StateError('the shimmer-host-core library gave ${v.length} values for a clock-drift reading, not 5');
        }
        out.add(ClockDriftReading(v[0], v[1], v[2], v[3], v[4]));
      }
      return out;
    });
  }

  /// The series under way as the rows of a CSV file, without line endings. [metadata] comes first,
  /// a `# name: value` row each in its order, so that a saved file says what it came from; a
  /// value's line breaks become one space. Then the names
  /// (`host_iso,host_unix_s,device_unix_s,offset_s,rtt_ms,perf_monotonic_s`), then a row per
  /// reading.
  List<String> csvRows({Map<String, Object> metadata = const {}}) {
    final m = _handle;
    return using((a) {
      final rows = <String>[];
      for (final entry in metadata.entries) {
        final row = string(
          shimmer_host_core_clock_drift_csv_metadata_row(
            m,
            stringIn(a, _text(entry.key)),
            stringIn(a, _text(entry.value.toString())),
          ),
        );
        if (row == null) {
          throw StateError("the shimmer-host-core library gave no row for a clock-drift CSV's metadata");
        }
        rows.add(row);
      }
      for (var index = 0; ; index++) {
        final row = string(shimmer_host_core_clock_drift_csv_row(m, index));
        if (row == null) break;
        rows.add(row);
      }
      return rows;
    });
  }
}

/// A name or a value as the core takes it: no NUL, which would end it early.
String _text(String value) => value.replaceAll('\x00', ' ');
