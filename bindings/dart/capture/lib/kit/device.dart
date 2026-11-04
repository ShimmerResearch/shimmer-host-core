// One device in Shimmer Capture: its link, a ShimmerSession over it, and the latest of everything
// it reported, for the device table, the plot and the files. The session does the protocol; this
// counts, records and logs.

import 'dart:async';
import 'dart:io';

import 'package:shimmer_logandstream/shimmer_logandstream.dart';

import 'clock.dart';
import 'event_log.dart';
import 'figures.dart';
import 'plot.dart';
import 'recording.dart';

/// How a device is reached.
enum Transport {
  ble('BLE'),
  recorded('Recorded');

  const Transport(this.label);
  final String label;
}

/// A device to connect: found by a scan, or the recorded sensor.
final class Target {
  const Target(this.id, this.name, this.transport, this.makeLink);

  /// Unique among the devices listed: the platform's BLE id, or `recorded`.
  final String id;
  final String name;
  final Transport transport;

  /// A new link to it, opened by the session.
  final Future<Link> Function() makeLink;
}

/// The app's clock, in seconds from an origin of its own.
double appSeconds() => monotonicMs() / 1000;

final class Device {
  Device(this.target, {required this.onChange, required this.onLog}) {
    f.name = target.name;
    f.link = target.transport.label;
  }

  final Target target;

  /// Called whenever what the device shows has changed.
  final void Function() onChange;
  final void Function(LogEntry entry) onLog;

  ShimmerSession? session;
  final DeviceFigures f = DeviceFigures();
  ReceptionStats _stats = ReceptionStats();
  ReceptionPoint? _lastWindow;
  SampleRing ring = SampleRing(1);
  Recording? _recording;
  Timer? _driftTimer;
  bool _clockBusy = false;
  ({int bytes, int elapsedMs})? _steadyFrom;
  ({int? timestamp, int? arrival, int? prr, int? battery}) _index = (
    timestamp: null,
    arrival: null,
    prr: null,
    battery: null,
  );
  Completer<void>? _cancelUpdate;

  List<Channel> get channels => session?.channels ?? const [];

  void say(LogLevel level, String text) => onLog(LogEntry(target.name, level, text));

  // Connecting

  /// Opens the link and runs the handshake; throws if either fails.
  Future<void> connect() async {
    f
      ..connecting = true
      ..ended = false
      ..lastError = null
      ..state = State.disconnected;
    onChange();
    say(LogLevel.info, 'connecting over ${target.transport.label}');
    final link = await target.makeLink();
    final s = ShimmerSession(link, onEvent: _onEvent, onSample: _onSample, onEnded: _onEnded);
    session = s;
    try {
      await s.start();
      f.link = link.description;
      f.macAddress = s.macAddress;
      say(LogLevel.info, 'ready: ${s.identity}');
    } catch (e) {
      f.ended = true;
      f.lastError = '$e';
      say(LogLevel.error, 'did not connect: $e');
      await s.close();
      rethrow;
    } finally {
      f.connecting = false;
      onChange();
    }
  }

  /// Stops a stream, then closes the session and its link. A module update under way is cancelled.
  Future<void> disconnect() async {
    final s = session;
    if (s == null || f.ended) return;
    _cancelUpdate?.complete();
    if (f.streaming) {
      await _quietly(s.stopStreaming());
    }
    await _closeRecording('disconnected');
    _endDrift('disconnected');
    await s.close();
    f
      ..ended = true
      ..state = State.disconnected;
    say(LogLevel.info, 'disconnected');
    onChange();
  }

  // The session's reports

