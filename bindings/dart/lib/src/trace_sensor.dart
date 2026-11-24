// The recorded sensor (bindings/HOST.md): a Shimmer, a dock, a base or a Verisense that answers from
// conformance traces (conformance/traces), for trying a host, an app or a test with no hardware on
// the desk. It is the core's (C ABI 25, `recorded_*`): what it answers, and how, is the library's,
// the same in every binding. This file only keeps time and moves bytes.

import 'dart:async';
import 'dart:ffi';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import 'core.dart';
import 'errors.dart';
import 'if820_update.dart';
import 'link.dart';
import 'native.dart';

final _finalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerRecordedSensor>)>>(
    shimmer_logandstream_recorded_free,
  ).cast(),
);

/// What a recorded sensor answers, from its traces, by the C ABI's fixed codes (SHIMMER_RECORDED_).
enum RecordedProtocol {
  /// LogAndStream over Bluetooth: a Shimmer3 or Shimmer3R.
  logAndStream(SHIMMER_RECORDED_LOGANDSTREAM),

  /// The dock protocol, on a USB port (`dock_capture_view`).
  dock(SHIMMER_RECORDED_DOCK),

  /// A multi-slot base's command port (`smart_dock_capture_view`).
  smartDock(SHIMMER_RECORDED_SMART_DOCK),

  /// A Verisense over BLE (`verisense_session_*`).
  verisense(SHIMMER_RECORDED_VERISENSE);

  const RecordedProtocol(this.code);
  final int code;

  static RecordedProtocol? fromCode(int code) => values.where((p) => p.code == code).firstOrNull;
}

/// The writes a [RecordedSensor.holdReplies] holds.
final class HeldReplies {
  HeldReplies._(this._sensor, this._id);
  final RecordedSensor _sensor;
  final int _id;

  /// How many writes are held, not yet answered.
  int get held => shimmer_logandstream_recorded_held(_sensor._handle, _id);

  /// Answers each held write, in order, as if it had just been made, on a link still open, and
  /// holds no more.
  void release() {
    check(shimmer_logandstream_recorded_release(_sensor._handle, _id, monotonicMs()));
    _sensor._carryOut();
  }
}

/// One device answering from recordings, across the links a host opens to it: a Shimmer3 or
/// Shimmer3R, a dock, a base or a Verisense, as its traces say.
///
///     final sensor = RecordedSensor([File('shimmer3r_session.trace').readAsStringSync()]);
///     final session = ShimmerSession(sensor.link());
///     await session.start();          // opens it at once: it has nothing to connect to
///
/// It is not a simulation. It answers what was recorded: each write as the first trace that
/// recorded it answered it, in turn, the last answer again after that, else as the first recorded
/// write of its kind, else not at all. What a replay cannot give, the device keeps, across links: the
/// link's checksum mode (each link starts with none), its memory read back as written, its clock,
/// its red LED, and the Bluetooth module's version after an update. Each link ([link], a
/// [TraceSensor]) starts its answers afresh.
///
/// Its test hooks hold the answers to the writes that match until released, answer the next with a
/// given reply, push bytes unasked, and drop the link, whatever the protocol (bindings/HOST.md). A
/// match is the bytes a write starts with: `[0x95]` for a LogAndStream opcode, a Verisense request's
/// header. The hooks are the device's, so they last across its links.
///
/// One object serves one isolate. Its native memory is freed by [dispose], or when it is garbage
/// collected.
final class RecordedSensor implements Finalizable {
  /// [traces] are the text of each trace, the first taking precedence where two record a write. A
  /// trace with no header line is taken as a protocol trace's writes and receives. [minReplyMs] is
  /// the least time before a reply, so that none arrives inside the write that asked for it: 2 ms
  /// by default.
  factory RecordedSensor(List<String> traces, {String? name, int? minReplyMs}) {
    final s = _make(traces);
    final protocol =
        RecordedProtocol.fromCode(shimmer_logandstream_recorded_answers(s)) ?? RecordedProtocol.logAndStream;
    final sensor = RecordedSensor._(
      s,
      protocol,
      name ?? (protocol == RecordedProtocol.verisense ? 'Verisense (recorded)' : 'Shimmer3R (recorded)'),
    );
    if (minReplyMs != null) sensor._option(SHIMMER_RECORDED_MIN_REPLY_MS, minReplyMs);
    return sensor;
  }

  RecordedSensor._(this._s, this.protocol, this.name) {
    _finalizer.attach(this, _s.cast(), detach: this);
  }

