// A multi-slot dock's own protocol (C ABI 18): a Base6's or a Base15's command port.

import 'dart:ffi';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import '../core.dart';
import '../errors.dart';
import '../native.dart';
import '../types.dart';

final _finalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerSmartDock>)>>(
    shimmer_host_core_smartdock_free,
  ).cast(),
);

/// What a [SmartDockProtocol] call asked, by the C ABI's fixed codes (SHIMMER_SMARTDOCK_REQUEST_).
enum SmartDockRequest {
  readOccupancy(SHIMMER_SMARTDOCK_REQUEST_READ_OCCUPANCY),
  readActiveSlot(SHIMMER_SMARTDOCK_REQUEST_READ_ACTIVE_SLOT),
  selectSlot(SHIMMER_SMARTDOCK_REQUEST_SELECT_SLOT),
  disconnectAllSlots(SHIMMER_SMARTDOCK_REQUEST_DISCONNECT_ALL_SLOTS);

  const SmartDockRequest(this.code);
  final int code;

  static SmartDockRequest? fromCode(int code) => values.where((r) => r.code == code).firstOrNull;
}

/// How it ended, by the C ABI's fixed codes (SHIMMER_SMARTDOCK_).
enum SmartDockOutcome {
  complete(SHIMMER_SMARTDOCK_COMPLETE),

  /// The base answered `E`.
  refused(SHIMMER_SMARTDOCK_REFUSED),

  /// No answer within 1000 ms, or 10000 ms for a slot change.
  unanswered(SHIMMER_SMARTDOCK_UNANSWERED),

  /// The answer does not hold what it holds.
  malformedReply(SHIMMER_SMARTDOCK_MALFORMED_REPLY),

  /// A slot change the base answered with another slot, or none.
  otherSlot(SHIMMER_SMARTDOCK_OTHER_SLOT),

  /// The link was lost, or the protocol failed, first.
  unfinished(SHIMMER_SMARTDOCK_UNFINISHED);

  const SmartDockOutcome(this.code);
  final int code;

  static SmartDockOutcome? fromCode(int code) => values.where((o) => o.code == code).firstOrNull;
}

/// How a slot is routed, by the C ABI's fixed codes (SHIMMER_SMARTDOCK_SLOT_): without its SD card, only the
/// Shimmer's UART; with it, the host sees the card as a USB drive too.
enum SlotAccess {
  withoutSdCard(SHIMMER_SMARTDOCK_SLOT_WITHOUT_SD_CARD),
  withSdCard(SHIMMER_SMARTDOCK_SLOT_WITH_SD_CARD);

  const SlotAccess(this.code);
  final int code;

  static SlotAccess? fromCode(int code) => values.where((a) => a.code == code).firstOrNull;
}

/// The slot a base routes to the Shimmer's UART, numbered from 1, and how ([Event.activeSlot]).
final class ActiveSlot {
  const ActiveSlot(this.slot, this.access);
  final int slot;
  final SlotAccess access;

  @override
  bool operator ==(Object other) => other is ActiveSlot && other.slot == slot && other.access == access;

  @override
  int get hashCode => Object.hash(slot, access);
}