  void _onEvent(Event e, ShimmerSession s) {
    switch (e.type) {
      case EventType.stateChanged:
        f.state = e.state;
        if (e.state == State.streaming) {
          _stats = ReceptionStats(samplingRateHz: s.samplingRate, now: appSeconds());
          _lastWindow = null;
          ring = SampleRing((s.samplingRate.isNaN ? 51.2 : s.samplingRate * 32).ceil());
        }
        if (e.state == State.ready && _recording != null) unawaited(_closeRecording('the stream stopped'));
      case EventType.initialised:
        f
          ..hardware = e.message
          ..rateHz = s.samplingRate
          ..macAddress = s.macAddress;
        int? at(String name) => s.protocol.channelIndex(name);
        _index = (
          timestamp: at('Timestamp'),
          arrival: at('System_Timestamp'),
          prr: at('Packet_Reception_Rate_Trial'),
          battery: at('Batt_Percentage'),
        );
      case EventType.battery:
        final b = e.battery!;
        f
          ..batteryDetail = b
          ..battery = b.percent;
        say(LogLevel.info, 'battery: ${e.message}');
      case EventType.status:
        f
          ..status = e.status
          ..statusText = e.message;
        say(LogLevel.info, 'status: ${e.message}');
      case EventType.error:
        f
          ..errors = f.errors + 1
          ..lastError = e.message;
        say(LogLevel.error, e.message ?? 'error');
      case EventType.discarded:
        say(LogLevel.warning, 'discarded: ${e.message}');
      case EventType.linkLost:
        f.linkLost++;
        say(LogLevel.warning, 'link lost: ${e.message}');
      case EventType.dataRateProgress:
        _dataRate(e.dataRate!);
      case EventType.dataRateResult:
        _dataRate(e.dataRate!);
        f.dataRateMessage = e.message;
        say(LogLevel.info, 'data rate: ${e.message}');
      case EventType.configurationResult:
        f
          ..configurationResult = e.message
          ..configurationComplete = e.values[0] != 0
          ..configurationWrites = f.configurationWrites + 1
          ..rateHz = e.values[1];
        say(e.values[0] != 0 ? LogLevel.info : LogLevel.warning, 'configuration: ${e.message}');
      case EventType.loggingResult:
        say(e.values[0] != 0 ? LogLevel.info : LogLevel.warning, e.message ?? '');
      case EventType.commandResult:
        say(e.values[0] != 0 ? LogLevel.info : LogLevel.warning, e.message ?? '');
      case EventType.factoryTestResult:
        f
          ..factoryTest = e.factoryTest
          ..factoryTestAt = DateTime.now();
        say(LogLevel.info, 'factory test: ${factoryTestSummary(e.factoryTest!)}');
      case EventType.sdResult:
        final r = e.sd!;
        say(r.complete ? LogLevel.info : LogLevel.warning, 'SD card: ${r.message}');
      case EventType.namesResult:
        final r = e.names!;
        say(r.complete ? LogLevel.info : LogLevel.warning, 'names: ${r.message}');
      default:
    }
    onChange();
  }

  void _dataRate(DataRate r) {
    f.dataRate =
        '${r.kibPerSecond.toStringAsFixed(1)} KiB/s, ${r.missingPackets} packets missing, ${r.droppedBytes} bytes dropped';
    final from = _steadyFrom;
    if (from == null && r.elapsedMs >= 1000) {
      _steadyFrom = (bytes: r.bytes, elapsedMs: r.elapsedMs);
    } else if (from != null && r.elapsedMs > from.elapsedMs) {
      f.dataRateSteadyKiBs = (r.bytes - from.bytes) / 1024 / ((r.elapsedMs - from.elapsedMs) / 1000);
    }
  }

  void _onSample(List<double> values, ShimmerSession s) {
    final now = appSeconds();
    double at(int? i) => i == null ? double.nan : values[i];
    _stats.sample(at(_index.timestamp), at(_index.arrival), now);
    final prr = at(_index.prr);
    if (!prr.isNaN) f.prr = prr;
    final battery = at(_index.battery);
    if (!battery.isNaN) f.battery = battery;
    ring.append(now, values);
    final r = _recording;
    if (r != null) {
      r.append(values, wallMs().toDouble());
      f.recordedRows = r.rows;
    }
  }

