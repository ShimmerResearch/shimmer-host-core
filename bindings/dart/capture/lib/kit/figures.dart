// How well one device's samples are arriving, counted as bindings/CAPTURE.md says (and as the
// Swift, Python and TypeScript apps count them), so that the apps compare; and the figures of a
// row of the device table.

import 'package:shimmer_host_core/if820.dart';
import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';

import 'clock.dart';

/// A device's reception over the window since the last one ended: a point of the Reception chart.
final class ReceptionPoint {
  ReceptionPoint(this.at, this.samples, this.missing, this.seconds, this.worstDelayMs);

  /// When the window ended, in seconds since the app started.
  double at;
  final int samples;
  final int missing;
  final double seconds;
  final double worstDelayMs;

  double get rate => seconds > 0 ? samples / seconds : 0;
  double get reception => percent(samples, missing);
}

double percent(int received, int missing) =>
    received + missing > 0 ? 100 * received / (received + missing) : double.nan;

/// Missing: a step of more than one sampling period between consecutive device timestamps counts
/// the samples that should have filled it. Delay: each sample's arrival minus its device time, less
/// the least such difference so far; it grows when the link falls behind and data queues up.
final class ReceptionStats {
  ReceptionStats({double samplingRateHz = double.nan, double now = 0})
    : _periodMs = samplingRateHz > 0 ? 1000 / samplingRateHz : double.nan,
      _windowStart = now;

  int samples = 0;
  int missing = 0;
  final double _periodMs;
  double _lastDeviceMs = double.nan;
  double _minOffset = double.nan;
  double _lastOffset = double.nan;
  double worstDelayMs = double.nan;

  /// When the last sample arrived, on the app's clock (seconds); null before any.
  double? lastReceived;
  int _windowSamples = 0;
  int _windowMissing = 0;
  double _windowWorst = double.nan;
  double _windowStart;

  double get delayMs => _lastOffset - _minOffset;
  double get reception => percent(samples, missing);

  void sample(double deviceMs, double arrivalMs, double now) {
    samples++;
    _windowSamples++;
    lastReceived = now;
    if (deviceMs.isNaN) return;
    if (!_lastDeviceMs.isNaN && !_periodMs.isNaN) {
      final gap = ((deviceMs - _lastDeviceMs) / _periodMs).round() - 1;
      if (gap > 0) {
        missing += gap;
        _windowMissing += gap;
      }
    }
    _lastDeviceMs = deviceMs;
    if (arrivalMs.isNaN) return;
    final offset = arrivalMs - deviceMs;
    if (_minOffset.isNaN || offset < _minOffset) _minOffset = offset;
    _lastOffset = offset;
    final delay = offset - _minOffset;
    worstDelayMs = worstDelayMs.isNaN || delay > worstDelayMs ? delay : worstDelayMs;
    _windowWorst = _windowWorst.isNaN || delay > _windowWorst ? delay : _windowWorst;
  }

  /// Ends the window: its figures, and a new one from [now].
  ReceptionPoint endWindow(double now, double at) {
    final point = ReceptionPoint(at, _windowSamples, _windowMissing, now - _windowStart, _windowWorst);
    _windowSamples = 0;
    _windowMissing = 0;
    _windowWorst = double.nan;
    _windowStart = now;
    return point;
  }
}

/// One row of the device table, and what the chosen device shows besides.
final class DeviceFigures {
  String name = '';
  String link = '';
  State? state;
  double rateHz = double.nan;
  double rxPerSecond = 0;
  int samples = 0;
  int missing = 0;
  double reception = double.nan;
  double prr = double.nan;
  double delayMs = double.nan;
  double worstDelayMs = double.nan;

  /// Since the last sample; null before any.
  double? sinceLastMs;
  bool stalled = false;
  double battery = double.nan;
  int linkLost = 0;
  int errors = 0;
  String? lastError;

  /// The last data-rate test: its figures, the result's message, and the steady rate from 1 s in.
  String? dataRate;
  String? dataRateMessage;
  double? dataRateSteadyKiBs;

  /// The last factory test, and when it ended.
  FactoryTestResult? factoryTest;
  DateTime? factoryTestAt;
  String? macAddress;

  /// The Bluetooth module's own version text, once read.
  String? bluetoothModule;

  /// The module as it is shown: the library's label for that text, or `not reported` for a module
  /// that gave none; null before it is read.
  String? bluetoothModuleLabel;
  ClockReading? clock;
  ClockDrift? drift;
  bool measuringDrift = false;
  String? hardware;
  Battery? batteryDetail;
  DeviceStatus? status;
  String? statusText;
  String? configurationResult;

  /// Configuration writes ended (the sampling rate, the ExG registers, the configuration, a
  /// calibration), for a view to take the configuration afresh after each.
  int configurationWrites = 0;
  bool? configurationComplete;
  String? recording;
  int recordedRows = 0;
  bool connecting = false;
  bool ended = false;
  bool updatingModule = false;
  int moduleSent = 0;
  int moduleTotal = 0;
  String? moduleStatus;
  ModuleUpdateResult? moduleResult;

  /// A command under way that holds the device (the factory test, a download, the probes at
  /// READY), for the commands to wait on; null for none.
  String? busy;

  /// Whether the firmware has the event markers, and whether it records audio, as the two probes
  /// answered; each null until asked.
  bool? eventChannel;
  bool? audio;

  /// How many times the probes have ended, for a view to take the configuration afresh after
  /// them: they decide which settings it has.
  int probes = 0;

  /// How the event markers were last turned on or off, in the library's words, and whether the
  /// device sends its records now.
  String? eventStream;
  bool eventStreaming = false;

  /// The event channel's status and the audio recorder's, each as last read, in the library's
  /// words; or why the library did not send the read.
  String? eventStatus;
  String? audioStatus;

  /// The bytes the firmware's own checks changed of the edit last written; null before one.
  int? firmwareChecks;

  bool get connected => state != null && state != State.disconnected && state != State.failed && !ended;
  bool get streaming => state == State.streaming;
  bool get ready => state == State.ready;
  bool get factoryTesting => state == State.factoryTesting;
}

/// The factory test's suites, as the firmware numbers them.
const factoryTestSuites = ['Everything', 'LEDs only', 'Chips only', 'LED operating states'];

/// A factory test's result in a few words: the suite, then PASS, FAIL and its mask, or how it ended.
String factoryTestSummary(FactoryTestResult r) {
  final suite = r.suite < factoryTestSuites.length ? factoryTestSuites[r.suite] : 'Suite ${r.suite}';
  return switch (r.outcome) {
    FactoryTestOutcome.complete => switch (r.verdict) {
      FactoryTestVerdict.pass => '$suite: PASS',
      FactoryTestVerdict.fail => '$suite: FAIL (0x${r.failureMask.toRadixString(16).toUpperCase()})',
      FactoryTestVerdict.none => '$suite: done, no verdict: the LEDs are checked by eye',
    },
    FactoryTestOutcome.refused => '$suite: refused, the sensor is streaming or logging',
    FactoryTestOutcome.unanswered => '$suite: not answered',
    FactoryTestOutcome.incomplete => '$suite: the report did not finish',
    FactoryTestOutcome.linkLost => '$suite: the link was lost',
  };
}

/// A state as the library names it: `factoryTesting` is FACTORY_TESTING.
String stateName(State state) => state.name.replaceAllMapped(RegExp('[A-Z]'), (m) => '_${m[0]}').toUpperCase();

/// A number with [decimals] places; `-` for NaN.
String formatted(double value, int decimals) => value.isNaN ? '-' : value.toStringAsFixed(decimals);
