// The device's names in Shimmer Capture (bindings/CAPTURE.md): the name record read, the four names
// edited (each previewed as the device will show it, and checked as it would take it), written and
// read back, the stock names restored, and the reboot on disconnect armed. The library does the
// record; this holds the fields.

import 'package:shimmer_host_core/logandstream.dart';

import 'cards.dart';
import 'device.dart';

final class NamesCard {
  NamesCard(this.device, {required this.onChange});

  final Device device;
  final void Function() onChange;

  /// The names as typed.
  Map<NameField, String> typed = {for (final f in NameField.values) f: ''};

  /// The record last read, or read back; null before.
  NameRecord? record;

  /// The platform that wrote that record, as its flags give it (`namesPlatform`, C ABI 47); null
  /// before a record is read.
  NamePlatform? platform;

  /// The last result's message, and whether it was done.
  ({String message, bool complete})? result;
  bool busy = false;

  ShimmerSession? get _s => device.f.ended ? null : device.session;

  /// What the library says of a name as typed: its limit, why not, the name it makes.
  ({int limit, String? problem, String preview}) check(NameField field) {
    final p = _s?.protocol;
    if (p == null) return (limit: 0, problem: 'not connected', preview: '');
    final text = typed[field]!;
    return (limit: p.nameLimit(field), problem: p.nameProblem(field, text), preview: p.namePreview(field, text));
  }

  /// Every name as typed is one the device takes.
  bool get writable => record != null && NameField.values.every((f) => check(f).problem == null);

  /// The platform that wrote the record read, as the view shows it (bindings/CAPTURE.md, "The
  /// names"): `Written by: Shimmer3R`, whether the record is valid or not; null before a record is
  /// read.
  String? get writtenBy {
    final String? name = record == null ? null : namePlatformName(platform);
    return name == null ? null : 'Written by: $name';
  }

  /// Whether the record holds this hardware's stock names.
  bool get stock {
    final r = record;
    final p = _s?.protocol;
    if (r == null || p == null) return false;
    return NameField.values.every((f) => r.names[f] == p.stockName(f));
  }

  Names get _typedNames => Names(
    btClassic: typed[NameField.btClassic]!,
    ble: typed[NameField.ble]!,
    usbProduct: typed[NameField.usbProduct]!,
    usbManufacturer: typed[NameField.usbManufacturer]!,
  );

  /// Reads the record into the fields. What failed, or null.
  Future<String?> read() => _names((s) => s.readNames());

  /// Writes the names as typed and reads them back.
  Future<String?> write() {
    final names = _typedNames;
    return _names((s) => s.writeNames(names));
  }

  /// Writes the stock names and reads them back.
  Future<String?> restoreStock() => _names((s) => s.restoreStockNames());

  /// Arms the reboot on disconnect.
  Future<String?> armReboot() => _busy((s) async {
    final r = await s.setRebootOnDisconnect(true);
    result = (message: r.message, complete: r.complete);
    return r.complete ? null : r.message;
  });

  Future<String?> _names(Future<NamesResult> Function(ShimmerSession s) call) => _busy((s) async {
    final r = await call(s);
    result = (message: r.message, complete: r.complete);
    record = s.protocol.names;
    platform = s.protocol.namesPlatform;
    final names = record?.names;
    if (names != null) typed = {for (final f in NameField.values) f: names[f]};
    return r.complete ? null : r.message;
  });

  Future<String?> _busy(Future<String?> Function(ShimmerSession s) body) async {
    final s = _s;
    if (s == null) return 'not connected';
    busy = true;
    onChange();
    try {
      return await body(s);
    } catch (e) {
      result = (message: '$e', complete: false);
      return '$e';
    } finally {
      busy = false;
      onChange();
    }
  }
}
