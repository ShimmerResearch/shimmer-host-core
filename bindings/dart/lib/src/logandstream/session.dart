import 'dart:async';
import 'dart:typed_data';

import '../core.dart';
import '../if820/if820_update.dart';
import '../link.dart';
import '../types.dart';
import 'configuration.dart';
import 'protocol.dart';
import 'types.dart';

/// What a configuration write did.
final class ConfigurationResult {
  const ConfigurationResult(this.complete, this.samplingRate, this.message);

  /// Every change was written.
  final bool complete;

  /// The sampling rate afterwards, in Hz.
  final double samplingRate;
  final String message;
}

/// How a command with a result ended: a logging start or stop, a red LED toggle, an SD
/// configuration file update, the reboot on disconnect.
final class CommandResult {
  const CommandResult(this.complete, this.message);

  /// The device acknowledged the command. A logging start acknowledged does not say the device
  /// logs: its status does.
  final bool complete;
  final String message;
}

/// How a data-rate test ended.
final class DataRateResult {
  const DataRateResult(this.dataRate, this.message);
  final DataRate dataRate;
  final String message;
}

/// Why a session's command did not finish: the link was lost, the protocol failed, the session was
/// closed, or it took too long.
final class SessionException implements Exception {
  const SessionException(this.message);
  final String message;

  @override
  String toString() => message;
}

/// A listing that did not complete ([ShimmerSession.sdListAll]), with its result: the message, and
/// the firmware's FatFs status, by which a folder the card does not have (FR_NO_FILE 4,
/// FR_NO_PATH 5) is told from a listing that failed.
final class SdListingException extends SessionException {
  SdListingException(this.path, this.result, this.listed) : super(result.message);

  /// The path that was listed.
  final String path;

  /// The listing's result: not complete, with its status and message.
  final SdResult result;

  /// How many entries were listed before it failed: 0 when the first page did.
  final int listed;

  /// The firmware's FatFs status, null where the result has none.
  int? get status => result.status;
}

/// How long a step may take before the session gives up waiting for it.
const _handshake = Duration(seconds: 30);
const _step = Duration(seconds: 10);

/// The free space is given 20 s by the protocol.
const _sdFreeSpace = Duration(seconds: 30);

/// A factory test: its longest suite's time twice, for a report given up and the rest of it
/// swallowed, and the quiet that ends that.
const _factoryTest = Duration(seconds: 250);

class _Waiter {
  _Waiter(this.check, this.fail);

  /// Settles it from an event, or from the state (null); true when it did.
  final bool Function(Event? event) check;
  final void Function(Object error) fail;
}

/// One device on one link, through the protocol: the host every binding offers
/// (bindings/HOST.md), so that an app handles samples and states rather than bytes and timers.
///
/// ```dart
/// final session = ShimmerSession(link, onSample: (values, s) => ...);
/// await session.start();             // opens the link, then the handshake; READY
/// await session.startStreaming();
/// await session.stopStreaming();
/// await session.close();
/// ```
///
/// It drives the protocol from the link: each chunk goes to `receive` as it arrives, each call's
/// writes go out one at a time in order, and `tick` runs when the protocol's next deadline is due.
/// Each command completes when it is done, with its result, or fails with a [SessionException].
/// Once the link is lost or the protocol has failed, every command fails; close the session.
///
/// It takes any [Link], so the same host runs over [TraceSensor] for an app with no hardware.
final class ShimmerSession {
  /// [autoClock] false keeps the library from setting the device's clock on its own, at the
  /// handshake and before a logging start ([LogAndStreamProtocol.autoClock], C ABI 27): it is then
  /// set only by [setRealTimeClock]. [handshakeCrcMode] is the checksum mode the handshake turns
  /// on, 0 none, 1 (the default) or 2 bytes ([LogAndStreamProtocol.handshakeCrcMode], C ABI 28).
  /// [keepAlive] is whether the library keeps a quiet READY link awake with a status read
  /// ([LogAndStreamProtocol.keepAlive], C ABI 38): if not given, the link's own
  /// ([KeepAliveLink.keepAlive], false for a BLE link), and true for a link that does not say.
  ShimmerSession(this.link,
      {this.onEvent,
      this.onSample,
      this.onEnded,
      bool autoClock = true,
      int handshakeCrcMode = 1,
      bool? keepAlive,
      bool? firstStreamQuiet}) {
    if (!autoClock) protocol.autoClock = false;
    if (handshakeCrcMode != 1) protocol.handshakeCrcMode = handshakeCrcMode;
    final Object l = link;
    protocol.keepAlive = keepAlive ?? (l is KeepAliveLink ? l.keepAlive : true);
    // A Shimmer3R's first command waits for the link's quiet spell where the link says so: a BLE
    // link on macOS (C ABI 40).
    if (firstStreamQuiet ?? (l is FirstStreamQuietLink && l.firstStreamQuiet)) {
      protocol.firstStreamQuiet = true;
    }
  }

