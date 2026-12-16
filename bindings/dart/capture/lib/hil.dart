// Physical BLE HIL for the Dart binding (hil/SPEC.md): smoke.quick and link.reconnect_loop. Run as
// a macOS Flutter app so universal_ble gets the platform's CoreBluetooth implementation and
// Bluetooth permission. Writes hil/out/<time>-dart/report.json.

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;

import 'package:flutter/widgets.dart' show WidgetsFlutterBinding;
import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:shimmer_host_core_ble/shimmer_host_core_ble.dart';

const _quickSeconds = 5;
const _cycleSeconds = 5;
const _cycles = 5;
// The rest between two links, as every runner rests (hil/SPEC.md; the Python HIL's SETTLE_S).
const _rest = Duration(seconds: 8);

void main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final unitSuffix = const String.fromEnvironment('HIL_UNIT');
  final selectedItems = const String.fromEnvironment(
    'HIL_ITEMS',
    defaultValue: 'smoke.quick,link.reconnect_loop',
  ).split(',').map((s) => s.trim()).where((s) => s.isNotEmpty).toSet();
  if (unitSuffix.isEmpty) {
    stderr.writeln('Set --dart-define=HIL_UNIT=2F31 or BE69.');
    exit(2);
  }

  final started = DateTime.now();
  final results = <Map<String, Object?>>[];
  String? identity;
  String? unitName;
  final root = _checkoutRoot();
  if (root == null) {
    stderr.writeln('Cannot find the checkout (hil/SPEC.md) above ${Directory.current.path} or '
        '${Platform.resolvedExecutable}: set --dart-define=HIL_ROOT=<the checkout>.');
    exit(2);
  }

  try {
    if (!await BleScanner.ready()) throw StateError('Bluetooth is not powered on or permission was denied');
    final scanner = BleScanner();
    final found = Completer<FoundShimmer>();
    final FoundShimmer device;
    try {
      await scanner.start((device) {
        if (device.name.toUpperCase().contains(unitSuffix.toUpperCase()) && !found.isCompleted) {
          found.complete(device);
        }
      });
      device = await found.future.timeout(
        const Duration(seconds: 30),
        onTimeout: () {
          throw TimeoutException('no Shimmer matching $unitSuffix found within 30 s');
        },
      );
    } finally {
      await scanner.stop();
    }
    unitName = device.name;
    stdout.writeln('Found $unitName; running ${selectedItems.join(', ')}');

    // A link opens only _rest after this run last closed one.
    DateTime? lastLinkClosed;
    Future<void> rest() async {
      final since = lastLinkClosed == null ? _rest : DateTime.now().difference(lastLinkClosed);
      if (since < _rest) await Future<void>.delayed(_rest - since);
    }

    Future<LiveHost> connect() async {
      final host = LiveHost(device);
      try {
        await host.start();
      } catch (_) {
        await host.close();
        rethrow;
      }
      identity ??= host.identity;
      if (host.identity == null) throw StateError('handshake reached READY without an identity');
      stdout.writeln('READY: ${host.identity} (${host.linkDescription})');
      return host;
    }

    if (selectedItems.contains('smoke.quick')) {
      // hil/SPEC.md: one link, two streams. Reconnecting is link.reconnect_loop's question.
      final notes = <String>[];
      final problems = <String>[];
      LiveHost? host;
      try {
        await rest();
        host = await connect();
        final battery = await host.session.readBattery();
        notes.add('$identity; battery ${battery.volts.toStringAsFixed(2)} V');
        if (battery.volts < 3.0 || battery.volts > 4.5) {
          problems.add('battery ${battery.volts.toStringAsFixed(2)} V outside 3.0-4.5 V');
        }
        for (var number = 1; number <= 2; number++) {
          final stream = await host.stream(_quickSeconds);
          notes.add('stream $number: ${stream.summary}');
          problems.addAll(stream
              .problems(samplingRate: host.samplingRate, maxLossPercent: 20, maxSilenceSeconds: 2)
              .map((p) => 'stream $number: $p'));
        }
      } catch (error) {
        problems.add('$error');
      } finally {
        await host?.close();
      }
      final status = problems.isEmpty ? 'pass' : 'fail';
      final note = [...problems, ...notes].join('; ');
      results.add(_result('smoke.quick', status, '$unitName ble: $note'));
      stdout.writeln('${status.toUpperCase()} smoke.quick: $note');
      lastLinkClosed = DateTime.now();
    }

    if (selectedItems.contains('link.reconnect_loop')) {
      final notes = <String>[];
      var status = 'pass';
      for (var cycle = 1; cycle <= _cycles; cycle++) {
        LiveHost? host;
        try {
          await rest();
          host = await connect();
          final stream = await host.stream(_cycleSeconds);
          notes.add('cycle $cycle: ${stream.summary}');
          final problems = stream.problems(
            samplingRate: host.samplingRate,
            maxLossPercent: 1,
            maxSilenceSeconds: 1,
            accelToleranceMs2: 1,
          );
          if (problems.isNotEmpty) throw StateError(problems.join('; '));
          await host.close();
          host = null;
          lastLinkClosed = DateTime.now();
        } catch (error) {
          status = 'fail';
          notes.add('cycle $cycle of $_cycles: $error');
          break;
        } finally {
          if (host != null) {
            await host.close();
            lastLinkClosed = DateTime.now();
          }
        }
      }
      results.add(_result('link.reconnect_loop', status, '$unitName ble: ${notes.join('; ')}'));
      stdout.writeln('${status.toUpperCase()} link.reconnect_loop: ${notes.join('; ')}');
    }
  } catch (error) {
    results.add(_result('setup', 'fail', '$unitSuffix ble: $error'));
    stderr.writeln('FAIL setup: $error');
  }

  final stamp = started
      .toLocal()
      .toIso8601String()
      .replaceAll(RegExp(r'[-:]'), '')
      .replaceFirst('T', '-')
      .substring(0, 15);
  final out = Directory('$root/hil/out/$stamp-dart');
  final report = {
    'schema': 'shimmer-host-core-hil-report/1',
    'kind': 'automated',
    'binding': 'dart',
    'subject': 'shimmer-host-core: Dart BLE',
    'commit': await _gitHead(root),
    'library': {'version': libraryVersion(), 'abi': libraryAbiVersion()},
    'os': '${Platform.operatingSystem} ${Platform.operatingSystemVersion}',
    // Never the host's name or the user's: hil/SPEC.md.
    'bench': 'unnamed',
    'operator': '',
    'created': DateTime.now().toUtc().toIso8601String().replaceFirst(RegExp(r'\.\d+Z$'), 'Z'),
    'duration_s': DateTime.now().difference(started).inSeconds,
    'units': [
      {
        'name': unitName ?? unitSuffix,
        'platform': unitName?.startsWith('Shimmer3R') == true ? 'shimmer3r' : 'shimmer3',
        'transports': ['ble'],
        'identity': identity,
      },
    ],
    'results': results,
  };
  final reportFile = File('${out.path}/report.json');
  try {
    await out.create(recursive: true);
    await reportFile.writeAsString('${const JsonEncoder.withIndent('  ').convert(report)}\n');
  } catch (error) {
    // An app left running is a bench left busy: say why, and end.
    stderr.writeln('FAIL the report was not written to ${reportFile.path}: $error');
    exit(1);
  }
  stdout.writeln('Report: ${reportFile.path}');
  exit(results.any((r) => r['status'] == 'fail') ? 1 : 0);
}