/// A base's version, as it answers SDV$: hardware 1 is a Base15, 2 a Base6.
final class SmartDockVersion {
  const SmartDockVersion({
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
}

/// How a [SmartDockProtocol] request ended ([Event.smartDock]): every call but
/// [SmartDockProtocol.connect] ends with exactly one, in the order the calls were made.
final class SmartDockResult {
  const SmartDockResult(this.request, this.outcome, this.message);

  final SmartDockRequest request;
  final SmartDockOutcome outcome;

  /// What was done, or why not.
  final String message;

  bool get complete => outcome == SmartDockOutcome.complete;

  /// The request and the outcome as the C ABI gives them.
  List<double> get values => [request.code.toDouble(), outcome.code.toDouble()];

  /// From SMARTDOCK_RESULT's values and message; null for codes this binding does not know.
  static SmartDockResult? fromValues(List<double> v, String message) {
    if (v.length < 2) return null;
    final request = SmartDockRequest.fromCode(v[0].toInt());
    final outcome = SmartDockOutcome.fromCode(v[1].toInt());
    return request == null || outcome == null ? null : SmartDockResult(request, outcome, message);
  }
}

/// A multi-slot dock's command port: a Base6's or a Base15's, as Consensys's SmartDockUart and
/// SmartDockUartListener speak it. Which slots hold a Shimmer, which slot is routed to the
/// Shimmer's UART, a slot selected with or without its SD card, and every slot released.
///
/// A base is an FTDI FT4232 with four serial ports, two of which a host opens: this command port,
/// and the Shimmer's UART, which speaks the dock protocol ([DockProtocol]). Once [selectSlot] ends
/// complete (after the slot has settled: 1500 ms without its SD card, 6000 ms with it), the
/// Shimmer's UART is that slot's: the host connects a new [DockProtocol] on it, and ends that one
/// with [DockProtocol.linkLost] before it changes slot again (bindings/HOST.md).
///
/// Driven as [DockProtocol] is. Every request ends with one SMARTDOCK_RESULT ([Event.smartDock]), in
/// the order made; one command is in flight at a time. Both clocks default to now.
///
/// One object serves one port, from one isolate. Its native memory is freed by [dispose], or when
/// it is garbage collected.
final class SmartDockProtocol implements Finalizable {
  SmartDockProtocol() : _b = _make() {
    _finalizer.attach(this, _b.cast(), detach: this);
  }

  static Pointer<ShimmerSmartDock> _make() {
    checkAbi();
    final b = shimmer_host_core_smartdock_new();
    if (b == nullptr) throw StateError('the shimmer-host-core library could not make a base');
    return b;
  }

  Pointer<ShimmerSmartDock> _b;

  /// Frees the core's base now. The object cannot be used afterwards.
  void dispose() {
    if (_b == nullptr) return;
    _finalizer.detach(this);
    shimmer_host_core_smartdock_free(_b);
    _b = nullptr;
  }

  Pointer<ShimmerSmartDock> get _handle {
    if (_b == nullptr) throw StateError('this base has been disposed of');
    return _b;
  }

  // Calls from the host

  /// Call once the port is open: SDV$, the base's version (a Base15's or a Base6's), then SDQ$; an
  /// OCCUPANCY, READY and INITIALISED naming the base, or an ERROR and FAILED.
  Output connect({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (b, m, w) => shimmer_host_core_smartdock_connect(b, m, w));

  /// Bytes read from the port, in the order they arrived.
  Output receive(List<int> data, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (b, m, w) => using((a) => shimmer_host_core_smartdock_receive(b, bytesIn(a, data), data.length, m, w)),
  );

  /// Call when [nextDeadline] is due: a command unanswered, a command to send again, or a slot
  /// settled.
  Output tick({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (b, m, w) => shimmer_host_core_smartdock_tick(b, m, w));

  /// The port went: every request not yet ended ends unfinished; DISCONNECTED for good.
  Output linkLost(String reason, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (b, m, w) => using((a) => shimmer_host_core_smartdock_link_lost(b, stringIn(a, reason), m, w)),
  );

  /// SDQ$: an OCCUPANCY, then its result.
  Output readOccupancy({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (b, m, w) => shimmer_host_core_smartdock_read_occupancy(b, m, w));

  /// SDP$: an ACTIVE_SLOT, then its result.
  Output readActiveSlot({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (b, m, w) => shimmer_host_core_smartdock_read_active_slot(b, m, w));

  /// Routes [slot] (from 1) to the Shimmer's UART, without its SD card (SDP,NN$) or with it
  /// (SDC,NN$). Once the base confirms it and it has settled, an ACTIVE_SLOT and the result. A slot
  /// the base does not have fails the protocol.
  Output selectSlot(int slot, {SlotAccess access = SlotAccess.withoutSdCard, int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (b, m, w) => shimmer_host_core_smartdock_select_slot(b, slot, access.code, m, w));

  /// SDD$, routing no slot: an ACTIVE_SLOT of none, then its result.
  Output disconnectAllSlots({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (b, m, w) => shimmer_host_core_smartdock_disconnect_all_slots(b, m, w));

  // Queries

  /// DISCONNECTED, CONNECTING, READY or FAILED.
  State get state {
    final code = shimmer_host_core_smartdock_state(_handle);
    check(code);
    return State.fromCode(code) ?? (throw UnknownState(code));
  }

  /// When to call [tick] next, on the monotonic clock; null if nothing is pending.
  int? get nextDeadline {
    final d = shimmer_host_core_smartdock_next_deadline(_handle);
    return d < 0 ? null : d;
  }

  /// The base's version as SDV$ gave it; null before.
  SmartDockVersion? get smartDockVersion {
    final items = [
      for (var item = SHIMMER_DEVICE_HARDWARE_VERSION; item <= SHIMMER_DEVICE_FIRMWARE_INTERNAL; item++)
        shimmer_host_core_smartdock_base(_handle, item),
    ];
    if (items.any((v) => v < 0)) return null;
    return SmartDockVersion(
      hardware: items[0],
      firmwareIdentifier: items[1],
      major: items[2],
      minor: items[3],
      internalVersion: items[4],
    );
  }

  /// How many slots the base has: 15 or 6 once identified, else 0.
  int get slotCount {
    final n = shimmer_host_core_smartdock_slot_count(_handle);
    return n < 0 ? 0 : n;
  }

  // Internals

  Output _call(int? monotonic, int? wall, int Function(Pointer<ShimmerSmartDock>, int, int) f) {
    check(f(_handle, monotonic ?? monotonicMs(), wall ?? wallMs()));
    return _drain();
  }

  /// Everything the last call produced: every write, then every event.
  Output _drain() => using((a) {
    final b = _handle;
    final count = a<Uint32>();
    final writes = <Uint8List>[];
    for (
      var w = shimmer_host_core_smartdock_next_write(b, count);
      w != nullptr;
      w = shimmer_host_core_smartdock_next_write(b, count)
    ) {
      writes.add(bytesOf(w, count.value));
    }
    final events = <Event>[];
    for (
      var kind = shimmer_host_core_smartdock_next_event(b);
      kind != SHIMMER_EVENT_NONE;
      kind = shimmer_host_core_smartdock_next_event(b)
    ) {
      final type = EventType.fromCode(kind) ?? (throw UnknownEvent(kind));
      if (type == EventType.stateChanged) {
        final code = shimmer_host_core_smartdock_event_state(b);
        events.add(Event(type, state: State.fromCode(code) ?? (throw UnknownState(code))));
        continue;
      }
      events.add(
        Event(
          type,
          message: string(shimmer_host_core_smartdock_event_text(b)),
          values: doublesOf(shimmer_host_core_smartdock_event_values(b, count), count.value),
        ),
      );
    }
    return Output(writes, events);
  });
}

/// A Consensys Base6's or Base15's event values.
extension SmartDockEvent on Event {
  /// OCCUPANCY's: whether each slot holds a Shimmer, slot 1 first.
  List<bool>? get occupancy => type == EventType.occupancy ? [for (final v in values) v != 0] : null;

  /// ACTIVE_SLOT's: the slot routed, or null for none (and for other events).
  ActiveSlot? get activeSlot {
    if (type != EventType.activeSlot || values.length < 2 || values[0] < 1) return null;
    final access = SlotAccess.fromCode(values[1].toInt());
    return access == null ? null : ActiveSlot(values[0].toInt(), access);
  }

  /// SMARTDOCK_RESULT's; null for codes this binding does not know.
  SmartDockResult? get smartDock =>
      type == EventType.smartDockResult ? SmartDockResult.fromValues(values, message ?? '') : null;
}