  void _onEnded(String reason, ShimmerSession s) {
    f
      ..ended = true
      ..lastError = reason;
    unawaited(_closeRecording('the session ended'));
    _endDrift('the session ended');
    say(LogLevel.warning, 'ended: $reason');
    onChange();
  }

  // Figures

  /// The figures now, with the reception counted to this moment.
  DeviceFigures figures() {
    final s = session;
    f
      ..state = s != null && !s.isClosed ? s.state : f.state
      ..samples = _stats.samples
      ..missing = _stats.missing
      ..reception = _stats.reception
      ..delayMs = _stats.delayMs
      ..worstDelayMs = _stats.worstDelayMs
      ..rxPerSecond = _lastWindow?.rate ?? 0;
    final last = _stats.lastReceived;
    f
      ..sinceLastMs = last == null ? null : (appSeconds() - last) * 1000
      ..stalled = f.streaming && last != null && appSeconds() - last > 1;
    return f;
  }

  /// Ends the Reception chart's window: its point.
  ReceptionPoint endWindow(double at) => _lastWindow = _stats.endWindow(appSeconds(), at);

  // Commands

  Future<T?> _run<T>(String what, Future<T> Function(ShimmerSession s) body) async {
    final s = session;
    if (s == null || f.ended) {
      say(LogLevel.warning, '$what: not connected');
      return null;
    }
    try {
      return await body(s);
    } catch (e) {
      say(LogLevel.error, '$what: $e');
      return null;
    } finally {
      onChange();
    }
  }

  Future<void> _quietly(Future<void> future) async {
    try {
      await future;
    } catch (_) {
      // Logged by the session's events.
    }
  }

  Future<void> readBattery() => _run('read battery', (s) => s.readBattery());
  Future<void> readStatus() => _run('read status', (s) => s.readStatus());
  Future<void> startStreaming() => _run('start', (s) => s.startStreaming());
  Future<void> stopStreaming() => _run('stop', (s) => s.stopStreaming());

  Future<void> setSamplingRate(double hz) => _run('sampling rate', (s) {
    f.configurationResult = 'writing $hz Hz';
    return s.setSamplingRate(hz);
  });

  /// The configuration the device holds, to edit; null before the handshake.
  Configuration? editConfiguration() => f.ended ? null : session?.editConfiguration();

  /// The configuration bytes the device holds.
  List<int> get deviceConfiguration => session?.configuration ?? const [];

  /// The device's calibrations, each sensor and range, as the library last read them.
  List<Calibration> get calibrations => f.ended ? const [] : session?.calibrations ?? const [];

  /// Writes configuration bytes (an edit's): the ExG registers first if they changed, which the
  /// chips take from their own command, then the configuration, read back as the handshake reads it.
  Future<void> writeConfiguration(List<int> bytes) => _run('configuration', (s) async {
    f.configurationResult = 'writing the configuration';
    final held = s.configuration;
    if (bytes.length >= 30 && held.length >= 30) {
      final exg = bytes.sublist(10, 30);
      final heldExg = held.sublist(10, 30);
      var differs = false;
      for (var i = 0; i < 20; i++) {
        differs |= exg[i] != heldExg[i];
      }
      if (differs) {
        final r = await s.writeExgRegisters(exg);
        if (!r.complete) return;
      }
    }
    await s.writeConfiguration(bytes);
  });

  /// Writes one sensor's calibration at one range, as the Java driver writes one; read back.
  Future<void> writeCalibration(int sensorId, int range, CalibrationValues values) => _run('calibration', (s) {
    f.configurationResult = 'writing the calibration';
    return s.writeCalibration(
      sensorId: sensorId,
      range: range,
      offset: values.offset,
      sensitivity: values.sensitivity,
      alignment: values.alignment,
    );
  });

