// The NeuroLynQ Span (C ABI 41): the USB dongle through which a host polls NeuroLynQ's nodes over an
// 802.15.4 radio.

import 'dart:ffi';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import '../core.dart';
import '../errors.dart';
import '../native.dart';
import '../types.dart';

final _finalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerNeuroLynqSpan>)>>(shimmer_host_core_neurolynq_span_free).cast(),
);

/// What a [SpanProtocol] request asked, by the C ABI's fixed codes (SHIMMER_NEUROLYNQ_SPAN_REQUEST_).
enum SpanRequest {
  readSettings(SHIMMER_NEUROLYNQ_SPAN_REQUEST_READ_SETTINGS),
  writeSettings(SHIMMER_NEUROLYNQ_SPAN_REQUEST_WRITE_SETTINGS),
  spectrumScan(SHIMMER_NEUROLYNQ_SPAN_REQUEST_SPECTRUM_SCAN),
  send(SHIMMER_NEUROLYNQ_SPAN_REQUEST_SEND),
  requestData(SHIMMER_NEUROLYNQ_SPAN_REQUEST_REQUEST_DATA),
  requestStatus(SHIMMER_NEUROLYNQ_SPAN_REQUEST_REQUEST_STATUS),
  startRecording(SHIMMER_NEUROLYNQ_SPAN_REQUEST_START_RECORDING),
  stopRecording(SHIMMER_NEUROLYNQ_SPAN_REQUEST_STOP_RECORDING),
  stopAll(SHIMMER_NEUROLYNQ_SPAN_REQUEST_STOP_ALL),
  testCommand(SHIMMER_NEUROLYNQ_SPAN_REQUEST_TEST_COMMAND),
  sync(SHIMMER_NEUROLYNQ_SPAN_REQUEST_SYNC);

  const SpanRequest(this.code);
  final int code;

  static SpanRequest? fromCode(int code) => values.where((r) => r.code == code).firstOrNull;
}

/// How a [SpanProtocol] request ended, by the C ABI's fixed codes (SHIMMER_NEUROLYNQ_SPAN_); complete to
/// unfinished are a [DockOutcome]'s codes.
enum SpanOutcome {
  complete(SHIMMER_NEUROLYNQ_SPAN_COMPLETE),

  /// The Span answered BAD_CMD to the last try: it does not take that component and property.
  badCommand(SHIMMER_NEUROLYNQ_SPAN_BAD_COMMAND),

  /// The Span answered BAD_ARG to the last try.
  badArgument(SHIMMER_NEUROLYNQ_SPAN_BAD_ARGUMENT),

  /// The Span answered BAD_CRC to the last try.
  badCrc(SHIMMER_NEUROLYNQ_SPAN_BAD_CRC),

  /// No reply to the last try within 2000 ms, or no answer from the node within 2000 ms.
  unanswered(SHIMMER_NEUROLYNQ_SPAN_UNANSWERED),

  /// Not used: a damaged frame ends no request.
  damagedReply(SHIMMER_NEUROLYNQ_SPAN_DAMAGED_REPLY),

  /// A reply that does not hold what its property holds.
  malformedReply(SHIMMER_NEUROLYNQ_SPAN_MALFORMED_REPLY),

  /// The link was lost, or the protocol failed, first.
  unfinished(SHIMMER_NEUROLYNQ_SPAN_UNFINISHED),

  /// Called before READY, or with an argument the Span or the nodes do not take: nothing was sent.
  notSent(SHIMMER_NEUROLYNQ_SPAN_NOT_SENT),

  /// A settings write the Span acknowledged and read back otherwise.
  notApplied(SHIMMER_NEUROLYNQ_SPAN_NOT_APPLIED);

  const SpanOutcome(this.code);
  final int code;

  static SpanOutcome? fromCode(int code) => values.where((o) => o.code == code).firstOrNull;
}

