// What the LogAndStream files share: reading the channel list across the C ABI, and checking an SR
// board's values. Not exported.

import 'dart:ffi';

import '../core.dart';
import '../errors.dart';
import '../native.dart';
import 'types.dart';

/// The channel list as the core gives it, for a protocol or an SD data file.
List<Channel> readChannels(
  int count,
  Pointer<Char> Function(int) name,
  Pointer<Char> Function(int) units,
  int Function(int) format,
) => List.generate(count, (i) {
  final f = format(i);
  if (f != SHIMMER_LOGANDSTREAM_FORMAT_CALIBRATED && f != SHIMMER_LOGANDSTREAM_FORMAT_RAW) {
    throw ShimmerLibraryException.refusedCall(f);
  }
  return Channel(
    name: string(name(i)) ?? '',
    format: f == SHIMMER_LOGANDSTREAM_FORMAT_CALIBRATED ? Format.calibrated : Format.raw,
    units: string(units(i)) ?? '',
  );
});

/// Where a channel is in an event's values; null if there is none.
int? channelIndexIn(List<Channel> channels, String name, Format format) {
  final i = channels.indexWhere((c) => c.name == name && c.format == format);
  return i < 0 ? null : i;
}

/// A board's three values for the SR number's writes; [InvalidArgument] for one that is not a byte,
/// which the C ABI would refuse as an argument.
void checkBoardValues(int boardId, int revision, int specialRevision) {
  for (final (name, value) in [('ID', boardId), ('revision', revision), ('special revision', specialRevision)]) {
    if (value < 0 || value > 255) throw InvalidArgument("an SR board's $name is a byte, not $value");
  }
}