  static Pointer<ShimmerRecordedSensor> _make(List<String> traces) {
    checkAbi();
    final s = shimmer_logandstream_recorded_new();
    if (s == nullptr) throw StateError('the shimmer-logandstream library could not make a recorded sensor');
    for (final trace in traces) {
      final code = using((a) => shimmer_logandstream_recorded_add_trace(s, stringIn(a, trace)));
      if (code < 0) {
        shimmer_logandstream_recorded_free(s);
        throw InvalidArgument('not a trace the recorded sensor answers from: ${trace.split('\n').first}');
      }
    }
    return s;
  }

  /// The device's name, for showing.
  final String name;

  /// What it answers.
  final RecordedProtocol protocol;

  /// It answers a Verisense's requests: it was given Verisense session traces.
  bool get verisense => protocol == RecordedProtocol.verisense;

  /// Every write any of its links made, in order.
  final List<Uint8List> writes = [];

  Pointer<ShimmerRecordedSensor> _s;
  TraceSensor? _open;
  _RecordedUpdateChannel? _update;

  /// Frees the core's sensor now: it answers nothing more. The object cannot be used afterwards.
  void dispose() {
    if (_s == nullptr) return;
    _finalizer.detach(this);
    shimmer_logandstream_recorded_free(_s);
    _s = nullptr;
  }

  Pointer<ShimmerRecordedSensor> get _handle {
    if (_s == nullptr) throw StateError('this recorded sensor has been disposed of');
    return _s;
  }

  /// A link for one connection: answered afresh, the device's state kept.
  TraceSensor link() => TraceSensor._(this);

  // The test hooks

  /// Holds the answers to every write that starts with [match] from now until released, whichever
  /// link makes it: the write is taken, and answered only on [HeldReplies.release], if its link is
  /// still open.
  HeldReplies holdReplies(List<int> match) {
    final id = using((a) => shimmer_logandstream_recorded_hold(_handle, bytesIn(a, match), match.length));
    if (id == 0) throw const InvalidArgument('a hold matches the bytes a write starts with: at least one');
    return HeldReplies._(this, id);
  }

  /// Answers the next write that starts with [match] with [reply] instead of its recording, which is
  /// left for the write after it: a NACK, a reply cut short, another property's. Once. On
  /// LogAndStream the reply is a frame given without the link's checksum, which the device adds.
  void failNext(List<int> match, List<int> reply) => using(
    (a) => check(
      shimmer_logandstream_recorded_fail_next(
        _handle,
        bytesIn(a, match),
        match.length,
        bytesIn(a, reply),
        reply.length,
      ),
    ),
  );

  /// The device sends these bytes now, unasked: a status push, an event record. On LogAndStream they
  /// are a frame without the link's checksum, which the device adds. Nothing if no link is open.
  void push(List<int> bytes) {
    using((a) => check(shimmer_logandstream_recorded_push(_handle, bytesIn(a, bytes), bytes.length, monotonicMs())));
    _carryOut();
  }

  /// Drops the open link, as a device going out of range would: its `onLost` gets [reason], and
  /// writes fail. False if no link is open.
  bool drop([String reason = 'the link dropped']) {
    if (_open == null) return false;
    using((a) => check(shimmer_logandstream_recorded_drop(_handle, stringIn(a, reason))));
    _carryOut();
    return true;
  }

  // Its Bluetooth module

  /// What the Bluetooth module reports (GET_BT_VERSION_STR) once an update has been verified and the
  /// module has restarted. Unset, it reports what was recorded.
  void setVersionAfterUpdate(String text) =>
      using((a) => check(shimmer_logandstream_recorded_set_version_after_update(_handle, stringIn(a, text))));

  /// How the module update channel behaves, a healthy IF820's by default. A data write longer than
  /// [stallAbove] bytes is never written, as on a link short of airtime; each data byte takes
  /// [byteDelayMs] to write; with [lateRestart], the device reports its old version for one more
  /// connection after the module restarts; with [refuseVerify], the module refuses every VERIFY.
  /// What is not given stays as it was.
  void setUpdateOptions({int? stallAbove, int? byteDelayMs, bool? lateRestart, bool? refuseVerify}) {
    if (stallAbove != null) _option(SHIMMER_RECORDED_UPDATE_STALL_ABOVE, stallAbove);
    if (byteDelayMs != null) _option(SHIMMER_RECORDED_UPDATE_BYTE_DELAY_MS, byteDelayMs);
    if (lateRestart != null) _option(SHIMMER_RECORDED_UPDATE_LATE_RESTART, lateRestart ? 1 : 0);
    if (refuseVerify != null) _option(SHIMMER_RECORDED_UPDATE_REFUSE_VERIFY, refuseVerify ? 1 : 0);
  }

  // Internals

  void _option(int option, int value) => check(shimmer_logandstream_recorded_set_option(_handle, option, value));

