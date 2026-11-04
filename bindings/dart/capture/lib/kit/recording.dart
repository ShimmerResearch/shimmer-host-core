// A recording, as shimmer-capture-web writes it (bindings/CAPTURE.md), the same in every app: a CSV
// file per device and recording, named for the platform, the MAC and the local time; a row of names
// (HostTime_ms, TIMESTAMP, then every channel the library decodes, each _CAL or _RAW, in its order),
// a row of units, then a row per sample; RFC 4180 cells, CRLF.

import 'dart:convert';
import 'dart:io';

import 'package:shimmer_logandstream/shimmer_logandstream.dart';

/// A value as the CSV writes it, as JavaScript writes a number (Number.prototype.toString): the
/// shortest digits that read back to the same double, plainly from 1e-7 up to 1e21 and with an
/// exponent outside (`1e-7`, `1.5e+21`), a whole number with no decimal point; NaN as `NaN` and
/// infinities as `Infinity` and `-Infinity`.
String csvNumber(double value) {
  if (value.isNaN) return 'NaN';
  if (value.isInfinite) return value < 0 ? '-Infinity' : 'Infinity';
  if (value == value.roundToDouble() && value.abs() < 1e15) return value.toInt().toString();
  // Dart's toString has the same shortest digits; only where the point goes and when an exponent is
  // written differ. n: where the point goes, counted from the first digit.
  final parts = value.abs().toString().split('e');
  final mantissa = parts[0].split('.');
  final whole = mantissa[0];
  final all = whole + (mantissa.length > 1 ? mantissa[1] : '');
  var digits = all.replaceFirst(RegExp('^0+'), '');
  final n = whole.length + (parts.length > 1 ? int.parse(parts[1]) : 0) - (all.length - digits.length);
  digits = digits.replaceFirst(RegExp(r'0+$'), '');
  final k = digits.length;
  final sign = value < 0 ? '-' : '';
  if (k <= n && n <= 21) return sign + digits + '0' * (n - k);
  if (0 < n && n <= 21) return '$sign${digits.substring(0, n)}.${digits.substring(n)}';
  if (-6 < n && n <= 0) return '${sign}0.${'0' * -n}$digits';
  final point = k > 1 ? '.${digits.substring(1)}' : '';
  return '$sign${digits[0]}$point${n > 0 ? 'e+' : 'e-'}${(n - 1).abs()}';
}

/// A cell as RFC 4180 has it: runs of white space made one space, then quoted, its quotes doubled,
/// if it holds a comma or a quote.
String csvCell(String text) {
  final one = text.split(RegExp(r'\s+')).where((w) => w.isNotEmpty).join(' ');
  return one.contains(',') || one.contains('"') ? '"${one.replaceAll('"', '""')}"' : one;
}

String _two(int n) => n.toString().padLeft(2, '0');

/// `Shimmer3R_2F31_20261103_142501.csv`: the platform (`Shimmer3R`, `Shimmer3`), the MAC's last four
/// hex digits in upper case (`0000` for none), and when the recording started, in local time.
String recordingFileName({required String platform, required String? macAddress, required DateTime started}) {
  final hex = (macAddress ?? '').replaceAll(RegExp('[^0-9A-Fa-f]'), '').toUpperCase();
  final t = started.toLocal();
  final stamp = '${t.year}${_two(t.month)}${_two(t.day)}_${_two(t.hour)}${_two(t.minute)}${_two(t.second)}';
  return '${platform}_${hex.isEmpty ? '0000' : hex.substring(hex.length > 4 ? hex.length - 4 : 0)}_$stamp.csv';
}

/// `<prefix>-<device>-<yyyy-mm-ddThh-mm-ss>.<extension>`, for the app's other files (a factory
/// test's report, a clock drift): anything in the name but letters, digits, `-` and `_` made `_`;
/// in UTC.
String deviceFileName(String prefix, {required String device, required DateTime started, required String extension}) {
  final safe = device.replaceAll(RegExp('[^A-Za-z0-9_-]'), '_');
  final t = started.toUtc();
  final stamp = '${t.year}-${_two(t.month)}-${_two(t.day)}T${_two(t.hour)}-${_two(t.minute)}-${_two(t.second)}';
  return '$prefix-$safe-$stamp.$extension';
}

/// The columns: the raw device timestamp leads as TIMESTAMP, then every other channel once per
/// format.
({int? ticks, List<({int index, String header, String units})> columns}) recordingColumns(List<Channel> channels) {
  final ticks = channels.indexWhere((c) => c.name == 'Timestamp' && c.format == Format.raw);
  final seen = <String>{};
  final columns = <({int index, String header, String units})>[];
  for (var i = 0; i < channels.length; i++) {
    if (i == ticks) continue;
    final c = channels[i];
    final header = c.name + (c.format == Format.calibrated ? '_CAL' : '_RAW');
    if (seen.add(header)) columns.add((index: i, header: header, units: c.units));
  }
  return (ticks: ticks < 0 ? null : ticks, columns: columns);
}

/// A recording under way, written as it records and closed with what it holds.
final class Recording {
  Recording(
    Directory folder, {
    required String platform,
    String? macAddress,
    required List<Channel> channels,
    DateTime? started,
  }) {
    folder.createSync(recursive: true);
    file = File(
      '${folder.path}/${recordingFileName(platform: platform, macAddress: macAddress, started: started ?? DateTime.now())}',
    );
    _sink = file.openWrite(encoding: utf8);
    final layout = recordingColumns(channels);
    _ticks = layout.ticks;
    _columns = layout.columns.map((c) => c.index).toList();
    _sink.write(['HostTime_ms', 'TIMESTAMP', ...layout.columns.map((c) => c.header)].map(csvCell).join(','));
    _sink.write('\r\n');
    _sink.write(['ms', 'ticks', ...layout.columns.map((c) => c.units)].map(csvCell).join(','));
    _sink.write('\r\n');
  }

  late final File file;
  late final IOSink _sink;
  late final int? _ticks;
  late final List<int> _columns;
  int rows = 0;

  /// One sample: when this host received it (ms since the Unix epoch, written whole), the device's
  /// ticks, the values.
  void append(List<double> values, double hostMs) {
    final ticks = _ticks;
    _sink.write(
      [
        csvNumber(hostMs.roundToDouble()),
        ticks == null ? '' : csvNumber(values[ticks]),
        ..._columns.map((i) => csvNumber(values[i])),
      ].join(','),
    );
    _sink.write('\r\n');
    rows++;
  }

  Future<void> close() => _sink.close();
}
