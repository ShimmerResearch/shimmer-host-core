// A Verisense on one link, and its firmware update (C ABI 20): the session the core runs (its
// bootstrap, streaming, the operational configuration's write and the logged data's transfer), the
// retries of a connection, Nordic's Secure DFU against its bootloader, and the attempts at it.

import 'dart:ffi';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import 'core.dart';
import 'errors.dart';
import 'native.dart';
import 'types.dart';
import 'verisense.dart' show VerisenseRecord, verisenseRecordOf;

/// What a [VerisenseSession] request was, in a VERISENSE_RESULT (SHIMMER_VERISENSE_SESSION_*).
enum VerisenseSessionRequest {
  startStreaming(SHIMMER_VERISENSE_SESSION_START_STREAMING),
  stopStreaming(SHIMMER_VERISENSE_SESSION_STOP_STREAMING),
  writeOperationalConfig(SHIMMER_VERISENSE_SESSION_WRITE_OPERATIONAL_CONFIG);

  const VerisenseSessionRequest(this.code);
  final int code;

  static VerisenseSessionRequest? fromCode(int code) => values.where((r) => r.code == code).firstOrNull;
}

/// Why a [VerisenseSession] failed: its ERROR's value (SHIMMER_VERISENSE_CAUSE_*), and what a
/// [VerisenseConnectRetry] weighs.
enum VerisenseCause {
  /// A reply did not come in its time.
  timeout(SHIMMER_VERISENSE_CAUSE_TIMEOUT),
  linkLost(SHIMMER_VERISENSE_CAUSE_LINK_LOST),

  /// A reply of another property than the request's.
  unexpectedReply(SHIMMER_VERISENSE_CAUSE_UNEXPECTED_REPLY),

  /// An answer the session cannot go on from.
  refused(SHIMMER_VERISENSE_CAUSE_REFUSED);

  const VerisenseCause(this.code);
  final int code;

  static VerisenseCause? fromCode(int code) => values.where((c) => c.code == code).firstOrNull;
}

/// A write a [VerisenseSession] asks for: with response (a stream's stop, acknowledged at the ATT
/// layer) or without.
final class VerisenseWrite {
  const VerisenseWrite(this.bytes, {required this.withResponse});
  final Uint8List bytes;
  final bool withResponse;
}

/// How a [VerisenseSession] request ended: VERISENSE_RESULT's ([Event.verisenseResult]).
final class VerisenseSessionResult {
  const VerisenseSessionResult(this.request, this.complete, this.message);
  final VerisenseSessionRequest request;
  final bool complete;
  final String message;
}

/// How the logged data's transfer ended: VERISENSE_SYNC_RESULT's ([Event.verisenseSyncResult]).
final class VerisenseSyncResult {
  const VerisenseSyncResult(this.complete, this.payloads, this.message);
  final bool complete;

  /// The data responses handed over.
  final int payloads;
  final String message;
}

/// What one [VerisenseSession] call produced: the writes to make, then the events, both in order.
final class VerisenseOutput {
  const VerisenseOutput(this.writes, this.events);
  final List<VerisenseWrite> writes;
  final List<Event> events;

  bool get isEmpty => writes.isEmpty && events.isEmpty;
}

final _sessionFinalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerVerisenseSession>)>>(
    shimmer_logandstream_verisense_session_free,
  ).cast(),
);

/// A Verisense on one link (its BLE link, or a USB serial port), as the shimmer-logandstream library
/// every platform uses runs it (C ABI 20): its bootstrap, streaming, the operational
/// configuration's write and the logged data's transfer. Fed and drained as a
/// [LogAndStreamProtocol] is: [connect] once the link is open, [receive] with every notification,
/// [tick] at [nextDeadline], [linkLost] when the link goes; each returns the writes to make, in
/// order (each with response where it says so), and the events. The clock defaults to now.
///
/// Its states are a protocol's: CONNECTING the bootstrap, TRANSFERRING the transfer. Its events are
/// a protocol's where they are the same thing (STATE_CHANGED, DISCARDED, ERROR with its
/// [Event.verisenseCause]), and five of its own: VERISENSE_READY (then [production] and
/// [operational] give what the bootstrap read), VERISENSE_RESULT, VERISENSE_STREAM (a stream
/// payload, [Event.packet], to decode with a `VerisenseDataStream`), VERISENSE_SYNC_DATA (a data
/// response taken, [Event.packet]) and VERISENSE_SYNC_RESULT.
///
/// One object serves one link, from one isolate. Its native memory is freed by [dispose], or when
/// it is garbage collected.
final class VerisenseSession implements Finalizable {
  VerisenseSession() : _s = afterAbiCheck(shimmer_logandstream_verisense_session_new) {
    if (_s == nullptr) throw StateError('the shimmer-logandstream library could not make a Verisense session');
    _sessionFinalizer.attach(this, _s.cast(), detach: this);
  }