  /// A link opens: another still open is over.
  void _opened(TraceSensor link) {
    final was = _open;
    if (was != null && !identical(was, link)) was._ended();
    _open = link;
    check(shimmer_logandstream_recorded_open(_handle, monotonicMs()));
    _carryOut();
  }

  /// A link writes.
  void _written(TraceSensor link, Uint8List bytes) {
    if (!identical(_open, link)) throw StateError('the link is closed');
    writes.add(Uint8List.fromList(bytes));
    final code = using(
      (a) => shimmer_logandstream_recorded_write(_handle, bytesIn(a, bytes), bytes.length, monotonicMs()),
    );
    if (code == SHIMMER_ERROR_REFUSED) throw StateError('the link is closed');
    check(code);
    _carryOut();
  }

  /// A link closes.
  void _closed(TraceSensor link) {
    if (!identical(_open, link)) return;
    _open = null;
    if (_s == nullptr) return;
    check(shimmer_logandstream_recorded_close(_s));
    _carryOut();
  }

  /// Carries out what the device does, in order: after every call into the core.
  void _carryOut() {
    if (_s == nullptr) return;
    final s = _s;
    using((a) {
      final count = a<Uint32>();
      for (
        var kind = shimmer_logandstream_recorded_next_action(s);
        kind != SHIMMER_RECORDED_ACTION_NONE;
        kind = shimmer_logandstream_recorded_next_action(s)
      ) {
        final after = Duration(milliseconds: shimmer_logandstream_recorded_action_after_ms(s));
        switch (kind) {
          case SHIMMER_RECORDED_ACTION_SEND:
            final id = shimmer_logandstream_recorded_action_id(s);
            final bytes = bytesOf(shimmer_logandstream_recorded_action_bytes(s, count), count.value);
            // Reported sent as it goes, before the host has it: a STOP made in answer then finds the
            // stream where it got to.
            _open?._schedule(after, () {
              if (_s != nullptr) {
                check(shimmer_logandstream_recorded_sent(_s, id));
                _carryOut();
              }
              return bytes;
            });
          case SHIMMER_RECORDED_ACTION_CANCEL:
            _open?._cancel();
          case SHIMMER_RECORDED_ACTION_LOST:
            final said = string(shimmer_logandstream_recorded_action_text(s)) ?? '';
            final ended = _open;
            _open = null;
            ended?._lost(said.isEmpty ? 'the link dropped' : said);
          case SHIMMER_RECORDED_ACTION_DROP_AFTER:
            final why = string(shimmer_logandstream_recorded_action_text(s)) ?? '';
            Timer(after, () {
              if (_s != nullptr) drop(why.isEmpty ? 'the link dropped' : why);
            });
          case SHIMMER_RECORDED_ACTION_UPDATE_OPENED:
            final opened = _update;
            Timer(after, () => opened?._opened());
          case SHIMMER_RECORDED_ACTION_UPDATE_WRITTEN:
            final written = _update;
            Timer(after, () => written?._written());
          case SHIMMER_RECORDED_ACTION_UPDATE_STATUS:
            final channel = _update;
            final status = shimmer_logandstream_recorded_action_status(s);
            Timer(after, () => channel?._status(status));
        }
        // An action this binding does not know (the library is newer than it) is passed over.
      }
    });
  }
}

/// A link to a recorded sensor, for one connection (bindings/HOST.md, the Recorded link): made by
/// [RecordedSensor.link], or as a sensor of its own, `TraceSensor(traces)`, for a host that
/// connects once.
final class TraceSensor implements Link {
  /// A [RecordedSensor] of its own and its one link: [traces] are the text of each trace, the first
  /// taking precedence where two record a write; [minReplyMs] is the least time before a reply.
  TraceSensor(List<String> traces, {String? name, int? minReplyMs})
    : this._(RecordedSensor(traces, name: name, minReplyMs: minReplyMs));

  TraceSensor._(this.sensor);

  /// The device it is a link to, whose state and test hooks last across its links.
  final RecordedSensor sensor;

  @override
  String get name => sensor.name;

  @override
  String get description => 'Recorded';

  /// It answers a Verisense's requests.
  bool get verisense => sensor.verisense;

  /// Every write the host made on this link, in order.
  final List<Uint8List> writes = [];

  void Function(Uint8List)? _onBytes;
  void Function(String)? _onLost;
  final _timers = <Timer>{};
  bool _closed = false;

  @override
  Future<void> open(void Function(Uint8List bytes) onBytes, void Function(String reason) onLost) async {
    if (_onBytes != null) throw StateError('a link is opened once');
    if (_closed) throw StateError('the link is closed');
    _onBytes = onBytes;
    _onLost = onLost;
    sensor._opened(this);
  }