/// A test command's sub-command ([SpanProtocol.testCommand]), as the node's firmware numbers them
/// (FW_TEST_COMMANDS).
enum SpanTest {
  /// Start the SD card and LED test.
  sdAndLed(1),

  /// Stop the SD card test.
  stop(2),

  /// The LED test.
  leds(3),

  /// Reset the heart rate algorithm.
  heartRateReset(4),

  /// Set the red LED from the byte after it: bit 0 its state, and bit 1 with bit 0 forces it on.
  setLed(5);

  const SpanTest(this.code);
  final int code;
}

/// How a [SpanProtocol] request ended ([Event.span]): each request ends with exactly one, in the
/// order the calls were made. One not complete is a result, not a failure.
final class SpanResult {
  const SpanResult(this.request, this.outcome, this.message);

  final SpanRequest request;
  final SpanOutcome outcome;

  /// What was done, or why not.
  final String message;

  bool get complete => outcome == SpanOutcome.complete;

  /// The request and the outcome as the C ABI gives them.
  List<double> get values => [request.code.toDouble(), outcome.code.toDouble()];

  /// From SPAN_RESULT's values and message; null for codes this binding does not know.
  static SpanResult? fromValues(List<double> v, String message) {
    if (v.length < 2) return null;
    final request = SpanRequest.fromCode(v[0].toInt());
    final outcome = SpanOutcome.fromCode(v[1].toInt());
    return request == null || outcome == null ? null : SpanResult(request, outcome, message);
  }

  @override
  bool operator ==(Object other) =>
      other is SpanResult && other.request == request && other.outcome == outcome && other.message == message;

  @override
  int get hashCode => Object.hash(request, outcome, message);

  @override
  String toString() => 'SpanResult(${request.name}, ${outcome.name}, $message)';
}

/// A Span's radio settings, as it stores them.
final class SpanSettings {
  const SpanSettings({required this.channel, required this.group, required this.address, required this.windowTicks});

  /// The 802.15.4 channel, 11 to 26.
  final int channel;

  /// The group: the PAN identifier its nodes share.
  final int group;

  /// Its own address: 0 for a Span.
  final int address;

  /// The window each node's slot lasts, in ticks of 32768 Hz.
  final int windowTicks;

  /// From SPAN_SETTINGS's four values.
  static SpanSettings? fromValues(List<double> v) => v.length < 4
      ? null
      : SpanSettings(channel: v[0].toInt(), group: v[1].toInt(), address: v[2].toInt(), windowTicks: v[3].toInt());

  /// The four values, in the C ABI's order.
  List<double> get values => [channel.toDouble(), group.toDouble(), address.toDouble(), windowTicks.toDouble()];

  @override
  bool operator ==(Object other) =>
      other is SpanSettings &&
      other.channel == channel &&
      other.group == group &&
      other.address == address &&
      other.windowTicks == windowTicks;

  @override
  int get hashCode => Object.hash(channel, group, address, windowTicks);

  @override
  String toString() =>
      'SpanSettings(channel $channel, group 0x${group.toRadixString(16)}, address $address, '
      'window $windowTicks ticks)';
}

/// A Span's version, as it answers READ VER: hardware 7 and firmware identifier 11 for a Span.
final class SpanVersion {
  const SpanVersion({
    required this.hardware,
    required this.firmwareIdentifier,
    required this.major,
    required this.minor,
    required this.internalVersion,
  });

  final int hardware;
  final int firmwareIdentifier;
  final int major;
  final int minor;
  final int internalVersion;

  /// The firmware's version, e.g. "2.1.0".
  String get firmwareText => '$major.$minor.$internalVersion';

  @override
  bool operator ==(Object other) =>
      other is SpanVersion &&
      other.hardware == hardware &&
      other.firmwareIdentifier == firmwareIdentifier &&
      other.major == major &&
      other.minor == minor &&
      other.internalVersion == internalVersion;