  Pointer<ShimmerVerisenseSession> _s;

  Pointer<ShimmerVerisenseSession> get _handle =>
      _s == nullptr ? throw StateError('this session has been disposed of') : _s;

  /// Frees the core's session now. The object cannot be used afterwards.
  void dispose() {
    if (_s == nullptr) return;
    _sessionFinalizer.detach(this);
    shimmer_logandstream_verisense_session_free(_s);
    _s = nullptr;
  }

  /// The link is open: the bootstrap reads the production configuration, then the operational one.
  VerisenseOutput connect({int? monotonicMs}) =>
      _call(monotonicMs, (s, m) => shimmer_logandstream_verisense_session_connect(s, m));

  /// Bytes from the link, in order, in chunks of any size (each notification as it arrived).
  VerisenseOutput receive(List<int> data, {int? monotonicMs}) => _call(
    monotonicMs,
    (s, m) => using((a) => shimmer_logandstream_verisense_session_receive(s, bytesIn(a, data), data.length, m)),
  );

  /// The deadline has come.
  VerisenseOutput tick({int? monotonicMs}) =>
      _call(monotonicMs, (s, m) => shimmer_logandstream_verisense_session_tick(s, m));

  /// The link went, not at the session's asking.
  VerisenseOutput linkLost({int? monotonicMs}) =>
      _call(monotonicMs, (s, m) => shimmer_logandstream_verisense_session_link_lost(s, m));

  /// Starts the stream, from READY: its ACK makes it STREAMING.
  VerisenseOutput startStreaming({int? monotonicMs}) =>
      _call(monotonicMs, (s, m) => shimmer_logandstream_verisense_session_start_streaming(s, m));

  /// Stops the stream: written with response, and READY at once, its ACK not waited for.
  VerisenseOutput stopStreaming({int? monotonicMs}) =>
      _call(monotonicMs, (s, m) => shimmer_logandstream_verisense_session_stop_streaming(s, m));

  /// Writes an operational configuration (`VerisenseOperationalConfig.bytes`), from READY, with the
  /// firmware's comms interlock and the Bluetooth-off guard applied to its bytes; the result's
  /// message names what they changed.
  VerisenseOutput writeOperationalConfig(List<int> config, {int? monotonicMs}) => _call(
    monotonicMs,
    (s, m) => using(
      (a) => shimmer_logandstream_verisense_session_write_operational_config(s, bytesIn(a, config), config.length, m),
    ),
  );

  /// Transfers the logged data, from READY: each data response handed over as it passes its CRC.
  VerisenseOutput sync({int? monotonicMs}) =>
      _call(monotonicMs, (s, m) => shimmer_logandstream_verisense_session_sync(s, m));

  State get state {
    final code = shimmer_logandstream_verisense_session_state(_handle);
    check(code);
    return State.fromCode(code) ?? (throw UnknownState(code));
  }

  /// When to [tick], on the monotonic clock; null for no deadline.
  int? get nextDeadline {
    final d = shimmer_logandstream_verisense_session_next_deadline(_handle);
    return d < 0 ? null : d;
  }

  /// The production configuration the device reported, as `VerisenseMessages.parsePayload` reads
  /// one; null before the bootstrap has read it, or where it is erased.
  VerisenseRecord? get production {
    final s = _handle;
    final count = shimmer_logandstream_verisense_session_production_field_count(s);
    if (count == 0) return null;
    return verisenseRecordOf(
      count,
      (i) => shimmer_logandstream_verisense_session_production_field_key(s, i),
      (i) => shimmer_logandstream_verisense_session_production_field_number(s, i),
      (i) => shimmer_logandstream_verisense_session_production_field_text(s, i),
    );
  }