  @override
  Future<void> write(Uint8List bytes) async {
    if (_closed || _onBytes == null) throw StateError('the link is closed');
    writes.add(Uint8List.fromList(bytes));
    sensor._written(this, bytes);
  }

  @override
  Future<void> close() async {
    if (_closed) return;
    _closed = true;
    _cancel();
    sensor._closed(this);
  }

  /// Holds the answers to the writes that start with [match] until released ([RecordedSensor]).
  HeldReplies holdReplies(List<int> match) => sensor.holdReplies(match);

  /// Answers the next write that starts with [match] with [reply] ([RecordedSensor]).
  void failNext(List<int> match, List<int> reply) => sensor.failNext(match, reply);

  /// The device sends these bytes now, unasked ([RecordedSensor]).
  void push(List<int> bytes) => sensor.push(bytes);

  /// The link drops, as a device going out of range would.
  void drop([String reason = 'the link dropped']) {
    if (!_closed) sensor.drop(reason);
  }

  /// A Bluetooth module update channel answering as a healthy IF820 would (bindings/CAPTURE.md):
  /// any image taken, checked against VERIFY's CRC-32, and after a good VERIFY the module restarts,
  /// which drops the link. [RecordedSensor.setUpdateOptions] makes it less healthy.
  @override
  UpdateChannel moduleUpdate() => _RecordedUpdateChannel(sensor);

  /// Sends what [bytes] gives after [after], unless cancelled or the link has ended.
  void _schedule(Duration after, Uint8List Function() bytes) {
    late Timer timer;
    timer = Timer(after, () {
      _timers.remove(timer);
      if (_closed) return;
      _onBytes?.call(bytes());
    });
    _timers.add(timer);
  }

  /// Cancels every send not yet made.
  void _cancel() {
    for (final t in _timers) {
      t.cancel();
    }
    _timers.clear();
  }

  /// The device dropped the link.
  void _lost(String reason) {
    if (_closed) return;
    _closed = true;
    _cancel();
    _onLost?.call(reason);
  }

  /// Another link to the device opened: this one is over.
  void _ended() {
    _closed = true;
    _cancel();
  }
}

/// The recorded sensor's update channel: the core's module, on the timers here.
final class _RecordedUpdateChannel implements UpdateChannel {
  _RecordedUpdateChannel(this._sensor);
  final RecordedSensor _sensor;
  void Function(int)? _onStatus;
  final _openings = <Completer<If820Service>>[];
  final _writes = <Completer<void>>[];
  bool _closed = false;

  @override
  Future<If820Service> open(void Function(int status) onStatus, void Function() onLost) {
    _onStatus = onStatus;
    _sensor._update = this;
    return _opening((s, m) => shimmer_logandstream_recorded_update_open(s, m));
  }

  @override
  Future<If820Service> reconnect() {
    _sensor._update = this;
    // A write the module never took (a stall) is abandoned: its completion must not go to a later
    // write.
    _writes.clear();
    return _opening((s, m) => shimmer_logandstream_recorded_update_reconnect(s, m));
  }

  @override
  Future<void> write(bool toData, Uint8List bytes) {
    final done = Completer<void>();
    _writes.add(done);
    try {
      using(
        (a) => check(
          shimmer_logandstream_recorded_update_write(
            _sensor._handle,
            toData ? 1 : 0,
            bytesIn(a, bytes),
            bytes.length,
            monotonicMs(),
          ),
        ),
      );
    } catch (e) {
      _writes.remove(done);
      return Future.error(e);
    }
    _sensor._carryOut();
    return done.future;
  }

  @override
  void drop() => _sensor.drop("the link was dropped for the Bluetooth module's update");

  @override
  Future<void> close() async {
    _closed = true;
    if (_sensor._s != nullptr) check(shimmer_logandstream_recorded_update_close(_sensor._s));
  }

  /// The channel opened, after its time.
  void _opened() {
    if (_openings.isNotEmpty) _openings.removeAt(0).complete(If820Service.plain);
  }

  /// The oldest write still pending was written.
  void _written() {
    if (_writes.isNotEmpty) _writes.removeAt(0).complete();
  }

  /// A status from the module; none once the channel is closed.
  void _status(int status) {
    if (!_closed) _onStatus?.call(status);
  }

  Future<If820Service> _opening(int Function(Pointer<ShimmerRecordedSensor>, int) call) {
    final opened = Completer<If820Service>();
    _openings.add(opened);
    try {
      check(call(_sensor._handle, monotonicMs()));
    } catch (e) {
      _openings.remove(opened);
      return Future.error(e);
    }
    _sensor._carryOut();
    return opened.future;
  }
}
