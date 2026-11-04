// Shimmer Capture's state and commands (bindings/CAPTURE.md), with no UI: the devices found and
// connected, their figures, the Reception chart's points and the event log. The window shows it and
// sends it commands; the no-hardware check drives a device the same way.

import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:shimmer_logandstream/shimmer_logandstream.dart';
import 'package:shimmer_logandstream_ble/shimmer_logandstream_ble.dart';

import 'device.dart';
import 'event_log.dart';
import 'figures.dart';
import 'names_card.dart';
import 'recorded.dart';
import 'sd_card.dart';

final class CaptureModel extends ChangeNotifier {
  CaptureModel({required this.loadTrace, required this.folder, this.ble = true}) {
    say(
      LogLevel.info,
      '${Platform.operatingSystem} ${Platform.operatingSystemVersion}, '
      'shimmer-logandstream ${libraryVersion()} (ABI ${libraryAbiVersion()})',
    );
    _timers = [
      Timer.periodic(const Duration(milliseconds: 250), (_) => notifyListeners()),
      Timer.periodic(const Duration(seconds: 1), (_) => _endWindows()),
    ];
  }

  /// Reads a recorded trace by its name.
  final Future<String> Function(String name) loadTrace;

  /// Where recordings and the app's other files go.
  Directory folder;

  /// Whether BLE is offered (not in a test).
  final bool ble;

  static const samplingRates = [51.2, 102.4, 128.0, 204.8, 256.0, 512.0, 1024.0];
  static const dataRateSeconds = [5, 10, 30];
  static const driftSeconds = [1.0, 10.0, 30.0, 60.0];

  /// The Reception chart's length: ten minutes at a point a second.
  static const receptionPoints = 600;

  late final Target recorded = Target(
    'recorded',
    'Shimmer3R (recorded)',
    Transport.recorded,
    () => recordedSensor(loadTrace),
  );

  /// Devices found by a scan.
  final Map<String, Target> _found = {};
  final List<Device> devices = [];
  final Map<Device, List<ReceptionPoint>> reception = {};
  final List<LogEntry> log = [];
  final BleScanner _scanner = BleScanner();
  bool scanning = false;
  String findStatus = 'Scan for Shimmers over BLE, or connect the recorded sensor.';

  /// The device chosen, by its target's id: the device panel, the commands and the plot are its.
  String? chosen;
  late final List<Timer> _timers;
  final _sdCards = <String, SdCard>{};
  final _namesCards = <Device, NamesCard>{};

  /// The devices to list: the recorded sensor, those found, and those connected that a scan no
  /// longer finds (a BLE device stops advertising once connected).
  List<Target> get targets => [
    recorded,
    ..._found.values,
    for (final d in devices)
      if (d.target.id != recorded.id && !_found.containsKey(d.target.id)) d.target,
  ];

  Target? get chosenTarget => targets.where((t) => t.id == chosen).firstOrNull;
  Device? deviceFor(String? id) => devices.where((d) => d.target.id == id).lastOrNull;
  Device? get selected => deviceFor(chosen);

  void choose(String? id) {
    chosen = id;
    notifyListeners();
  }

  NamesCard namesCard(Device d) => _namesCards.putIfAbsent(d, () => NamesCard(d, onChange: notifyListeners));

  /// The device's SD card view, kept across its reconnections to resume a download.
  SdCard sdCard(Device d) {
    final card = _sdCards.putIfAbsent(d.target.id, () => SdCard(d, onChange: notifyListeners));
    card.attach(d);
    return card;
  }

  // Finding devices

  Future<void> scan({Duration seconds = const Duration(seconds: 8)}) async {
    if (scanning || !ble) return;
    scanning = true;
    findStatus = 'Scanning for BLE for ${seconds.inSeconds} s...';
    notifyListeners();
    try {
      if (!await BleScanner.ready()) {
        findStatus = 'Bluetooth is off, or this app may not use it.';
        say(LogLevel.warning, findStatus);
        return;
      }
      await _scanner.start((s) {
        if (!_found.containsKey(s.id)) {
          _found[s.id] = Target(s.id, s.name, Transport.ble, () async => BleLink(s.id, name: s.name));
          notifyListeners();
        }
      });
      await Future<void>.delayed(seconds);
      findStatus = 'BLE: ${_found.length} Shimmer(s) found.';
    } catch (e) {
      findStatus = 'BLE scan failed: $e';
      say(LogLevel.error, findStatus);
    } finally {
      await _scanner.stop();
      scanning = false;
      notifyListeners();
    }
  }