  final Link link;
  final LogAndStreamProtocol protocol = LogAndStreamProtocol();

  /// Every event, as it happens, before the session acts on it.
  final void Function(Event event, ShimmerSession session)? onEvent;

  /// Each sample: one value per channel, in the order of [channels].
  final void Function(List<double> values, ShimmerSession session)? onSample;

  /// The session ended without [close]: the link dropped, or the protocol failed. Once.
  final void Function(String reason, ShimmerSession session)? onEnded;

  /// The handshake's summary, e.g. "Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.022, 51.2 Hz,
  /// packet size 23".
  String? identity;

  /// The latest battery reading, from the handshake, a read, or the protocol's minute poll.
  Battery? battery;

  /// The latest status, read or pushed.
  DeviceStatus? status;

  Timer? _timer;

  /// The Bluetooth module's update under way: it cancels it.
  void Function()? _updating;
  bool _closeAfterUpdate = false;
  Future<void> _writing = Future.value();
  final _waiters = <_Waiter>{};
  String? _ended;
  bool _started = false;
  bool _closed = false;

  State get state => protocol.state;
  List<Channel> get channels => protocol.channels;
  double get samplingRate => protocol.samplingRate;

  /// Why the session ended, without [close]; null while it has not.
  String? get ended => _ended;
  bool get isClosed => _closed;

  /// The configuration bytes the device holds.
  Uint8List get configuration => protocol.configuration;
  DeviceIdentity? get deviceIdentity => protocol.deviceIdentity;
  String? get macAddress => protocol.macAddress;

  /// The calibration dump the device holds ([LogAndStreamProtocol.calibrationDump]).
  Uint8List? get calibrationDump => protocol.calibrationDump;

  /// The configuration bytes the firmware rewrites on a write ([LogAndStreamProtocol.configRewrittenRanges]).
  List<RewrittenRange> get configRewrittenRanges => protocol.configRewrittenRanges;
  List<Calibration> get calibrations => protocol.calibrations;

  /// What to tell a person about the device's calibrations ([LogAndStreamProtocol.calibrationWarnings],
  /// C ABI 30): empty before the handshake. Show each once a connection.
  List<CalibrationWarning> get calibrationWarnings => protocol.calibrationWarnings;

  /// Whether a Bluetooth stream gets the RealTime channel, each sample's time on the device's clock
  /// ([LogAndStreamProtocol.sensorClockTime], C ABI 32): false unless turned on. Setting it sends
  /// nothing, and takes effect when the channels are next listed: set it before [start]. A clock
  /// read ([readRealTimeClock]) before the stream anchors it.
  bool get sensorClockTime => protocol.sensorClockTime;

  set sensorClockTime(bool on) => protocol.sensorClockTime = on;

  /// How the stream's RealTime values were placed ([LogAndStreamProtocol.timeline], C ABI 32): null
  /// until a stream's first sample is placed, and for a stream without the channel.
  Timeline? get timeline => protocol.timeline;