  @override
  int get hashCode => Object.hash(hardware, firmwareIdentifier, major, minor, internalVersion);
}

/// A radio frame addressed to the Span, as it received it.
final class RadioFrame {
  const RadioFrame({
    required this.destination,
    required this.source,
    required this.am,
    required this.rssiRaw,
    required this.rssiDbm,
    required this.monotonicMs,
    required this.wallMs,
    required this.payload,
  });

  final int destination;
  final int source;

  /// The radio payload's first byte, its AM id: what it is (GET_DATA 0x9A to UART_COMMAND 0xA1).
  final int am;

  /// The received signal strength as the Span's radio gives it, signed.
  final int rssiRaw;

  /// The same in dBm: the raw value less 45, as the Java Span driver reads it (AmCommandDetails).
  final int rssiDbm;

  /// When the read that ended the frame was passed to [SpanProtocol.receive], on the monotonic clock.
  final int monotonicMs;

  /// The same, on the wall clock.
  final int wallMs;

  /// The radio payload after its AM id; empty if there is none.
  final Uint8List payload;

  /// From a radio event's first seven values, and its bytes.
  static RadioFrame? fromValues(List<double> v, Uint8List? payload) => v.length < 7
      ? null
      : RadioFrame(
          destination: v[0].toInt(),
          source: v[1].toInt(),
          am: v[2].toInt(),
          rssiRaw: v[3].toInt(),
          rssiDbm: v[4].toInt(),
          monotonicMs: v[5].toInt(),
          wallMs: v[6].toInt(),
          payload: payload ?? Uint8List(0),
        );

  /// The seven values, in the C ABI's order.
  List<double> get values => [
    destination.toDouble(),
    source.toDouble(),
    am.toDouble(),
    rssiRaw.toDouble(),
    rssiDbm.toDouble(),
    monotonicMs.toDouble(),
    wallMs.toDouble(),
  ];
}

/// A node's reading (RSP_DATA).
final class NodeData {
  const NodeData({required this.gsrRange, required this.gsrAdc, this.heartRate});

  /// The GSR range, 0 to 3.
  final int gsrRange;

  /// The GSR value as the node's ADC reads it.
  final int gsrAdc;

  /// The heart rate in beats a minute; null if the node has none.
  final int? heartRate;

  /// From NODE_DATA's values after the frame's seven.
  static NodeData? fromValues(List<double> v) => v.length < 10
      ? null
      : NodeData(gsrRange: v[7].toInt(), gsrAdc: v[8].toInt(), heartRate: v[9] < 0 ? null : v[9].toInt());

  @override
  bool operator ==(Object other) =>
      other is NodeData && other.gsrRange == gsrRange && other.gsrAdc == gsrAdc && other.heartRate == heartRate;

  @override
  int get hashCode => Object.hash(gsrRange, gsrAdc, heartRate);

  @override
  String toString() => 'NodeData(GSR range $gsrRange, ADC $gsrAdc, heart rate ${heartRate ?? 'none'})';
}

/// A node's status (RSP_STATUS).
final class NodeStatus {
  const NodeStatus({required this.status, required this.batteryAdc, required this.charger, this.usedKib});

  /// Its status bits.
  final int status;

  /// Its battery as the node's ADC reads it.
  final int batteryAdc;

  /// Its charger's status.
  final int charger;

  /// The KiB its sessions hold; null if the node sent none. The firmware's name for the field is free
  /// space, but both firmwares send the used space.
  final int? usedKib;

  /// From NODE_STATUS's values after the frame's seven.
  static NodeStatus? fromValues(List<double> v) => v.length < 11
      ? null
      : NodeStatus(
          status: v[7].toInt(),
          batteryAdc: v[8].toInt(),
          charger: v[9].toInt(),
          usedKib: v[10] < 0 ? null : v[10].toInt(),
        );

  @override
  bool operator ==(Object other) =>
      other is NodeStatus &&
      other.status == status &&
      other.batteryAdc == batteryAdc &&
      other.charger == charger &&
      other.usedKib == usedKib;