  /// The operational configuration as last read or written; null before, or where it is erased.
  Uint8List? get operational => using((a) {
    final count = a<Uint32>();
    final bytes = shimmer_logandstream_verisense_session_operational(_handle, count);
    return bytes == nullptr ? null : bytesOf(bytes, count.value);
  });

  VerisenseOutput _call(int? monotonic, int Function(Pointer<ShimmerVerisenseSession>, int) f) {
    final s = _handle;
    check(f(s, monotonic ?? monotonicMs()));
    return using((a) {
      final count = a<Uint32>();
      final writes = <VerisenseWrite>[];
      for (
        var w = shimmer_logandstream_verisense_session_next_write(s, count);
        w != nullptr;
        w = shimmer_logandstream_verisense_session_next_write(s, count)
      ) {
        final bytes = bytesOf(w, count.value);
        writes.add(
          VerisenseWrite(bytes, withResponse: shimmer_logandstream_verisense_session_write_with_response(s) == 1),
        );
      }
      final events = <Event>[];
      for (
        var kind = shimmer_logandstream_verisense_session_next_event(s);
        kind != SHIMMER_EVENT_NONE;
        kind = shimmer_logandstream_verisense_session_next_event(s)
      ) {
        final type = EventType.fromCode(kind) ?? (throw UnknownEvent(kind));
        if (type == EventType.stateChanged) {
          final code = shimmer_logandstream_verisense_session_event_state(s);
          events.add(Event(type, state: State.fromCode(code) ?? (throw UnknownState(code))));
          continue;
        }
        final values = doublesOf(shimmer_logandstream_verisense_session_event_values(s, count), count.value);
        final bytes = shimmer_logandstream_verisense_session_event_bytes(s, count);
        events.add(
          Event(
            type,
            message: string(shimmer_logandstream_verisense_session_event_text(s)),
            values: values,
            packet: bytes == nullptr ? null : bytesOf(bytes, count.value),
          ),
        );
      }
      return VerisenseOutput(writes, events);
    });
  }
}

/// What to do after a Verisense connection's attempt failed ([VerisenseConnectRetry.failed]).
sealed class VerisenseRetryDecision {
  const VerisenseRetryDecision();
}

/// Try again: the retry about to be made, from 1, and why ("request-timeout",
/// "gatt-disconnected", "unexpected-response-property").
final class VerisenseRetryAgain extends VerisenseRetryDecision {
  const VerisenseRetryAgain(this.retry, this.reason);
  final int retry;
  final String reason;
}

/// The host's own disconnect came while the attempt ran.
final class VerisenseRetryCancelled extends VerisenseRetryDecision {
  const VerisenseRetryCancelled();
}

/// Not worth another, or none left.
final class VerisenseRetryGiveUp extends VerisenseRetryDecision {
  const VerisenseRetryGiveUp();
}

final _retryFinalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerVerisenseConnectRetry>)>>(
    shimmer_logandstream_verisense_connect_retry_free,
  ).cast(),
);

/// Whether a host tries a Verisense connection again, across the [VerisenseSession] of each
/// attempt: after a timeout, a link lost or an unexpected reply during the bootstrap, the retries
/// given; never once the host itself disconnected while an attempt ran ([cancel]). [begin] starts a
/// fresh round, forgetting what came before.
final class VerisenseConnectRetry implements Finalizable {
  /// [retries] retries after the first attempt.
  VerisenseConnectRetry({int retries = defaultRetries})
    : _r = afterAbiCheck(() => shimmer_logandstream_verisense_connect_retry_new(retries)) {
    if (_r == nullptr) throw StateError("the shimmer-logandstream library could not make a connection's retries");
    _retryFinalizer.attach(this, _r.cast(), detach: this);
  }

  /// The retries a host makes by default.
  static const defaultRetries = SHIMMER_VERISENSE_CONNECT_RETRIES;