  /// The configuration the device holds, to edit; write its bytes with [writeConfiguration]. Take
  /// it afresh after [probeEventChannel] and [probeAudio], which decide which of its settings the
  /// device has; `Configuration.applyFirmwareRules(session.protocol)` makes the firmware's own
  /// checks on it before the write.
  Configuration? editConfiguration() => protocol.editConfiguration();

  /// Whether the firmware has the event channel, as it answered [probeEventChannel]; null until it
  /// has been asked.
  bool? get eventChannel => protocol.eventChannel;

  /// Whether the firmware records audio, as [probeAudio] found; null until it has been asked.
  bool? get audio => protocol.audio;

  /// Opens the link, then runs the handshake: completes once the device is READY. Fails if the
  /// link does not open (saying why; the session can then only be closed), if the protocol fails,
  /// or if the device is not READY within 30 s of the link opening.
  Future<void> start() async {
    if (_ended != null) throw SessionException(_ended!);
    if (_closed) throw const SessionException('the session is closed');
    if (_started) throw const SessionException('the session is started already');
    _started = true;
    try {
      await link.open(
        (bytes) {
          if (!_closed) _apply(protocol.receive(bytes));
        },
        (reason) {
          if (!_closed) _apply(protocol.linkLost(reason));
        },
      );
    } catch (e) {
      _ended ??= 'the link did not open: $e';
      throw SessionException(_ended!);
    }
    return _stepOf(() => _waitForState([State.ready], _handshake, 'the handshake'), protocol.connect);
  }

  /// Completes once the device is streaming.
  Future<void> startStreaming() =>
      _stepOf(() => _waitForState([State.streaming], _step, 'the stream to start'), protocol.startStreaming);

  /// Completes once the device is READY again.
  Future<void> stopStreaming() =>
      _stepOf(() => _waitForState([State.ready], _step, 'the stream to stop'), protocol.stopStreaming);

  /// Sets the sampling rate, as the Java driver does; completes with what was written.
  Future<ConfigurationResult> setSamplingRate(double rateHz) =>
      _configurationWrite(() => protocol.setSamplingRate(rateHz));

  /// Writes configuration bytes the host built; completes with what was written.
  Future<ConfigurationResult> writeConfiguration(List<int> data) =>
      _configurationWrite(() => protocol.writeConfiguration(data));

  /// Writes the ExG chips' registers; completes with what was written.
  Future<ConfigurationResult> writeExgRegisters(List<int> registers) =>
      _configurationWrite(() => protocol.writeExgRegisters(registers));

  /// Writes a whole calibration dump; completes with what was written.
  Future<ConfigurationResult> writeCalibrationDump(List<int> dump) =>
      _configurationWrite(() => protocol.writeCalibrationDump(dump));

  /// Writes one sensor's calibration at one range; completes with what was written.
  Future<ConfigurationResult> writeCalibration({
    required int sensorId,
    required int range,
    required List<double> offset,
    required List<double> sensitivity,
    required List<double> alignment,
  }) => _configurationWrite(
    () => protocol.writeCalibration(
      sensorId: sensorId,
      range: range,
      offset: offset,
      sensitivity: sensitivity,
      alignment: alignment,
    ),
  );

  /// Reads the device's clock; completes with it, in milliseconds since the Unix epoch.
  Future<int> readRealTimeClock() => _stepOf(
    () => _waitForEvent(EventType.realTimeClock, _step, "the device's clock", (e) => e.realTimeClockMs!),
    protocol.readRealTimeClock,
  );

  /// Sets the device's clock to now, or to [atMs], milliseconds since the Unix epoch
  /// ([LogAndStreamProtocol.setRealTimeClockAt], C ABI 27); completes once the command is sent. Its
  /// ACK is the protocol's: one that never comes fails it, and ends the session. Throws a
  /// [RangeError] for a time before the epoch, and sends nothing.
  Future<void> setRealTimeClock([int? atMs]) async {
    if (atMs != null) RangeError.checkNotNegative(atMs, 'atMs');
    await _stepOf(
      () async {},
      () => atMs == null ? protocol.setRealTimeClock() : protocol.setRealTimeClockAt(atMs),
    );
    await _writing;
  }

