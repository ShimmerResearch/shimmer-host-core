// What every class here shares: the clocks, and moving bytes, doubles and strings across the C ABI.

import 'dart:ffi';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import 'errors.dart';
import 'native.dart';
import 'types.dart';

/// The core library's version, e.g. "0.1.0".
String libraryVersion() => shimmer_host_core_version().cast<Utf8>().toDartString();

/// The C ABI version of the library loaded, which is the version of the header it was built with
/// (`SHIMMER_HOST_CORE_ABI_VERSION`).
int libraryAbiVersion() => shimmer_host_core_abi_version();

/// The C ABI version this binding is written for: the header's, which `native.dart` is generated
/// from.
const int bindingAbiVersion = SHIMMER_HOST_CORE_ABI_VERSION;

bool _abiChecked = false;

/// Refuses a library of another C ABI version than this binding's, as every binding does
/// (AGENTS.md): each class that makes a handle in the core calls it first.
void checkAbi() {
  if (_abiChecked) return;
  final loaded = libraryAbiVersion();
  if (loaded != bindingAbiVersion) {
    throw StateError(
      'the shimmer-host-core library has C ABI version $loaded; this binding needs $bindingAbiVersion',
    );
  }
  _abiChecked = true;
}

/// [make]'s result, once the library's C ABI version is checked ([checkAbi]): for an initializer
/// list, which cannot call it first.
T afterAbiCheck<T>(T Function() make) {
  checkAbi();
  return make();
}

final Stopwatch _monotonic = Stopwatch()..start();

/// Milliseconds on a clock that never jumps, from an origin of its own, for the `monotonicMs`
/// arguments.
int monotonicMs() => _monotonic.elapsedMilliseconds;

/// Milliseconds since the Unix epoch, for the `wallMs` arguments.
int wallMs() => DateTime.now().millisecondsSinceEpoch;

/// A string the core returned; null for NULL.
String? string(Pointer<Char> text) => text == nullptr ? null : text.cast<Utf8>().toDartString();

/// A yes or no the core returned as 1 or 0; null for -1, not known.
bool? answerOf(int value) => value < 0 ? null : value != 0;

/// A byte the core returned; null for -1, none.
int? byteOf(int value) => value < 0 ? null : value;

/// A copy of the bytes the core returned, which last only until its next call.
Uint8List bytesOf(Pointer<Uint8> bytes, int count) =>
    bytes == nullptr ? Uint8List(0) : Uint8List.fromList(bytes.asTypedList(count));

/// A copy of the values the core returned.
List<double> doublesOf(Pointer<Double> values, int count) =>
    values == nullptr ? const [] : List<double>.of(values.asTypedList(count));

/// The bytes as the C ABI takes them, in [arena]: never a NULL pointer, even for none.
Pointer<Uint8> bytesIn(Arena arena, List<int> data) {
  final p = arena<Uint8>(data.isEmpty ? 1 : data.length);
  p.asTypedList(data.isEmpty ? 1 : data.length).setAll(0, data);
  return p;
}

/// A string as the C ABI takes it, UTF-8 and NUL-terminated, in [arena].
Pointer<Char> stringIn(Arena arena, String text) => text.toNativeUtf8(allocator: arena).cast();

/// An input call's outcome.
void check(int code) {
  if (code == SHIMMER_ERROR_INTERNAL) throw const LogAndStreamException.internalFailure();
  if (code < 0) throw LogAndStreamException.refusedCall(code);
}

/// The channel list as the core gives it, for a protocol or an SD data file.
List<Channel> readChannels(
  int count,
  Pointer<Char> Function(int) name,
  Pointer<Char> Function(int) units,
  int Function(int) format,
) => List.generate(count, (i) {
  final f = format(i);
  if (f != SHIMMER_LOGANDSTREAM_FORMAT_CALIBRATED && f != SHIMMER_LOGANDSTREAM_FORMAT_RAW) {
    throw LogAndStreamException.refusedCall(f);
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
/// which the C ABI would refuse as an argument. Not exported.
void checkBoardValues(int boardId, int revision, int specialRevision) {
  for (final (name, value) in [('ID', boardId), ('revision', revision), ('special revision', specialRevision)]) {
    if (value < 0 || value > 255) throw InvalidArgument("an SR board's $name is a byte, not $value");
  }
}