  Pointer<ShimmerVerisenseConnectRetry> _r;

  Pointer<ShimmerVerisenseConnectRetry> get _handle =>
      _r == nullptr ? throw StateError('these retries have been disposed of') : _r;

  /// Frees the core's retries now. The object cannot be used afterwards.
  void dispose() {
    if (_r == nullptr) return;
    _retryFinalizer.detach(this);
    shimmer_logandstream_verisense_connect_retry_free(_r);
    _r = nullptr;
  }

  /// A fresh round of attempts.
  void begin() => check(shimmer_logandstream_verisense_connect_retry_begin(_handle));

  /// The host disconnected: the attempt under way is the last.
  void cancel() => check(shimmer_logandstream_verisense_connect_retry_cancel(_handle));

  /// The attempt failed: with the session's ERROR cause, or null for any other failure (the link
  /// did not open, Bluetooth is off).
  VerisenseRetryDecision failed(VerisenseCause? cause) {
    final r = _handle;
    final code = shimmer_logandstream_verisense_connect_retry_failed(r, cause?.code ?? -1);
    check(code);
    return switch (code) {
      SHIMMER_VERISENSE_RETRY_AGAIN => VerisenseRetryAgain(
        shimmer_logandstream_verisense_connect_retry_again(r),
        string(shimmer_logandstream_verisense_connect_retry_reason(r)) ?? '',
      ),
      SHIMMER_VERISENSE_RETRY_CANCELLED => const VerisenseRetryCancelled(),
      _ => const VerisenseRetryGiveUp(),
    };
  }
}

// The firmware update

/// How a [VerisenseDfu] attempt, or buttonless entry, ended. One not complete is a result, not a
/// failure: its message says why.
final class VerisenseDfuOutcome {
  const VerisenseDfuOutcome({
    required this.complete,
    required this.cancelled,
    required this.transient,
    this.result,
    this.extendedError,
    this.firmwareBytes = 0,
    this.message = '',
  });

  /// Done: the bootloader executed the image's last object, or the unit is rebooting into its
  /// bootloader.
  final bool complete;

  /// The host stopped it.
  final bool cancelled;

  /// Worth another attempt: the link's trouble, not the bootloader's refusal.
  final bool transient;

  /// The bootloader's result code, when it refused a request.
  final int? result;

  /// Its extended error, when the result was 0x0B.
  final int? extendedError;

  /// The image's bytes the bootloader has executed.
  final int firmwareBytes;
  final String message;
}

/// The link a [VerisenseDfu] attempt runs over.
sealed class VerisenseDfuTransport {
  const VerisenseDfuTransport();
}

/// The v3 bootloader's USB port.
final class VerisenseDfuSerial extends VerisenseDfuTransport {
  const VerisenseDfuSerial();
}

/// The bootloader's DFU service over BLE: [writeSize] bytes a packet write (the ATT MTU less 3),
/// [packetGapMs] apart.
final class VerisenseDfuBle extends VerisenseDfuTransport {
  const VerisenseDfuBle(this.writeSize, {this.packetGapMs = SHIMMER_VERISENSE_DFU_BLE_PACKET_GAP_MS});
  final int writeSize;
  final int packetGapMs;
}

/// Where a [VerisenseDfuWrite] goes.
enum VerisenseDfuChannel {
  serial(SHIMMER_VERISENSE_DFU_CHANNEL_SERIAL),

  /// The control point, with response.
  controlPoint(SHIMMER_VERISENSE_DFU_CHANNEL_CONTROL_POINT),

  /// The packet characteristic, without response.
  packet(SHIMMER_VERISENSE_DFU_CHANNEL_PACKET),

  /// The application's buttonless DFU characteristic, with response.
  buttonless(SHIMMER_VERISENSE_DFU_CHANNEL_BUTTONLESS);

  const VerisenseDfuChannel(this.code);
  final int code;

  static VerisenseDfuChannel? fromCode(int code) => values.where((c) => c.code == code).firstOrNull;
}

/// What a transfer is sending.
enum VerisenseDfuObject {
  initPacket(SHIMMER_VERISENSE_DFU_OBJECT_INIT),
  firmware(SHIMMER_VERISENSE_DFU_OBJECT_FIRMWARE);