  /// Asks the device for its channels again ([LogAndStreamProtocol.inquire], C ABI 27): completes
  /// with the inquiry reply it gave ([LogAndStreamProtocol.inquiryResponse]) once READY again, with
  /// [channels] as it gives them. Fails with the result's message if it did not finish.
  Future<Uint8List> inquire() =>
      _readAgain(protocol.inquire, 0x01, _step, 'the inquiry', () => protocol.inquiryResponse);

  /// Reads the device's whole configuration memory again ([LogAndStreamProtocol.readConfiguration],
  /// C ABI 34) and replaces the held copy. Completes with the library's result.
  Future<CommandResult> readConfiguration() =>
      _resultOf(EventType.commandResult, protocol.readConfiguration, 'the configuration read');

  /// Reads the device's calibration dump again ([LogAndStreamProtocol.readCalibrationDump], C ABI
  /// 27): completes with it once READY again, the calibrations in use taken from it. Fails with the
  /// result's message when no whole dump was read: its length reads more than a dump holds (an
  /// erased calibration memory), the firmware has none, or it did not finish.
  Future<Uint8List> readCalibrationDump() => _readAgain(
    protocol.readCalibrationDump,
    0x9A,
    _step * 2,
    'the calibration dump read',
    () => protocol.calibrationDump,
  );

  Future<Uint8List> _readAgain(
    Output Function() call,
    int opcode,
    Duration timeout,
    String what,
    Uint8List? Function() held,
  ) async {
    final (bytes, message) = await _stepOf(
      () => _wait<(Uint8List?, String)>(timeout, what, (event, resolve) {
        if (event?.type != EventType.commandResult || event!.values[1] != opcode) return false;
        resolve((event.values[0] != 0 ? held() : null, event.message ?? ''));
        return true;
      }),
      call,
    );
    return bytes ?? (throw SessionException(message));
  }

  /// Starts logging to the device's SD card; completes with its result. The device then logs on
  /// its own, and the session stays READY.
  Future<CommandResult> startLogging() => _resultOf(EventType.loggingResult, protocol.startLogging, 'SD logging');

  /// Stops logging to the device's SD card; completes with its result.
  Future<CommandResult> stopLogging() => _resultOf(EventType.loggingResult, protocol.stopLogging, 'SD logging');

  /// The firmware's factory test; completes with its result once the session is READY again. The
  /// everything and chips suites (0 and 2) write a test file to the device's SD card, and delete it.
  /// [onText] hears each part of the report as it comes (C ABI 27), in order; joined, the result's
  /// report.
  Future<FactoryTestResult> factoryTest(int suite, {void Function(String text)? onText}) {
    FactoryTestResult? result;
    return _stepOf(
      () => _wait<FactoryTestResult>(_factoryTest, 'the factory test', (event, resolve) {
        if (event?.type == EventType.factoryTestReportText) onText?.call(event!.message ?? '');
        if (event?.type == EventType.factoryTestResult) result = event!.factoryTest;
        if (result == null || protocol.state == State.factoryTesting) return false;
        resolve(result!);
        return true;
      }),
      () => protocol.startFactoryTest(suite),
    );
  }

  /// Reads the Bluetooth module's version; completes with the module's own text.
  Future<String> readBluetoothModuleVersion() => _stepOf(
    () => _waitForEvent(EventType.commandResult, _step, "the Bluetooth module's version", (e) => e.message ?? ''),
    protocol.readBluetoothModuleVersion,
  );

  /// Flips the red LED, also while streaming; completes with its result.
  Future<CommandResult> toggleLed() => _resultOf(EventType.commandResult, protocol.toggleLed, 'the red LED toggle');

  /// Has the device rewrite its SD configuration file; completes with its result.
  Future<CommandResult> updateSdLogConfig() =>
      _resultOf(EventType.commandResult, protocol.updateSdLogConfig, 'the SD configuration file update');