  // Devices

  /// Connects a device found; it gets a row of its own, and is chosen. A device is connected once:
  /// one already connected, or connecting, is only chosen, since a second link to it would put two
  /// protocols on one device; one whose session ended is connected again in its row's place.
  Device connect(Target target) {
    chosen = target.id;
    final live = devices.where((d) => d.target.id == target.id && !d.f.ended).firstOrNull;
    if (live != null) {
      _append(LogEntry(target.name, LogLevel.info, 'already connected'));
      notifyListeners();
      return live;
    }
    _drop((d) => d.target.id == target.id);
    final d = Device(target, onChange: notifyListeners, onLog: _append);
    devices.add(d);
    unawaited(d.connect().catchError((_) {}));
    notifyListeners();
    return d;
  }

  Future<void> disconnect(Device d) => d.disconnect();

  void startAll() {
    for (final d in devices) {
      if (d.figures().ready) unawaited(d.startStreaming());
    }
  }

  void stopAll() {
    for (final d in devices) {
      if (d.figures().streaming) unawaited(d.stopStreaming());
    }
  }

  void disconnectAll() {
    for (final d in devices) {
      if (!d.f.ended) unawaited(d.disconnect());
    }
  }

  /// Drops the rows of devices no longer connected.
  void removeEnded() => _drop((d) => d.f.ended);

  void _drop(bool Function(Device d) which) {
    final gone = devices.where(which).toList();
    devices.removeWhere(which);
    for (final d in gone) {
      reception.remove(d);
      _namesCards.remove(d);
    }
    if (chosen != null && chosenTarget == null) chosen = devices.firstOrNull?.target.id;
    notifyListeners();
  }

  void startRecording(Device d) {
    try {
      d.startRecording(folder);
    } catch (e) {
      say(LogLevel.error, '${d.target.name}: cannot record: $e');
    }
  }

  // The log

  String logText({LogLevel minimum = LogLevel.info}) =>
      '${log.where((e) => e.level.index >= minimum.index).map((e) => e.line).join('\n')}\n';

  /// The devices' figures, the platform and the library's version, for a bug report.
  String summary() {
    final lines = [
      'Shimmer Capture (Flutter), ${Platform.operatingSystem} ${Platform.operatingSystemVersion}, '
          'shimmer-logandstream ${libraryVersion()} (ABI ${libraryAbiVersion()})',
    ];
    for (final d in devices) {
      final f = d.figures();
      lines.add(
        '${f.name}: ${f.link}, ${f.state == null ? '-' : stateName(f.state!)}, ${formatted(f.rateHz, 1)} Hz; '
        '${f.samples} samples, ${f.missing} missing, reception ${formatted(f.reception, 2)} %, '
        'PRR ${formatted(f.prr, 1)} %, delay ${formatted(f.delayMs, 0)}/${formatted(f.worstDelayMs, 0)} ms, '
        'battery ${formatted(f.battery, 0)} %, link lost ${f.linkLost}, errors ${f.errors}'
        '${f.dataRate == null ? '' : ', data rate ${f.dataRate}'}${f.hardware == null ? '' : '; ${f.hardware}'}',
      );
    }
    return lines.join('\n');
  }

  void say(LogLevel level, String text) => _append(LogEntry('', level, text));

  void _append(LogEntry entry) {
    log.add(entry);
    if (log.length > 5000) log.removeRange(0, log.length - 5000);
    notifyListeners();
  }

  void _endWindows() {
    for (final d in devices) {
      if (!d.figures().connected) continue;
      final points = reception.putIfAbsent(d, () => []);
      points.add(d.endWindow(appSeconds()));
      if (points.length > receptionPoints) points.removeRange(0, points.length - receptionPoints);
    }
  }

  @override
  void dispose() {
    for (final t in _timers) {
      t.cancel();
    }
    disconnectAll();
    super.dispose();
  }
}