  const VerisenseDfuObject(this.code);
  final int code;

  static VerisenseDfuObject? fromCode(int code) => values.where((o) => o.code == code).firstOrNull;
}

/// What the link is to do, or to say, in order.
sealed class VerisenseDfuStep {
  const VerisenseDfuStep();
}

/// Make this write, then [VerisenseDfu.written]. One at a time.
final class VerisenseDfuWrite extends VerisenseDfuStep {
  const VerisenseDfuWrite(this.id, this.channel, this.bytes);
  final int id;
  final VerisenseDfuChannel channel;
  final Uint8List bytes;
}

final class VerisenseDfuProgress extends VerisenseDfuStep {
  const VerisenseDfuProgress(this.object, this.sent, this.total);
  final VerisenseDfuObject object;
  final int sent;
  final int total;
}

/// For the person watching.
final class VerisenseDfuStatus extends VerisenseDfuStep {
  const VerisenseDfuStatus(this.text);
  final String text;
}

/// Protocol detail: an object sent again, a frame ignored.
final class VerisenseDfuLog extends VerisenseDfuStep {
  const VerisenseDfuLog(this.text);
  final String text;
}

final class VerisenseDfuFinished extends VerisenseDfuStep {
  const VerisenseDfuFinished(this.outcome);
  final VerisenseDfuOutcome outcome;
}

final _dfuFinalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerVerisenseDfu>)>>(
    shimmer_logandstream_verisense_dfu_free,
  ).cast(),
);

/// A Verisense's firmware update, as the shimmer-logandstream library runs it (C ABI 20): Nordic's
/// Secure DFU against the Verisense bootloader, over its USB port or its BLE service
/// ([VerisenseDfu.new]), or the buttonless entry into the bootloader over BLE
/// ([VerisenseDfu.buttonless]). Fed what the link reports, it returns the steps the link is to take
/// (bindings/HOST.md); no I/O and no timers of its own: the host calls [tick] at [nextDeadline].
/// Only an application-only package is sent: one whose init packet carries a SoftDevice or a
/// bootloader finishes at its start, nothing sent.
///
/// The way in: `VerisenseMessages.request(VerisenseRequest.writeDfuMode)`; over USB a unit on
/// bootloader v2 NACKs it ([usbDfuRefused]) and is updated over BLE.
///
/// One object serves one attempt, from one isolate. Its native memory is freed by [dispose], or
/// when it is garbage collected.
final class VerisenseDfu implements Finalizable {
  /// One attempt at sending a package's init packet and image. [pingId] is the PING's id over USB.
  /// [objectAttempts] (how often an object is sent before its CRC's failing ends the attempt) and
  /// [requestTimeoutMs] (how long a request may go unanswered) take the library's for 0.
  VerisenseDfu(
    VerisenseDfuTransport transport, {
    required List<int> initPacket,
    required List<int> image,
    int pingId = 0,
    int objectAttempts = 0,
    int requestTimeoutMs = 0,
  }) : _d = afterAbiCheck(
         () => using((a) {
           final (kind, writeSize, gap) = switch (transport) {
             VerisenseDfuSerial() => (SHIMMER_VERISENSE_DFU_SERIAL, 0, 0),
             VerisenseDfuBle(:final writeSize, :final packetGapMs) => (
               SHIMMER_VERISENSE_DFU_BLE,
               writeSize,
               packetGapMs,
             ),
           };
           return shimmer_logandstream_verisense_dfu_new(
             kind,
             writeSize,
             gap,
             bytesIn(a, initPacket),
             initPacket.length,
             bytesIn(a, image),
             image.length,
             pingId,
             objectAttempts,
             requestTimeoutMs,
           );
         }),
       ) {
    _attach('a firmware update');
  }

  /// The buttonless entry into the bootloader over BLE: started once the buttonless characteristic
  /// is found and its indications are on; done when the unit answers Success, or drops the link
  /// after the write. [cancel] does nothing.
  VerisenseDfu.buttonless() : _d = afterAbiCheck(shimmer_logandstream_verisense_dfu_new_buttonless) {
    _attach('a buttonless entry');
  }