  Future<void> dataRateTest(int seconds) => _run('data-rate test', (s) {
    f
      ..dataRate = 'starting'
      ..dataRateMessage = null
      ..dataRateSteadyKiBs = null;
    _steadyFrom = null;
    return s.dataRateTest(seconds * 1000);
  });

  /// Runs the firmware's factory self-test with one of its suites; the device answers nothing else
  /// until its report ends.
  Future<void> factoryTest(int suite) => _run('factory test', (s) async {
    say(LogLevel.info, 'factory test: ${factoryTestSuites[suite]}; the device answers nothing else until it ends');
    f.busy = 'the factory test (${factoryTestSuites[suite]})';
    onChange();
    try {
      await s.factoryTest(suite);
    } finally {
      f.busy = null;
    }
  });

  /// Saves the last factory test's report as a text file in [folder].
  Future<File> saveFactoryReport(Directory folder) async {
    final report = f.factoryTest?.report;
    final at = f.factoryTestAt;
    if (report == null || at == null) throw StateError('no factory test has run');
    await folder.create(recursive: true);
    final file = File(
      '${folder.path}/${deviceFileName('shimmer-factory-test', device: target.name, started: at, extension: 'txt')}',
    );
    await file.writeAsString(report);
    say(LogLevel.info, "saved the factory test's report to ${file.uri.pathSegments.last}");
    return file;
  }

  /// Tells the device to log to its SD card, then reads the status, which alone says whether it
  /// logs: it does only if it can.
  Future<void> startLogging() => _run('start logging', (s) async {
    await s.startLogging();
    await s.readStatus();
  });

  Future<void> stopLogging() => _run('stop logging', (s) async {
    await s.stopLogging();
    await s.readStatus();
  });

  Future<void> updateSdLogConfig() => _run('SD configuration file', (s) => s.updateSdLogConfig());

  /// Reads the device's clock.
  Future<void> readClock() => _run('read clock', (s) => _readClock(s, forDrift: false));

  Future<void> _readClock(ShimmerSession s, {required bool forDrift}) async {
    _clockBusy = true;
    try {
      final sent = wallMs().toDouble();
      final base = (wallMs() - monotonicMs()).toDouble();
      final device = await s.readRealTimeClock();
      final reading = ClockReading(deviceMs: device.toDouble(), sentMs: sent, backMs: wallMs().toDouble());
      f.clock = reading;
      if (forDrift) {
        final step = f.drift?.add(reading, base);
        if (step != null) {
          say(LogLevel.warning, "clock drift: this computer's clock stepped ${clockDifference(step)}; a new fit");
        }
      } else {
        say(LogLevel.info, "clock: ${clockDifference(reading.offsetMs)} from this computer's");
      }
    } finally {
      _clockBusy = false;
    }
  }

  /// Sets the device's clock from this host's, then reads it back.
  Future<void> setClock() => _run('set clock', (s) async {
    await s.setRealTimeClock();
    say(LogLevel.info, "the clock set from this computer's");
    await _readClock(s, forDrift: false);
  });

  /// Flips the firmware's red-LED override, then reads the status, which says whether it is on.
  Future<void> toggleLed() => _run('toggle red LED', (s) async {
    await s.toggleLed();
    await s.readStatus();
  });

  Future<void> readBluetoothModule() => _run('Bluetooth module', (s) async {
    f.bluetoothModule = await s.readBluetoothModuleVersion();
  });

  /// Reads the device's clock every [seconds] while it is READY, and fits its drift; a new
  /// measurement each time.
  void startDrift(double seconds) {
    _driftTimer?.cancel();
    f
      ..drift = ClockDrift()
      ..measuringDrift = true;
    say(LogLevel.info, 'clock drift: measuring every ${seconds < 1 ? seconds : seconds.round()} s');
    void read() {
      final s = session;
      // Paused while the device is not READY, or a read is under way.
      if (s == null || f.ended || s.state != State.ready || _clockBusy) return;
      unawaited(_readClock(s, forDrift: true).catchError((Object e) => say(LogLevel.warning, 'clock drift: $e')));
    }

    _driftTimer = Timer.periodic(Duration(milliseconds: (seconds * 1000).round()), (_) => read());
    read();
    onChange();
  }

