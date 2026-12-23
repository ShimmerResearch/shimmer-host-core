// One device in Shimmer Capture: its link, a ShimmerSession over it, and the latest of everything
// it reported, for the device table, the plot and the files. The session does the protocol; this
// counts, records and logs.

import 'dart:async';
import 'dart:io';

import 'package:shimmer_host_core/if820.dart';
import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';

import 'cards.dart';
import 'clock.dart';
import 'event_log.dart';
import 'figures.dart';
import 'markers.dart';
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

  /// The event markers the device sent, the newest first (bindings/CAPTURE.md).
  final EventMarkers markers = EventMarkers();

  /// The event markers on the plot, on the ring's time axis.
  final PlotMarkers plotMarkers = PlotMarkers();

  /// Where the raw Timestamp is in a sample's values.
  int? _rawTimestamp;

  /// The latest sample of the stream under way: its raw Timestamp and its time on the ring's axis;
  /// null before the stream's first sample and while the device is not streaming.
  ({int ticks, double time})? _latest;
  Recording? _recording;
  Timer? _driftTimer;
  bool _clockBusy = false;

  /// While the module's version is read: its result is the module's own text, which the event log
  /// has once, after the label ([readBluetoothModule]).
  bool _readingModule = false;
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
      // Once per connection: the library's calibration warnings (bindings/CAPTURE.md).
      for (final CalibrationWarning w in s.calibrationWarnings) {
        say(LogLevel.warning, w.message);
      }
      await _probe(s);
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

  /// Asks once, at READY, whether the firmware records audio, then whether it has the event
  /// markers (bindings/CAPTURE.md, "Event markers and audio recording"); neither changes the
  /// device. The audio probe sends nothing where the firmware's version answers, and on the one
  /// version that cannot say waits a second. They decide which settings the configuration has, so
  /// a view takes it afresh after them. Every other command waits meanwhile.
  Future<void> _probe(ShimmerSession s) async {
    f.busy = 'asking the firmware about event markers and audio';
    onChange();
    try {
      await s.probeAudio();
      await s.probeEventChannel();
    } catch (e) {
      say(LogLevel.warning, 'the probes for event markers and audio recording: $e');
    } finally {
      f.busy = null;
    }
    if (s.isClosed) return;
    f
      ..audio = s.audio
      ..eventChannel = s.eventChannel
      ..probes = f.probes + 1;
    say(LogLevel.info, 'event markers: ${asked(f.eventChannel)}; audio recording: ${asked(f.audio)}');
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
      ..eventStreaming = false
      ..state = State.disconnected;
    say(LogLevel.info, 'disconnected');
    onChange();
  }

  // The session's reports

  void _onEvent(Event e, ShimmerSession s) {
    switch (e.type) {
      case EventType.stateChanged:
        f.state = e.state;
        // A stream's markers are placed by its own samples: none before its first.
        _latest = null;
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
        _rawTimestamp = s.protocol.channelIndex('Timestamp', format: Format.raw);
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
        // The module's own text is logged after its label, by the read itself.
        if (!(_readingModule && e.values[0] != 0)) {
          say(e.values[0] != 0 ? LogLevel.info : LogLevel.warning, e.message ?? '');
        }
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
      case EventType.audioSupport:
        say(LogLevel.info, e.message ?? '');
      case EventType.eventStreamResult:
        final r = e.eventStream!;
        // Turned on, the link's sequence numbers start again: before its first record, which
        // comes with the acknowledgement.
        if (r.complete) {
          f.eventStreaming = r.enabled;
          if (r.enabled) markers.restart();
        }
        say(r.complete ? LogLevel.info : LogLevel.warning, r.message);
      case EventType.eventRecord:
        final r = e.eventRecord!;
        final m = Marker(
          r.seq,
          r.ticks,
          r.message,
          kind: r.kind,
          flags: r.flags,
          channel: r.channel,
          state: r.state,
          dropped: r.dropped,
        );
        markers.addMarker(m);
        // Drawn while the device streams, from the stream's first sample on.
        final latest = _latest;
        final drawn = f.streaming && latest != null ? plotMarker(m, latest.ticks, latest.time) : null;
        if (drawn != null) plotMarkers.add(drawn);
        say(LogLevel.info, 'event marker ${r.seq}: ${r.message}');
      case EventType.eventChannelStatus:
        f.eventStatus = e.message;
        say(LogLevel.info, 'event status: ${e.message}');
      case EventType.audioStatus:
        f.audioStatus = e.message;
        say(LogLevel.info, 'audio status: ${e.message}');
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
    final int? raw = _rawTimestamp;
    if (raw != null && values[raw].isFinite) _latest = (ticks: values[raw].toInt(), time: now);
    final r = _recording;
    if (r != null) {
      r.append(values, wallMs().toDouble());
      f.recordedRows = r.rows;
    }
  }

  void _onEnded(String reason, ShimmerSession s) {
    f
      ..ended = true
      ..eventStreaming = false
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

  /// The device's hardware, firmware and expansion board, as the handshake read them; null before.
  /// A configuration made from other bytes (`Configuration(bytes, identity)`: an ExG register bank
  /// edited by hand) is made for it.
  DeviceIdentity? get deviceIdentity => f.ended ? null : session?.deviceIdentity;

  /// The library's warnings about the calibrations the device holds (`calibrationWarnings`): today a
  /// Shimmer3's low-noise accelerometer still on the pre-2025 default. The values stay as stored.
  List<CalibrationWarning> get calibrationWarnings => f.ended ? const [] : session?.calibrationWarnings ?? const [];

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

  /// Whether Write asks first: the edit's Audio Recording keeps raw audio, which records speech,
  /// and the device's own configuration does not already.
  bool asksAboutSpeech(Configuration c) {
    if (!keepsRawAudio(c)) return false;
    final Configuration? own = editConfiguration();
    if (own == null) return true;
    try {
      return !keepsRawAudio(own);
    } finally {
      own.dispose();
    }
  }

  /// The editor's Write (bindings/CAPTURE.md, "The configuration"). The firmware's own checks are
  /// made on the edit first: what the device would correct when it takes the configuration, so
  /// that what is written is what reads back; how many bytes they changed is kept to show. Then,
  /// where the edit keeps raw audio and the device's own configuration does not already, [confirm]
  /// is asked, saying so, and nothing is written if it answers no. Then the write. Whether the
  /// edit went to be written.
  Future<bool> writeEdit(Configuration c, {required Future<bool> Function(String question) confirm}) async {
    final ShimmerSession? s = session;
    if (s == null || f.ended) {
      say(LogLevel.warning, 'configuration: not connected');
      return false;
    }
    final int checked = c.applyFirmwareRules(s.protocol);
    f.firmwareChecks = checked;
    say(LogLevel.info, "configuration: the firmware's own checks changed $checked byte(s) of the edit");
    final List<int> bytes = c.bytes;
    if (asksAboutSpeech(c)) {
      final bool yes = await confirm(speechQuestion);
      if (!yes) {
        say(LogLevel.warning, 'configuration: not written: raw audio records speech, and the answer was no');
        onChange();
        return false;
      }
    }
    await writeConfiguration(bytes);
    return true;
  }

  /// Event markers on or off (bindings/CAPTURE.md): on, the device sends every button and TTL
  /// record on this connection, in any state, the inputs' state first, until they are turned off
  /// or the link drops. The result is the figures' `eventStream`.
  Future<void> setEventStream(bool on) => _run('event markers', (s) async {
    final EventStreamResult r = await s.setEventStream(on);
    f.eventStream = r.message;
  });

  /// Reads the event channel's status, shown in the library's words. Where its probe did not say
  /// yes the library does not send it, and its reason is shown in the status's place.
  Future<void> readEventStatus() => _run('read event status', (s) async {
    try {
      await s.readEventChannelStatus();
    } on SessionException catch (e) {
      f.eventStatus = e.message;
      rethrow;
    }
  });

  /// Reads the audio recorder's status, as [readEventStatus].
  Future<void> readAudioStatus() => _run('read audio status', (s) async {
    try {
      await s.readAudioStatus();
    } on SessionException catch (e) {
      f.audioStatus = e.message;
      rethrow;
    }
  });

  /// Empties the list of event markers.
  void clearMarkers() {
    markers.clear();
    onChange();
  }

  /// Empties the plot: its samples and its event markers.
  void clearPlot() {
    ring.clear();
    plotMarkers.clear();
    onChange();
  }

  /// Saves the list of event markers as CSV in [folder], where a recording is saved
  /// (bindings/CAPTURE.md): every record since it was last cleared, the oldest first.
  File saveMarkersCsv(Directory folder, {DateTime? saved}) {
    if (markers.all.isEmpty) throw StateError('no record to save');
    folder.createSync(recursive: true);
    final file = File('${folder.path}/${eventCsvFileName(markers.source, saved ?? DateTime.now())}');
    file.writeAsStringSync(eventCsv(markers));
    say(LogLevel.info, 'saved ${markers.all.length} event marker(s) to ${file.uri.pathSegments.last}');
    return file;
  }

  /// Opens a file from this host, read by the library whole (bindings/CAPTURE.md): an event file,
  /// whose records replace the list; a WAV; a fingerprint file. What the library read, or the file's
  /// name and the library's refusal, in which case the list is unchanged.
  OpenedFile openFile(String name, List<int> data) {
    final CompanionFile kind = CompanionFile.of(name);
    final FileRecords file;
    try {
      file = kind.read(data);
    } on Refused catch (e) {
      say(LogLevel.warning, '$name: ${e.reason}');
      return OpenedFile([name, e.reason], refused: true);
    }
    if (kind == CompanionFile.events) {
      markers.showFile(name, eventFileMarkers(file), offsetTicks: (file.header.number('rtc_offset_ticks') ?? 0).toInt());
    }
    say(LogLevel.info, 'opened $name: ${file.records.length - 1} record(s) after its header');
    onChange();
    return OpenedFile(fileSummary(name, kind, file), refused: false);
  }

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

  /// Reads the Bluetooth module's version text and keeps the library's label for it
  /// (bindings/CAPTURE.md, "What each device shows"): the label is what is shown, and the event log
  /// has it with the module's own text after it.
  Future<void> readBluetoothModule() => _run('Bluetooth module', (s) async {
    _readingModule = true;
    try {
      final String text = await s.readBluetoothModuleVersion();
      final String? label = s.protocol.bluetoothModuleLabel(text);
      f
        ..bluetoothModule = text
        ..bluetoothModuleLabel = bluetoothModuleShown(label);
      say(LogLevel.info, bluetoothModuleLogLine(label, text));
    } finally {
      _readingModule = false;
    }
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

  /// Why this device's module cannot be updated now; null if it can. The library's own reason says
  /// so where a firmware update would allow it ([moduleRefusalLine]).
  String? get moduleUpdateBlocked {
    final s = session;
    if (s == null || f.ended || s.state != State.ready) return 'not connected, or not READY';
    if (f.updatingModule) return "the Bluetooth module's update is running";
    if (s.link.moduleUpdate() == null) return 'only over BLE';
    final String? why = s.protocol.if820Unsupported;
    return why == null ? null : moduleRefusalLine(why, s.protocol.if820UnsupportedReason);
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