  @override
  int get hashCode => Object.hash(status, batteryAdc, charger, usedKib);

  @override
  String toString() =>
      'NodeStatus(status $status, battery ADC $batteryAdc, charger $charger, '
      '${usedKib == null ? 'no used space sent' : '$usedKib KiB used'})';
}

/// The NeuroLynQ Span (C ABI 41): the USB dongle that polls NeuroLynQ's nodes (ShimmerGQ and
/// Verisense NeuroLynQ) over an 802.15.4 radio, as the Java Span driver the NeuroLynQ desktop
/// application runs speaks to it. The dock protocol's `$` frames, at 230400 baud, 8N1, RTS on and
/// DTR off (bindings/HOST.md): its settings, a spectrum scan, and radio commands to one node or to
/// every node.
///
/// Driven as [DockProtocol] is: the host opens the Span's port (on an SR9, the FT2232H's second
/// port, the first being its bootloader's; on the nRF52840 Span, its one port), calls [connect],
/// passes every chunk it reads to [receive], calls [tick] when [nextDeadline] is due, writes each of
/// [Output.writes] as one write, and calls [linkLost] when the port goes. Both clocks default to
/// now.
///
/// Each request, [readSettings] to [sync], ends with exactly one SPAN_RESULT ([Event.span]), in the
/// order made; calls made while one is under way wait their turn. A request before READY, or with an
/// argument the Span or the nodes do not take, ends at once [SpanOutcome.notSent] and sends nothing;
/// the session goes on. A value that does not fit its field on the wire (a destination past 0xFFFF,
/// a channel past 255) throws [RefusedCall], and nothing is sent.
///
/// A request to the Span ([readSettings], [writeSettings], [spectrumScan]) waits [replyTimeoutMs]
/// for its reply and is sent again up to [retries] times; BAD_CMD, BAD_ARG and BAD_CRC end a try
/// too. The rest are radio commands, which go to one node (its address) or to every node
/// ([broadcast]); 0x0000, the Span's own address, is not sent. To one node, a command ends with the
/// node's answer, or [SpanOutcome.unanswered] 2000 ms on, and is never sent again, as the Java
/// driver never sends one again. To every node, it ends once the nodes' slots are over
/// ([setSweep]), its message counting the nodes that answered meanwhile.
///
/// The nodes' answers, and every radio frame the Span receives addressed to it, are events as they
/// come: NODE_DATA for a node's reading ([Event.nodeData]), NODE_STATUS for its status
/// ([Event.nodeStatus]), RADIO_FRAME for any other, each with its frame ([Event.frame]). A frame
/// addressed to another node is a DISCARDED, as the Java driver drops it.
///
/// One object serves one connection, from one isolate: after [linkLost] it stays DISCONNECTED and
/// ignores every call. Its native memory is freed by [dispose], or when it is garbage collected.
final class SpanProtocol implements Finalizable {
  SpanProtocol() : _s = _make() {
    _finalizer.attach(this, _s.cast(), detach: this);
  }

  static Pointer<ShimmerNeuroLynqSpan> _make() {
    checkAbi();
    final s = shimmer_host_core_neurolynq_span_new();
    if (s == nullptr) throw StateError('the shimmer-host-core library could not make a Span');
    return s;
  }

  /// How long a request to the Span waits for its reply, and a command to one node for the node's
  /// answer, as the Java Span driver waits (AmCommandDetails.TIMEOUT_RESPONSE_STANDARD).
  static const replyTimeoutMs = 2000;

  /// How many times more a request to the Span is sent, unanswered or refused
  /// (SpanComms.NUMBER_OF_COMMAND_RETRIES).
  static const retries = 3;

  /// The window each node's slot lasts by default, in ticks of 32768 Hz: 4 ms, as the NeuroLynQ
  /// application gives its nodes (SpanManager.DEFAULT_RADIO_INTERVAL_NEUROLYNQ).
  static const defaultWindowTicks = 131;