  void stopDrift() => _endDrift('stopped');

  void _endDrift(String why) {
    if (_driftTimer == null) return;
    _driftTimer?.cancel();
    _driftTimer = null;
    f.measuringDrift = false;
    say(LogLevel.info, 'clock drift $why: ${f.drift?.samples.length ?? 0} samples');
    onChange();
  }

  /// Saves the clock drift's samples as CSV in [folder].
  Future<File> saveDrift(Directory folder) async {
    final drift = f.drift;
    if (drift == null || drift.samples.isEmpty) throw StateError('no clock drift measured');
    await folder.create(recursive: true);
    final file = File(
      '${folder.path}/${deviceFileName('shimmer-clock-drift', device: target.name, started: drift.startedAt, extension: 'csv')}',
    );
    await file.writeAsString(drift.csv());
    say(LogLevel.info, 'saved ${drift.samples.length} clock-drift samples to ${file.uri.pathSegments.last}');
    return file;
  }

  /// Records the stream to a new CSV file in [folder], until it is stopped or the stream ends.
  void startRecording(Directory folder) {
    if (!f.streaming || channels.isEmpty) throw StateError('not streaming');
    unawaited(_recording?.close());
    final r = Recording(
      folder,
      platform: (f.hardware ?? '').startsWith('Shimmer3R') ? 'Shimmer3R' : 'Shimmer3',
      macAddress: f.macAddress,
      channels: channels,
    );
    _recording = r;
    f
      ..recording = r.file.path
      ..recordedRows = 0;
    say(LogLevel.info, 'recording to ${r.file.uri.pathSegments.last}');
    onChange();
  }

  Future<void> stopRecording() => _closeRecording('stopped');

  Future<void> _closeRecording(String why) async {
    final r = _recording;
    if (r == null) return;
    _recording = null;
    await r.close();
    f.recordedRows = r.rows;
    say(LogLevel.info, 'recording $why: ${r.rows} rows in ${r.file.uri.pathSegments.last}');
    onChange();
  }

  /// Why this device's module cannot be updated now; null if it can.
  String? get moduleUpdateBlocked {
    final s = session;
    if (s == null || f.ended || s.state != State.ready) return 'not connected, or not READY';
    if (f.updatingModule) return "the Bluetooth module's update is running";
    if (s.link.moduleUpdate() == null) return 'only over BLE';
    return s.protocol.if820Unsupported;
  }

  /// Updates the Bluetooth module with [image]; the result, or null if refused before anything was
  /// sent. Once the module has taken the image it restarts, which ends the session.
  Future<ModuleUpdateResult?> updateModule(List<int> image) => _run('Bluetooth module update', (s) async {
    say(LogLevel.info, 'updating the Bluetooth module with ${image.length} bytes');
    _cancelUpdate = Completer<void>();
    f
      ..updatingModule = true
      ..moduleSent = 0
      ..moduleTotal = image.length
      ..moduleStatus = null
      ..moduleResult = null;
    onChange();
    try {
      final r = await s.updateModule(
        image,
        onProgress: (sent, total) {
          f
            ..moduleSent = sent
            ..moduleTotal = total;
          onChange();
        },
        onStatus: (text) {
          f.moduleStatus = text;
          onChange();
        },
        cancel: _cancelUpdate!.future,
      );
      f.moduleResult = r;
      say(r.complete ? LogLevel.info : LogLevel.warning, 'Bluetooth module update: ${r.message}');
      return r;
    } finally {
      f.updatingModule = false;
      _cancelUpdate = null;
    }
  });

  void cancelModuleUpdate() {
    final c = _cancelUpdate;
    if (c != null && !c.isCompleted) c.complete();
  }
}