  void _attach(String what) {
    if (_d == nullptr) throw StateError('the shimmer-logandstream library could not make $what');
    _dfuFinalizer.attach(this, _d.cast(), detach: this);
  }

  Pointer<ShimmerVerisenseDfu> _d;

  Pointer<ShimmerVerisenseDfu> get _handle =>
      _d == nullptr ? throw StateError('this firmware update has been disposed of') : _d;

  /// Frees the core's update now. The object cannot be used afterwards.
  void dispose() {
    if (_d == nullptr) return;
    _dfuFinalizer.detach(this);
    shimmer_logandstream_verisense_dfu_free(_d);
    _d = nullptr;
  }

  /// Whether this reply's header, to WRITE_DFU_MODE over USB, says the unit cannot take its update
  /// there (a NACK of DFU_MODE, from a unit on bootloader v2): it goes over BLE instead.
  static bool usbDfuRefused(int header) {
    checkAbi();
    return shimmer_logandstream_verisense_usb_dfu_refused(header) == 1;
  }

  /// The link is open: the attempt starts.
  List<VerisenseDfuStep> start(int monotonicMs) =>
      _steps(shimmer_logandstream_verisense_dfu_start(_handle, monotonicMs));

  /// Bytes from the link: over USB, the port's bytes in any pieces; over BLE, one notification or
  /// indication.
  List<VerisenseDfuStep> received(List<int> bytes, int monotonicMs) => _steps(
    using((a) => shimmer_logandstream_verisense_dfu_received(_handle, bytesIn(a, bytes), bytes.length, monotonicMs)),
  );

  /// The write [id] was made, or failed.
  List<VerisenseDfuStep> written(int id, {required bool ok, required int monotonicMs}) =>
      _steps(shimmer_logandstream_verisense_dfu_written(_handle, id, ok ? 1 : 0, monotonicMs));

  /// The link went, not at the update's asking.
  List<VerisenseDfuStep> linkLost(int monotonicMs) =>
      _steps(shimmer_logandstream_verisense_dfu_link_lost(_handle, monotonicMs));

  /// Stops the attempt; the bootloader keeps what it has executed.
  List<VerisenseDfuStep> cancel(int monotonicMs) =>
      _steps(shimmer_logandstream_verisense_dfu_cancel(_handle, monotonicMs));

  /// The deadline has come.
  List<VerisenseDfuStep> tick(int monotonicMs) => _steps(shimmer_logandstream_verisense_dfu_tick(_handle, monotonicMs));

  /// When to [tick], on the monotonic clock; null for no deadline.
  int? get nextDeadline {
    final t = shimmer_logandstream_verisense_dfu_next_deadline(_handle);
    return t < 0 ? null : t;
  }

  /// The most bytes in one write of an object's data; 0 before the bootloader's MTU over USB, and
  /// for the buttonless entry.
  int get writeSize => shimmer_logandstream_verisense_dfu_write_size(_handle);

  List<VerisenseDfuStep> _steps(int code) {
    check(code);
    final d = _handle;
    return using((a) {
      final count = a<Uint32>();
      final out = <VerisenseDfuStep>[];
      for (
        var kind = shimmer_logandstream_verisense_dfu_next_step(d);
        kind != SHIMMER_VERISENSE_DFU_STEP_NONE;
        kind = shimmer_logandstream_verisense_dfu_next_step(d)
      ) {
        final v = doublesOf(shimmer_logandstream_verisense_dfu_step_values(d, count), count.value);
        double at(int i) => i < v.length ? v[i] : double.nan;
        int whole(int i) => at(i).isFinite ? at(i).toInt() : 0;
        final text = string(shimmer_logandstream_verisense_dfu_step_text(d)) ?? '';
        out.add(switch (kind) {
          SHIMMER_VERISENSE_DFU_STEP_WRITE => VerisenseDfuWrite(
            whole(0),
            VerisenseDfuChannel.fromCode(whole(1)) ?? (throw UnknownEvent(kind)),
            bytesOf(shimmer_logandstream_verisense_dfu_step_bytes(d, count), count.value),
          ),
          SHIMMER_VERISENSE_DFU_STEP_PROGRESS => VerisenseDfuProgress(
            VerisenseDfuObject.fromCode(whole(0)) ?? (throw UnknownEvent(kind)),
            whole(1),
            whole(2),
          ),
          SHIMMER_VERISENSE_DFU_STEP_STATUS => VerisenseDfuStatus(text),
          SHIMMER_VERISENSE_DFU_STEP_LOG => VerisenseDfuLog(text),
          SHIMMER_VERISENSE_DFU_STEP_FINISHED => VerisenseDfuFinished(
            VerisenseDfuOutcome(
              complete: at(0) == 1,
              cancelled: at(1) == 1,
              transient: at(2) == 1,
              result: at(3) < 0 ? null : whole(3),
              extendedError: at(4) < 0 ? null : whole(4),
              firmwareBytes: whole(5),
              message: text,
            ),
          ),
          _ => throw UnknownEvent(kind),
        });
      }
      return out;
    });
  }
}