/// The checkout the report goes into (`hil/out`): `--dart-define=HIL_ROOT` if given, else the first
/// folder holding `hil/SPEC.md` above the working directory or above the app's own executable. Run
/// with `flutter run` the working directory is this package's; opened as an app it is `/`, while the
/// build stays inside the checkout.
String? _checkoutRoot() {
  const given = String.fromEnvironment('HIL_ROOT');
  if (given.isNotEmpty) return given;
  for (final start in [Directory.current, File(Platform.resolvedExecutable).parent]) {
    for (Directory? d = start.absolute; d != null; d = d.parent.path == d.path ? null : d.parent) {
      if (File('${d.path}/hil/SPEC.md').existsSync()) return d.path;
    }
  }
  return null;
}

Map<String, Object?> _result(String id, String status, String note) => {
  'id': id,
  'status': status,
  'runs': 1,
  'note': note.length > 2000 ? note.substring(0, 2000) : note,
};

/// The checkout's commit, with `+dirty` when tracked files have uncommitted changes (hil/SPEC.md).
Future<String> _gitHead(String root) async {
  try {
    final head = await Process.run('git', ['-C', root, 'rev-parse', 'HEAD']);
    final status = await Process.run('git', ['-C', root, 'status', '--porcelain', '--untracked-files=no']);
    if (head.exitCode != 0 || status.exitCode != 0) return 'unknown';
    return (head.stdout as String).trim() + ((status.stdout as String).trim().isEmpty ? '' : '+dirty');
  } catch (_) {
    return 'unknown';
  }
}

