import 'dart:ffi';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import '../core.dart';
import '../errors.dart';
import '../native.dart';

final _finalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerIf820Update>)>>(
    shimmer_host_core_if820_update_free,
  ).cast(),
);

/// Which OTA service the module offered.
enum If820Service { plain, secure }

/// How a module update ended.
final class ModuleUpdateResult {
  const ModuleUpdateResult({
    required this.complete,
    required this.cancelled,
    required this.transient,
    required this.status,
    required this.message,
    required this.bytes,
    required this.crc32,
    required this.chunk,
    required this.service,
    required this.durationMs,
  });

  final bool complete;
  final bool cancelled;

  /// It failed for the link's or the stack's trouble, and may succeed if tried again.
  final bool transient;

  /// The control point's last status byte; null for none.
  final int? status;
  final String message;
  final int bytes;
  final int crc32;
  final int chunk;
  final If820Service? service;
  final int durationMs;
}

/// What the host does next for a module update, in order.
sealed class If820Step {
  const If820Step();
}

/// Find the service, its two characteristics, and subscribe to the control point; then
/// [If820Update.opened], or [If820Update.openFailed] saying why.
final class If820Open extends If820Step {
  const If820Open(this.attempt);
  final int attempt;
}

/// Connect to the same device again, then as [If820Open].
final class If820Reconnect extends If820Step {
  const If820Reconnect(this.attempt);
  final int attempt;
}

/// Drop the link.
final class If820Drop extends If820Step {
  const If820Drop();
}

/// Write with response, to the data characteristic or the control point; then
/// [If820Update.written] with the id.
final class If820Write extends If820Step {
  const If820Write(this.id, this.toData, this.bytes);
  final int id;
  final bool toData;
  final Uint8List bytes;
}

/// For showing.
final class If820Progress extends If820Step {
  const If820Progress(this.sent, this.total);
  final int sent;
  final int total;
}

/// For showing.
final class If820Status extends If820Step {
  const If820Status(this.text);
  final String text;
}

/// The end.
final class If820Finished extends If820Step {
  const If820Finished(this.result);
  final ModuleUpdateResult result;
}

/// A Shimmer3R's IF820 Bluetooth module updated over BLE, through Infineon's OTA firmware upgrade
/// service, with no I/O: the host feeds it what its BLE link's update channel reports, and does
/// each step it returns, in order (see the C header, "The Bluetooth module's update").
final class If820Update implements Finalizable {
  /// An update with [image]; [firstChunk] 0 for 512 bytes.
  If820Update(List<int> image, {int firstChunk = 0})
    : _u = using((a) => shimmer_host_core_if820_update_new(bytesIn(a, image), image.length, firstChunk)) {
    if (_u == nullptr) throw StateError('the shimmer-host-core library could not make a module update');
    _finalizer.attach(this, _u.cast(), detach: this);
  }

  Pointer<ShimmerIf820Update> _u;

  /// Frees the core's update now. The object cannot be used afterwards.
  void dispose() {
    if (_u == nullptr) return;
    _finalizer.detach(this);
    shimmer_host_core_if820_update_free(_u);
    _u = nullptr;
  }

  Pointer<ShimmerIf820Update> get _handle {
    if (_u == nullptr) throw StateError('this module update has been disposed of');
    return _u;
  }

  List<If820Step> start(int monotonicMs) => _steps(shimmer_host_core_if820_update_start(_handle, monotonicMs));

  List<If820Step> opened(int attempt, If820Service service, int monotonicMs) => _steps(
    shimmer_host_core_if820_update_opened(_handle, attempt, service == If820Service.secure ? 1 : 0, monotonicMs),
  );

  /// [transient]: the link's or the stack's trouble, not a device without the service.
  List<If820Step> openFailed(int attempt, String why, {required bool transient, required int monotonicMs}) => _steps(
    using(
      (a) => shimmer_host_core_if820_update_open_failed(
        _handle,
        attempt,
        stringIn(a, why),
        transient ? 1 : 0,
        monotonicMs,
      ),
    ),
  );

  List<If820Step> written(int id, bool ok, int monotonicMs) =>
      _steps(shimmer_host_core_if820_update_written(_handle, id, ok ? 1 : 0, monotonicMs));

  /// A status byte the control point notified.
  List<If820Step> status(int status, int monotonicMs) =>
      _steps(shimmer_host_core_if820_update_status(_handle, status, monotonicMs));

  /// A loss the update did not ask for.
  List<If820Step> linkLost(int monotonicMs) =>
      _steps(shimmer_host_core_if820_update_link_lost(_handle, monotonicMs));

  /// ABORT before VERIFY; after it the update runs to its end.
  List<If820Step> cancel(int monotonicMs) => _steps(shimmer_host_core_if820_update_cancel(_handle, monotonicMs));

  List<If820Step> tick(int monotonicMs) => _steps(shimmer_host_core_if820_update_tick(_handle, monotonicMs));

  /// When to call [tick] next; null for none.
  int? get nextDeadline {
    final d = shimmer_host_core_if820_update_next_deadline(_handle);
    return d < 0 ? null : d;
  }