/// What a run of [VerisenseDfuAttempts] is at.
enum VerisenseDfuStage {
  /// The buttonless entry: drop the link altogether and connect again before another.
  enterDfuMode(SHIMMER_VERISENSE_DFU_STAGE_ENTER_DFU_MODE),

  /// A transfer: connect to the bootloader again, which resumes where it is.
  transfer(SHIMMER_VERISENSE_DFU_STAGE_TRANSFER);

  const VerisenseDfuStage(this.code);
  final int code;
}

/// Another attempt to make ([VerisenseDfuAttempts.failed]).
final class VerisenseDfuRetry {
  const VerisenseDfuRetry(this.attempt, this.delayMs, this.status);

  /// The attempt about to be made: 2 after the first failed.
  final int attempt;
  final int delayMs;

  /// What a person watching is told.
  final String status;
}

final _attemptsFinalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerVerisenseDfuAttempts>)>>(
    shimmer_logandstream_verisense_dfu_attempts_free,
  ).cast(),
);

/// Whether to make another attempt at entering DFU mode or at a transfer, after one finishes: only
/// after one worth another ([VerisenseDfuOutcome.transient]), and only [total] times in all.
final class VerisenseDfuAttempts implements Finalizable {
  /// [total] attempts, the first included; at least 1.
  VerisenseDfuAttempts(VerisenseDfuStage stage, {int total = defaultTotal})
    : _a = afterAbiCheck(() => shimmer_logandstream_verisense_dfu_attempts_new(stage.code, total)) {
    if (_a == nullptr) throw StateError('the shimmer-logandstream library could not make a run of attempts');
    _attemptsFinalizer.attach(this, _a.cast(), detach: this);
  }

  /// The attempts a host makes by default, the first included.
  static const defaultTotal = SHIMMER_VERISENSE_DFU_ATTEMPTS;

  Pointer<ShimmerVerisenseDfuAttempts> _a;

  Pointer<ShimmerVerisenseDfuAttempts> get _handle =>
      _a == nullptr ? throw StateError('these attempts have been disposed of') : _a;

  /// Frees the core's attempts now. The object cannot be used afterwards.
  void dispose() {
    if (_a == nullptr) return;
    _attemptsFinalizer.detach(this);
    shimmer_logandstream_verisense_dfu_attempts_free(_a);
    _a = nullptr;
  }

  int get total => shimmer_logandstream_verisense_dfu_attempts_total(_handle);

  /// The attempt being made: 1 at first.
  int get attempt => shimmer_logandstream_verisense_dfu_attempts_attempt(_handle);

  /// The attempt just made ended so: another to make, or null.
  VerisenseDfuRetry? failed(VerisenseDfuOutcome outcome) {
    final a = _handle;
    final next = shimmer_logandstream_verisense_dfu_attempts_failed(
      a,
      outcome.complete ? 1 : 0,
      outcome.cancelled ? 1 : 0,
      outcome.transient ? 1 : 0,
    );
    if (next == 0) return null;
    return VerisenseDfuRetry(
      next,
      SHIMMER_VERISENSE_DFU_RETRY_DELAY_MS,
      string(shimmer_logandstream_verisense_dfu_attempts_status(a)) ?? '',
    );
  }
}