  /// The SD card's free and total space; its figures are the free and total KiB. Every SD call
  /// completes with its result, complete or not: its message says why not.
  Future<SdResult> sdFreeSpace() => _sdCall(protocol.sdFreeSpace, _sdFreeSpace, 'the SD free space');

  /// Up to 16 entries of a directory from the [start]th.
  Future<SdResult> sdListDirectory(String path, {int start = 0}) =>
      _sdCall(() => protocol.sdListDirectory(path, start: start), _step, 'the SD listing of $path');

  /// Every entry of a directory, asked for 16 at a time until none follow; fails with an
  /// [SdListingException] for a listing that is not complete, which carries its result and the
  /// firmware's status.
  Future<List<SdEntry>> sdListAll(String path) async {
    final entries = <SdEntry>[];
    for (;;) {
      final r = await sdListDirectory(path, start: entries.length);
      if (!r.complete) throw SdListingException(path, r, entries.length);
      entries.addAll(r.entries);
      if (r.figures.length < 2 || r.figures[1] != 1 || r.entries.isEmpty) return entries;
    }
  }

  /// A file's or directory's size and date.
  Future<SdResult> sdFileInfo(String path) => _sdCall(() => protocol.sdFileInfo(path), _step, 'the SD file $path');

  /// Deletes a file or an empty directory inside data/, or events/ and audio/ on firmware
  /// that writes them.
  Future<SdResult> sdDelete(String path) => _sdCall(() => protocol.sdDelete(path), _step, 'the SD delete of $path');

  /// Downloads a file from [offset] to its end: [onData] gets each verified run of bytes, in order,
  /// with its offset in the file; completes with the result once READY again. The protocol ends
  /// every download itself, so this does not time out. [sdAbort] stops it.
  Future<SdResult> sdDownload(String path, {int offset = 0, void Function(int offset, Uint8List bytes)? onData}) {
    SdResult? result;
    return _stepOf(
      () => _wait<SdResult>(null, 'the SD download of $path', (event, resolve) {
        if (event?.type == EventType.sdData) onData?.call(event!.sdOffset!, event.packet!);
        if (event?.type == EventType.sdResult) result = event!.sd;
        if (result == null || protocol.state == State.transferring) return false;
        resolve(result!);
        return true;
      }),
      () => protocol.sdDownload(path, offset: offset),
    );
  }

  /// Stops the download under way, if one is: its future completes with a result that is not
  /// complete.
  void sdAbort() {
    if (_ended == null && !_closed) _apply(protocol.sdAbort());
  }

  /// Reads the device's name record; completes with its result, the record then `protocol.names`.
  Future<NamesResult> readNames() => _namesCall(protocol.readNames, 'the names read');

  /// Writes the device's names and reads them back.
  Future<NamesResult> writeNames(Names names) => _namesCall(() => protocol.writeNames(names), 'the names write');

  /// Writes this hardware's stock names.
  Future<NamesResult> restoreStockNames() => _namesCall(protocol.restoreStockNames, 'the names write');

  /// Arms or disarms the reboot on disconnect.
  Future<CommandResult> setRebootOnDisconnect(bool arm) =>
      _resultOf(EventType.commandResult, () => protocol.setRebootOnDisconnect(arm), 'the reboot on disconnect');

  /// The firmware's data-rate test for [durationMs]; completes with its result.
  Future<DataRateResult> dataRateTest(int durationMs) => _stepOf(
    () => _waitForEvent(
      EventType.dataRateResult,
      _step + Duration(milliseconds: durationMs),
      'the data-rate test',
      (e) => DataRateResult(e.dataRate!, e.message ?? ''),
    ),
    () => protocol.startDataRateTest(durationMs),
  );

  /// Reads the battery now, also while streaming.
  Future<Battery> readBattery() =>
      _stepOf(() => _waitForEvent(EventType.battery, _step, 'the battery', (e) => e.battery!), protocol.readBattery);

  /// Reads the device's status now, also while streaming.
  Future<DeviceStatus> readStatus() =>
      _stepOf(() => _waitForEvent(EventType.status, _step, 'the status', (e) => e.status!), protocol.readStatus);