final class LiveHost {
  LiveHost(this.device) {
    session = ShimmerSession(
      BleLink(device.id, name: device.name),
      onEvent: (event, _) {
        if (event.type == EventType.discarded) discarded++;
        if (event.type == EventType.error) errors.add(event.message ?? 'protocol error');
      },
      onSample: _sample,
    );
  }

  final FoundShimmer device;
  late final ShimmerSession session;
  final Stopwatch _clock = Stopwatch()..start();
  final List<int> _arrivalsMs = [];
  final List<double> _timestamps = [];
  final List<double> _accelMagnitude = [];
  final List<String> errors = [];
  var discarded = 0;
  var _collect = false;
  int? _timestampIndex;
  List<int>? _accelIndices;

  String? get identity => session.identity;
  String get linkDescription => session.link.description;

  Future<void> start() => session.start();

  void _sample(List<double> values, ShimmerSession s) {
    if (!_collect || s.state != State.streaming) return;
    final ti = _timestampIndex ??= s.protocol.channelIndex('Timestamp');
    final ai = _accelIndices ??= _findAccel(s);
    if (ti != null && ti < values.length && values[ti].isFinite) _timestamps.add(values[ti]);
    if (ai != null && ai.every((i) => i < values.length && values[i].isFinite)) {
      _accelMagnitude.add(math.sqrt(ai.fold<double>(0, (sum, i) => sum + values[i] * values[i])));
    }
    _arrivalsMs.add(_clock.elapsedMilliseconds);
  }

  List<int>? _findAccel(ShimmerSession s) {
    for (final kind in ['LN', 'WR']) {
      final indices = ['X', 'Y', 'Z'].map((axis) => s.protocol.channelIndex('Accel_${kind}_$axis')).toList();
      if (indices.every((i) => i != null)) return indices.cast<int>();
    }
    return null;
  }

  Future<StreamStats> stream(int seconds) async {
    _arrivalsMs.clear();
    _timestamps.clear();
    _accelMagnitude.clear();
    errors.clear();
    discarded = 0;
    _collect = true;
    await session.startStreaming();
    await Future<void>.delayed(Duration(seconds: seconds));
    _collect = false;
    final stats = StreamStats(
      samples: _timestamps.length,
      samplingRate: session.samplingRate,
      missing: _missing(samplingRate: session.samplingRate, timestamps: _timestamps),
      measuredHz: _measuredRate(_timestamps),
      longestSilenceSeconds: _longestSilence(_arrivalsMs),
      accelMagnitude: _accelMagnitude.isEmpty ? null : _accelMagnitude.reduce((a, b) => a + b) / _accelMagnitude.length,
      discarded: discarded,
      errors: List.of(errors),
      readyAfterStop: false,
    );
    try {
      await session.stopStreaming();
      return stats.copy(readyAfterStop: session.state == State.ready);
    } catch (error) {
      throw StopFailure(error, stats);
    }
  }

  double get samplingRate => session.samplingRate;

  Future<void> close() => session.close();
}