  /// The highest node address a command to every node waits for by default: the most nodes one Span
  /// polls in the NeuroLynQ application, one 4 ms window each in a 200 ms poll (SpanManager). With
  /// [defaultWindowTicks], a sweep of 200 ms.
  static const defaultHighestAddress = 50;

  /// A radio command's destination for every node at once.
  static const broadcast = 0xFFFF;

  Pointer<ShimmerNeuroLynqSpan> _s;

  /// Frees the core's Span now. The object cannot be used afterwards; a second call does nothing.
  void dispose() {
    if (_s == nullptr) return;
    _finalizer.detach(this);
    shimmer_host_core_neurolynq_span_free(_s);
    _s = nullptr;
  }

  Pointer<ShimmerNeuroLynqSpan> get _handle {
    if (_s == nullptr) throw StateError('this Span has been disposed of');
    return _s;
  }

  // Calls from the host

  /// Call once the port is open: READ VER, which must name a Span (another device fails the
  /// connection), then READ SETTINGS; a SPAN_SETTINGS, INITIALISED naming the firmware and the
  /// settings, and READY; or an ERROR and FAILED.
  Output connect({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (s, m, w) => shimmer_host_core_neurolynq_span_connect(s, m, w));

  /// Bytes read from the port, in the order they arrived, however the reads cut them.
  Output receive(List<int> data, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (s, m, w) => using((a) => shimmer_host_core_neurolynq_span_receive(s, bytesIn(a, data), data.length, m, w)),
  );

  /// Call when [nextDeadline] is due: a reply or a node's answer not come, or a sweep over.
  Output tick({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (s, m, w) => shimmer_host_core_neurolynq_span_tick(s, m, w));

  /// The port went: every request not yet ended ends [SpanOutcome.unfinished], then a LINK_LOST with
  /// the reason and DISCONNECTED, for good. Later bytes, ticks and calls are ignored.
  Output linkLost(String reason, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (s, m, w) => using((a) => shimmer_host_core_neurolynq_span_link_lost(s, stringIn(a, reason), m, w)),
  );

  /// READ SETTINGS: a SPAN_SETTINGS, then its result.
  Output readSettings({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (s, m, w) => shimmer_host_core_neurolynq_span_read_settings(s, m, w));

  /// WRITE SETTINGS, which the Span applies at once and stores, then READ SETTINGS: a SPAN_SETTINGS
  /// of what was read back, then its result, [SpanOutcome.notApplied] if that differs from what was
  /// written. A channel outside 11 to 26 is not sent. A channel past 255, or a group, address or
  /// window past 65535, throws [RefusedCall].
  Output writeSettings(SpanSettings settings, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (s, m, w) => shimmer_host_core_neurolynq_span_write_settings(
      s,
      _unsigned(settings.channel),
      _unsigned(settings.group),
      _unsigned(settings.address),
      _unsigned(settings.windowTicks),
      m,
      w,
    ),
  );

  /// READ SPECTRUM_SCAN: a SPECTRUM, then its result.
  Output spectrumScan({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (s, m, w) => shimmer_host_core_neurolynq_span_spectrum_scan(s, m, w));

  /// Any radio payload, its AM id first, 1 to 116 bytes (a longer one would overrun the Span's
  /// radio transmit buffer; another length is not sent), to [destination]. To one node it ends once
  /// written; to every node, with the sweep.
  Output send(int destination, List<int> payload, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (s, m, w) =>
        using((a) => shimmer_host_core_neurolynq_span_send(s, _unsigned(destination), bytesIn(a, payload), payload.length, m, w)),
  );

  /// GET_DATA: a node answers with its reading (NODE_DATA), or with its status (NODE_STATUS) while it
  /// starts sensing, which an idle node does on its first GET_DATA.
  Output requestData(int destination, {int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (s, m, w) => shimmer_host_core_neurolynq_span_request_data(s, _unsigned(destination), m, w));

  /// GET_STATUS, answered with the node's status (NODE_STATUS).
  Output requestStatus(int destination, {int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (s, m, w) => shimmer_host_core_neurolynq_span_request_status(s, _unsigned(destination), m, w));

  /// STARTSTOP, recording [session] (1 to 65535; 0 is not sent), answered with the node's status.
  Output startRecording(int destination, int session, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (s, m, w) => shimmer_host_core_neurolynq_span_start_recording(s, _unsigned(destination), _unsigned(session), m, w),
  );

  /// STARTSTOP, recording stopped (the node keeps sensing), answered with the node's status.
  Output stopRecording(int destination, {int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (s, m, w) => shimmer_host_core_neurolynq_span_stop_recording(s, _unsigned(destination), m, w));

  /// STARTSTOP, sensing, recording and streaming stopped, answered with the node's status.
  Output stopAll(int destination, {int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (s, m, w) => shimmer_host_core_neurolynq_span_stop_all(s, _unsigned(destination), m, w));

  /// TEST_COMMAND [sub] (another code than [SpanTest]'s is not sent), [led] sent after
  /// [SpanTest.setLed] only; answered with the node's status. [subCode] sends any code instead of
  /// [sub]'s, for a test of what the core refuses.
  Output testCommand(int destination, SpanTest sub, {int led = 0, int? subCode, int? monotonicMs, int? wallMs}) =>
      _call(
        monotonicMs,
        wallMs,
        (s, m, w) => shimmer_host_core_neurolynq_span_test_command(
          s,
          _unsigned(destination),
          _unsigned(subCode ?? sub.code),
          _unsigned(led),
          m,
          w,
        ),
      );

  /// SYNC: the host's time as ticks of 32768 Hz since 1970, stamped with the wall clock of the call
  /// that sends it (this one, or a later one if it waits its turn). A node answers only while
  /// recording with time sync on.
  Output sync(int destination, {int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (s, m, w) => shimmer_host_core_neurolynq_span_sync(s, _unsigned(destination), m, w));

  /// The window each node's slot lasts, in ticks of 32768 Hz, and the highest node address: how long
  /// a command to every node waits for the nodes' answers, as the Java host waits the window times
  /// its highest node address (SpanComms.delayForShimmerResponse). [defaultWindowTicks] and
  /// [defaultHighestAddress] until set. The window is the one the nodes hold, which the Span's own
  /// settings need not match. Takes effect from the next command to every node sent; sends nothing.
  /// Either past 65535 throws [RefusedCall].
  void setSweep(int windowTicks, int highestAddress) =>
      check(shimmer_host_core_neurolynq_span_set_sweep(_handle, _unsigned(windowTicks), _unsigned(highestAddress)));

  // Queries

  /// DISCONNECTED, CONNECTING, READY or FAILED.
  State get state {
    final code = shimmer_host_core_neurolynq_span_state(_handle);
    check(code);
    return State.fromCode(code) ?? (throw UnknownState(code));
  }

  /// When to call [tick] next, on the monotonic clock; null if nothing is pending.
  int? get nextDeadline {
    final d = shimmer_host_core_neurolynq_span_next_deadline(_handle);
    return d < 0 ? null : d;
  }

  /// The Span's version, as READ VER gave it; null before.
  SpanVersion? get spanVersion {
    final items = [
      for (var item = SHIMMER_DEVICE_HARDWARE_VERSION; item <= SHIMMER_DEVICE_FIRMWARE_INTERNAL; item++)
        shimmer_host_core_neurolynq_span_version(_handle, item),
    ];
    if (items.any((v) => v < 0)) return null;
    return SpanVersion(
      hardware: items[0],
      firmwareIdentifier: items[1],
      major: items[2],
      minor: items[3],
      internalVersion: items[4],
    );
  }

  /// The Span's radio settings as last read; null before.
  SpanSettings? get settings {
    final items = [
      for (var item = SHIMMER_NEUROLYNQ_SPAN_SETTING_CHANNEL; item <= SHIMMER_NEUROLYNQ_SPAN_SETTING_WINDOW_TICKS; item++)
        shimmer_host_core_neurolynq_span_settings(_handle, item),
    ];
    if (items.any((v) => v < 0)) return null;
    return SpanSettings(channel: items[0], group: items[1], address: items[2], windowTicks: items[3]);
  }

  // Internals

  /// A value for an unsigned 32-bit parameter: one outside it becomes the largest, which the core
  /// refuses as it refuses any value past its field, rather than passing on its low bits.
  static int _unsigned(int v) => v < 0 || v > 0xFFFFFFFF ? 0xFFFFFFFF : v;

  Output _call(int? monotonic, int? wall, int Function(Pointer<ShimmerNeuroLynqSpan>, int, int) f) {
    check(f(_handle, monotonic ?? monotonicMs(), wall ?? wallMs()));
    return _drain();
  }

  /// Everything the last call produced: every write, then every event.
  Output _drain() => using((a) {
    final s = _handle;
    final count = a<Uint32>();
    final writes = <Uint8List>[];
    for (
      var w = shimmer_host_core_neurolynq_span_next_write(s, count);
      w != nullptr;
      w = shimmer_host_core_neurolynq_span_next_write(s, count)
    ) {
      writes.add(bytesOf(w, count.value));
    }
    final events = <Event>[];
    for (
      var kind = shimmer_host_core_neurolynq_span_next_event(s);
      kind != SHIMMER_EVENT_NONE;
      kind = shimmer_host_core_neurolynq_span_next_event(s)
    ) {
      events.add(_event(kind, count));
    }
    return Output(writes, events);
  });

  Event _event(int kind, Pointer<Uint32> count) {
    final s = _handle;
    final type = EventType.fromCode(kind) ?? (throw UnknownEvent(kind));
    if (type == EventType.stateChanged) {
      final code = shimmer_host_core_neurolynq_span_event_state(s);
      return Event(type, state: State.fromCode(code) ?? (throw UnknownState(code)));
    }
    final values = doublesOf(shimmer_host_core_neurolynq_span_event_values(s, count), count.value);
    final bytes = shimmer_host_core_neurolynq_span_event_bytes(s, count);
    return Event(
      type,
      message: string(shimmer_host_core_neurolynq_span_event_text(s)),
      values: values,
      packet: bytes == nullptr ? null : bytesOf(bytes, count.value),
    );
  }
}

/// A NeuroLynQ Span's event values.
extension NeuroLynqEvent on Event {
  /// SPAN_SETTINGS's (C ABI 41).
  SpanSettings? get spanSettings => type == EventType.spanSettings ? SpanSettings.fromValues(values) : null;

  /// SPECTRUM's: one point a MHz from 2400 MHz, in dBm, null where the Span measured none.
  List<double?>? get spectrum => type == EventType.spectrum ? [for (final v in values) v.isNaN ? null : v] : null;

  /// The radio frame of a NODE_DATA, NODE_STATUS or RADIO_FRAME, as the Span received it.
  RadioFrame? get frame => type == EventType.nodeData || type == EventType.nodeStatus || type == EventType.radioFrame
      ? RadioFrame.fromValues(values, packet)
      : null;

  /// NODE_DATA's reading.
  NodeData? get nodeData => type == EventType.nodeData ? NodeData.fromValues(values) : null;

  /// NODE_STATUS's status.
  NodeStatus? get nodeStatus => type == EventType.nodeStatus ? NodeStatus.fromValues(values) : null;

  /// SPAN_RESULT's; null for codes this binding does not know.
  SpanResult? get span => type == EventType.spanResult ? SpanResult.fromValues(values, message ?? '') : null;
}