  /// Asks whether the firmware has the event channel, changing nothing (C ABI 22); completes with
  /// its result, complete if the device acknowledged it, and [eventChannel] then answers.
  Future<EventStreamResult> probeEventChannel() => _stepOf(
    () => _waitForEvent(EventType.eventStreamResult, _step, 'the event channel probe', (e) => e.eventStream!),
    protocol.probeEventChannel,
  );

  /// Opts this link in to the event channel's records, or out; completes with its result. Once in,
  /// each record is an EVENT_RECORD to [onEvent] (`Event.eventRecord`), the inputs' state first,
  /// in any state, until it is opted out or the link drops.
  Future<EventStreamResult> setEventStream(bool enabled) => _stepOf(
    () => _waitForEvent(EventType.eventStreamResult, _step, 'the event stream', (e) => e.eventStream!),
    () => protocol.setEventStream(enabled),
  );

  /// Reads the event channel's status; completes with it. Fails, with the library's reason, where
  /// the device has not said it has the event channel ([probeEventChannel]): nothing is sent.
  Future<EventChannelStatus> readEventChannelStatus() => _stepOf(
    () => _waitForEvent(EventType.eventChannelStatus, _step, "the event channel's status", (e) => e.eventChannelStatus!),
    protocol.readEventChannelStatus,
  );

  /// Asks whether the firmware records audio (C ABI 22); completes with what the probe found, and
  /// [audio] then answers. Only LogAndStream v1.01.025 is sent anything, and is given a second to
  /// answer.
  Future<AudioSupport> probeAudio() => _stepOf(
    () => _waitForEvent(EventType.audioSupport, _step, 'the audio probe', (e) => e.audioSupport!),
    protocol.probeAudio,
  );

  /// Reads the audio recorder's status; completes with it. Fails, with the library's reason, where
  /// the device has not said it records audio ([probeAudio]): nothing is sent.
  Future<AudioStatus> readAudioStatus() => _stepOf(
    () => _waitForEvent(EventType.audioStatus, _step, "the audio recorder's status", (e) => e.audioStatus!),
    protocol.readAudioStatus,
  );