int _missing({required double samplingRate, required List<double> timestamps}) {
  if (samplingRate <= 0 || timestamps.length < 2) return 0;
  final periodMs = 1000 / samplingRate;
  var missing = 0;
  for (var i = 1; i < timestamps.length; i++) {
    final steps = ((timestamps[i] - timestamps[i - 1]) / periodMs).round();
    if (steps > 1) missing += steps - 1;
  }
  return missing;
}

/// The rate the unit's timestamps give: over their median step, as hil/SPEC.md measures it.
double? _measuredRate(List<double> timestamps) {
  if (timestamps.length < 2) return null;
  final steps = [for (var i = 1; i < timestamps.length; i++) timestamps[i] - timestamps[i - 1]]..sort();
  final m = steps.length ~/ 2;
  final median = steps.length.isOdd ? steps[m] : (steps[m - 1] + steps[m]) / 2;
  return median > 0 ? 1000 / median : null;
}

double _longestSilence(List<int> arrivalsMs) {
  var longest = 0;
  for (var i = 1; i < arrivalsMs.length; i++) {
    longest = math.max(longest, arrivalsMs[i] - arrivalsMs[i - 1]);
  }
  return longest / 1000;
}

final class StreamStats {
  const StreamStats({
    required this.samples,
    required this.samplingRate,
    required this.missing,
    required this.measuredHz,
    required this.longestSilenceSeconds,
    required this.accelMagnitude,
    required this.discarded,
    required this.errors,
    required this.readyAfterStop,
  });

  final int samples;
  final double samplingRate;
  final int missing;
  final double? measuredHz;
  final double longestSilenceSeconds;
  final double? accelMagnitude;
  final int discarded;
  final List<String> errors;
  final bool readyAfterStop;

  StreamStats copy({bool? readyAfterStop}) => StreamStats(
    samples: samples,
    samplingRate: samplingRate,
    missing: missing,
    measuredHz: measuredHz,
    longestSilenceSeconds: longestSilenceSeconds,
    accelMagnitude: accelMagnitude,
    discarded: discarded,
    errors: errors,
    readyAfterStop: readyAfterStop ?? this.readyAfterStop,
  );

  String get summary =>
      '$samples samples, $missing missing (${samples + missing == 0 ? 0 : (100 * missing / (samples + missing)).toStringAsFixed(2)} %), '
      '${measuredHz?.toStringAsFixed(3) ?? 'unknown'} Hz measured, longest silence ${(longestSilenceSeconds * 1000).round()} ms'
      '${accelMagnitude == null ? '' : ', accel ${accelMagnitude!.toStringAsFixed(2)} m/s^2'}'
      '${discarded == 0 ? '' : ', $discarded discarded'}';

  List<String> problems({
    required double samplingRate,
    required double maxLossPercent,
    required double maxSilenceSeconds,
    double? accelToleranceMs2,
  }) {
    final problems = <String>[];
    final loss = samples + missing == 0 ? 100.0 : 100 * missing / (samples + missing);
    if (samples == 0) problems.add('no samples received');
    if (loss > maxLossPercent) problems.add('${loss.toStringAsFixed(2)}% sample loss');
    final rate = measuredHz;
    if (rate == null || (rate - samplingRate).abs() > samplingRate * 0.01) {
      problems.add(
        'measured rate ${rate?.toStringAsFixed(3) ?? 'unknown'} Hz outside 1% of ${samplingRate.toStringAsFixed(3)} Hz',
      );
    }
    if (longestSilenceSeconds > maxSilenceSeconds) {
      problems.add('silence ${longestSilenceSeconds.toStringAsFixed(2)} s');
    }
    if (accelToleranceMs2 != null && accelMagnitude != null && (accelMagnitude! - 9.80665).abs() > accelToleranceMs2) {
      problems.add('accel ${accelMagnitude!.toStringAsFixed(2)} m/s^2 outside tolerance');
    }
    if (discarded > 0) problems.add('$discarded discarded');
    problems.addAll(errors);
    if (!readyAfterStop) problems.add('stop did not return READY');
    return problems;
  }
}

final class StopFailure implements Exception {
  StopFailure(this.cause, this.stream);
  final Object cause;
  final StreamStats stream;

  @override
  String toString() => '$cause; ${stream.summary}';
}