  List<If820Step> _steps(int code) {
    check(code);
    return using((a) {
      final u = _handle;
      final count = a<Uint32>();
      final out = <If820Step>[];
      for (
        var kind = shimmer_host_core_if820_update_next_step(u);
        kind != SHIMMER_IF820_STEP_NONE;
        kind = shimmer_host_core_if820_update_next_step(u)
      ) {
        final v = doublesOf(shimmer_host_core_if820_update_step_values(u, count), count.value);
        double at(int i) => i < v.length ? v[i] : double.nan;
        int n(int i) => at(i).isFinite ? at(i).truncate() : 0;
        final text = string(shimmer_host_core_if820_update_step_text(u)) ?? '';
        out.add(switch (kind) {
          SHIMMER_IF820_STEP_OPEN => If820Open(n(0)),
          SHIMMER_IF820_STEP_RECONNECT => If820Reconnect(n(0)),
          SHIMMER_IF820_STEP_DROP => const If820Drop(),
          SHIMMER_IF820_STEP_WRITE => If820Write(
            n(0),
            at(1) == 1,
            bytesOf(shimmer_host_core_if820_update_step_bytes(u, count), count.value),
          ),
          SHIMMER_IF820_STEP_PROGRESS => If820Progress(n(0), n(1)),
          SHIMMER_IF820_STEP_STATUS => If820Status(text),
          SHIMMER_IF820_STEP_FINISHED => If820Finished(
            ModuleUpdateResult(
              complete: at(0) == 1,
              cancelled: at(1) == 1,
              transient: at(2) == 1,
              status: at(3) < 0 ? null : n(3),
              message: text,
              bytes: n(4),
              crc32: n(5),
              chunk: n(6),
              service: at(7) < 0 ? null : (at(7) == 1 ? If820Service.secure : If820Service.plain),
              durationMs: n(8),
            ),
          ),
          _ => throw UnknownEvent(kind),
        });
      }
      return out;
    });
  }
}

/// Whether an image of version [latest] is an update for the module whose
/// `readBluetoothModuleVersion` text is [banner] (only for an older IF820).
bool if820UpdateAvailable({required String banner, required String latest}) =>
    using((a) => shimmer_host_core_if820_update_available(stringIn(a, banner), stringIn(a, latest))) == 1;

/// Whether an image is an update for the module whose banner this is (C ABI 48). The image is
/// EZ-Serial [version]; [build] is its test build's name, null for a public release; [replaces] are
/// the builds of its own version it replaces, "release" for the public one. An older version is
/// always offered it and a newer one never. The same version is offered it only when the build the
/// module runs is listed and is not the image's own: Infineon's test builds all report the same
/// version, and their names can't be put in order.
bool if820UpdateOffered({
  required String banner,
  required String version,
  String? build,
  List<String> replaces = const [],
}) =>
    using(
      (a) => shimmer_host_core_if820_update_offered(
        stringIn(a, banner),
        stringIn(a, version),
        stringIn(a, build ?? ''),
        stringIn(a, replaces.join(',')),
      ),
    ) ==
    1;

/// Whether the module whose banner this is now runs the image of [version] and [build] (null for a
/// public release) (C ABI 48): what a host checks once an update has run. A newer version counts;
/// the same version only with the same build.
bool if820UpdateInstalled({required String banner, required String version, String? build}) =>
    using(
      (a) => shimmer_host_core_if820_update_installed(stringIn(a, banner), stringIn(a, version), stringIn(a, build ?? '')),
    ) ==
    1;

/// The CRC-32 (IEEE) of [data]: the one the update's VERIFY carries (C ABI 47). A host checks a
/// downloaded image against the CRC its source gives before it sends it.
int if820Crc32(List<int> data) => using((a) => shimmer_host_core_if820_crc32(bytesIn(a, data), data.length));

/// Why a device's module may not be updated, as `LogAndStreamProtocol.if820UnsupportedReason`
/// gives it (C ABI 47, SHIMMER_IF820_REASON_*, in their order). A firmware update mends
/// [notLogAndStream], [firmwareTooOld] and [buildNotReported]; the update was never for a device that is
/// [notShimmer3R].
enum If820Unsupported {
  /// The module may be updated.
  none,

  /// The device's hardware and firmware versions are not known (before the handshake).
  unknown,

  /// Not a Shimmer3R.
  notShimmer3R,

  /// A Shimmer3R on firmware other than LogAndStream.
  notLogAndStream,

  /// A Shimmer3R on LogAndStream before v1.01.022.
  firmwareTooOld,

  /// An image that is a test build, and a Shimmer3R on LogAndStream before v1.01.027, which does
  /// not name the build its module runs (C ABI 48).
  buildNotReported,
}

/// A Shimmer3R's Bluetooth module update services (Infineon's OTA firmware upgrade, and the same
/// for signed images), with their control point and data characteristic. Neither is advertised.
abstract final class If820UpdateGatt {
  static const service = 'ae5d1e47-5c13-43a0-8635-82ad38a1381f';
  static const secureService = 'c7261110-f425-447a-a1bd-9d7246768bd8';
  static const controlPoint = 'a3dd50bf-f7a7-4e99-838e-570a086c661b';
  static const data = 'a2e86c7a-d961-4091-b74f-2409e72efe26';
}