  /// Updates the Bluetooth module of a Shimmer3R on LogAndStream v1.01.022 or later with [image]
  /// (an IF820 OTA image), over the link's update channel: completes with the update's result,
  /// complete or not. Refused before anything is sent unless the session is READY with nothing
  /// under way and the link has an update channel. While it runs every other command is refused.
  /// [cancel] completing cancels it: before VERIFY the module is sent ABORT and keeps its firmware;
  /// after VERIFY the update runs to its end. Once the update has dropped the link, or the module
  /// has taken the image (it restarts, dropping the link), the session is over.
  Future<ModuleUpdateResult> updateModule(
    List<int> image, {
    int firstChunk = 0,
    void Function(int sent, int total)? onProgress,
    void Function(String text)? onStatus,
    Future<void>? cancel,
  }) {
    if (_ended != null) return Future.error(SessionException(_ended!));
    if (_closed) return Future.error(const SessionException('the session is closed'));
    if (_updating != null) return Future.error(const SessionException("the Bluetooth module's update is running"));
    if (protocol.state != State.ready || _waiters.isNotEmpty) {
      return Future.error(
        SessionException(
          'the update needs the device READY with nothing under way (the protocol is ${protocol.state.name})',
        ),
      );
    }
    final unsupported = protocol.if820Unsupported;
    if (unsupported != null) return Future.error(SessionException(unsupported));
    final channel = link.moduleUpdate();
    if (channel == null) {
      return Future.error(SessionException('this link (${link.description}) has no Bluetooth module update channel'));
    }
    final update = If820Update(image, firstChunk: firstChunk);
    // The protocol rests: nothing of its own goes out beside the update's writes.
    _timer?.cancel();
    final completer = Completer<ModuleUpdateResult>();
    Timer? timer;
    var done = false;

    void finish(ModuleUpdateResult result) {
      done = true;
      timer?.cancel();
      unawaited(channel.close());
      update.dispose();
      _updating = null;
      if (_closeAfterUpdate) {
        unawaited(close());
      } else {
        _schedule();
      }
      completer.complete(result);
    }

    late void Function(List<If820Step> Function()) feed;
    void onChannelStatus(int status) => feed(() => update.status(status, monotonicMs()));
    void onChannelLost() => feed(() => update.linkLost(monotonicMs()));
    void onCancel() => feed(() => update.cancel(monotonicMs()));

    feed = (next) {
      if (done) return;
      for (final s in next()) {
        switch (s) {
          case If820Open(:final attempt) || If820Reconnect(:final attempt):
            final opening = s is If820Open ? channel.open(onChannelStatus, onChannelLost) : channel.reconnect();
            opening.then(
              (service) => feed(() => update.opened(attempt, service, monotonicMs())),
              onError: (Object e) => feed(
                () => update.openFailed(
                  attempt,
                  '$e',
                  transient: e is UpdateChannelException ? e.transient : true,
                  monotonicMs: monotonicMs(),
                ),
              ),
            );
          case If820Drop():
            channel.drop();
          case If820Write(:final id, :final toData, :final bytes):
            channel
                .write(toData, bytes)
                .then(
                  (_) => feed(() => update.written(id, true, monotonicMs())),
                  onError: (Object _) => feed(() => update.written(id, false, monotonicMs())),
                );
          case If820Progress(:final sent, :final total):
            onProgress?.call(sent, total);
          case If820Status(:final text):
            onStatus?.call(text);
          case If820Finished(:final result):
            finish(result);
            return;
        }
      }
      timer?.cancel();
      final deadline = update.nextDeadline;
      if (deadline != null) {
        final wait = deadline - monotonicMs();
        timer = Timer(Duration(milliseconds: wait > 0 ? wait : 0), () => feed(() => update.tick(monotonicMs())));
      }
    };
    _updating = onCancel;
    cancel?.then((_) => onCancel());
    feed(() => update.start(monotonicMs()));
    return completer.future;
  }

  /// Ends the session and the link. Anything still awaited fails; a module update under way is
  /// cancelled.
  Future<void> close() async {
    _updating?.call();
    if (_closed) return;
    _closed = true;
    _timer?.cancel();
    _failWaiters(const SessionException('the session was closed'));
    await _writing;
    await link.close();
    protocol.dispose();
  }

  // Internals

  Future<ConfigurationResult> _configurationWrite(Output Function() call) => _stepOf(
    () => _waitForEvent(
      EventType.configurationResult,
      _step * 2,
      'the configuration write',
      (e) => ConfigurationResult(e.values[0] != 0, e.values[1], e.message ?? ''),
    ),
    call,
  );

  Future<CommandResult> _resultOf(EventType type, Output Function() call, String what) =>
      _stepOf(() => _waitForEvent(type, _step, what, (e) => CommandResult(e.values[0] != 0, e.message ?? '')), call);

  Future<SdResult> _sdCall(Output Function() call, Duration timeout, String what) =>
      _stepOf(() => _waitForEvent(EventType.sdResult, timeout, what, (e) => e.sd!), call);

  Future<NamesResult> _namesCall(Output Function() call, String what) =>
      _stepOf(() => _waitForEvent(EventType.namesResult, _step, what, (e) => e.names!), call);

  /// Waits for a step's result, armed before the call's events are handled, so no reply can be
  /// missed. The call is made first, so one that throws (a value it does not take) leaves nothing
  /// waiting. A call the library refused (it wrote nothing, and its DISCARDED says why: the
  /// session's state cannot take it, or the device lacks what it needs) fails at once with that
  /// reason, and the session goes on.
  Future<T> _stepOf<T>(Future<T> Function() waitFor, Output Function() call) {
    if (_ended != null) return Future.error(SessionException(_ended!));
    if (_closed) return Future.error(const SessionException('the session is closed'));
    if (_updating != null) return Future.error(const SessionException("the Bluetooth module's update is running"));
    final out = call();
    final notSent = out.writes.isEmpty ? out.events.where((e) => e.type == EventType.discarded).firstOrNull : null;
    final result = notSent == null
        ? waitFor()
        : Future<T>.error(SessionException(notSent.message ?? 'the call was not sent'));
    _apply(out);
    return result;
  }

  /// One call's output: its writes queued, its events handled, the next tick scheduled.
  void _apply(Output out) {
    for (final w in out.writes) {
      _writing = _writing.then((_) => link.write(w)).catchError((Object e) => _end('a write failed: $e'));
    }
    for (final e in out.events) {
      _onEvent(e);
    }
    for (final w in List.of(_waiters)) {
      if (w.check(null)) _waiters.remove(w);
    }
    if (!_closed && protocol.state == State.failed) _end('the protocol failed');
    _schedule();
  }

  void _onEvent(Event e) {
    onEvent?.call(e, this);
    switch (e.type) {
      case EventType.sample:
        onSample?.call(e.values, this);
      case EventType.initialised:
        identity = e.message;
      case EventType.battery:
        battery = e.battery;
      case EventType.status:
        status = e.status;
      case EventType.error || EventType.linkLost:
        _end(e.message ?? e.type.name);
        return;
      default:
    }
    for (final w in List.of(_waiters)) {
      if (w.check(e)) _waiters.remove(w);
    }
  }

  void _schedule() {
    _timer?.cancel();
    if (_closed || _updating != null) return;
    final deadline = protocol.nextDeadline;
    if (deadline == null) return;
    final wait = deadline - monotonicMs();
    _timer = Timer(Duration(milliseconds: wait > 0 ? wait : 0), () {
      if (!_closed) _apply(protocol.tick());
    });
  }

  /// The session cannot go on: every wait fails, the link closes, and onEnded hears why.
  void _end(String reason) {
    if (_ended != null || _closed) return;
    _ended = reason;
    _failWaiters(SessionException(reason));
    onEnded?.call(reason, this);
    // An update runs on: it may have dropped the link itself, and reconnects on its own. The link
    // is closed once it has ended.
    if (_updating != null) {
      _closeAfterUpdate = true;
    } else {
      unawaited(close());
    }
  }

  void _failWaiters(Object error) {
    final waiters = List.of(_waiters);
    _waiters.clear();
    for (final w in waiters) {
      w.fail(error);
    }
  }

  Future<void> _waitForState(List<State> states, Duration timeout, String what) =>
      _wait<void>(timeout, what, (event, resolve) {
        if (event != null || !states.contains(protocol.state)) return false;
        resolve(null);
        return true;
      });

  Future<T> _waitForEvent<T>(EventType type, Duration timeout, String what, T Function(Event e) take) =>
      _wait<T>(timeout, what, (event, resolve) {
        if (event?.type != type) return false;
        resolve(take(event!));
        return true;
      });

  /// Waits for [settle] to settle it, failing after [timeout], or never for null.
  Future<T> _wait<T>(Duration? timeout, String what, bool Function(Event? event, void Function(T) resolve) settle) {
    if (_ended != null) return Future.error(SessionException(_ended!));
    if (_closed) return Future.error(const SessionException('the session is closed'));
    final completer = Completer<T>();
    late _Waiter waiter;
    final timer = timeout == null
        ? null
        : Timer(timeout, () {
            _waiters.remove(waiter);
            completer.completeError(
              SessionException(
                '$what did not finish within ${timeout.inMilliseconds / 1000} s '
                '(the protocol is ${protocol.state.name})',
              ),
            );
          });
    waiter = _Waiter(
      (event) => settle(event, (value) {
        timer?.cancel();
        if (!completer.isCompleted) completer.complete(value);
      }),
      (error) {
        timer?.cancel();
        if (!completer.isCompleted) completer.completeError(error);
      },
    );
    _waiters.add(waiter);
    return completer.future;
  }
}
