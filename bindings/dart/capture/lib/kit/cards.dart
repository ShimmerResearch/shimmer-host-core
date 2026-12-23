// What Shimmer Capture's cards say of the Bluetooth module's label, the platform that wrote a name
// record, a module image chosen and a module that may not be updated (bindings/CAPTURE.md), in the
// words every Capture app uses. The library gives the label, the platform, the CRC-32 and the
// reason; these make the text of them.

import 'package:shimmer_host_core/if820.dart';
import 'package:shimmer_host_core/logandstream.dart';

import 'configure.dart';

/// The Bluetooth module as the device's rows and the module's view show it (bindings/CAPTURE.md,
/// "What each device shows"): the library's label for the text `readBluetoothModuleVersion` gave
/// (`bluetoothModuleLabel`, C ABI 48), or `not reported` for a module that gave none.
String bluetoothModuleShown(String? label) => label ?? 'not reported';

/// What the event log says of the module once read: its label, then the module's own text in
/// brackets, left out where the module gave none or the label is that text.
String bluetoothModuleLogLine(String? label, String text) {
  final String own = text.trim();
  if (label == null || own.isEmpty || own == label) return 'Bluetooth module: ${bluetoothModuleShown(label)}';
  return 'Bluetooth module: $label ($own)';
}

/// The platform that wrote a name record, as the names view shows it (`namesPlatform`, C ABI 47):
/// `Shimmer3`, `Shimmer3R`, `Shimmer4 SDK` or `unknown`; null before a record is read.
String? namePlatformName(NamePlatform? platform) {
  if (platform == null) return null;
  return switch (platform) {
    NamePlatform.shimmer3 => 'Shimmer3',
    NamePlatform.shimmer3R => 'Shimmer3R',
    NamePlatform.shimmer4Sdk => 'Shimmer4 SDK',
    NamePlatform.unknown => 'unknown',
  };
}

/// A module image once chosen: its name, its size and its CRC-32 in eight hex digits
/// (`if820Crc32`, C ABI 47), to check against the CRC the image's source gives.
String moduleImageLine(String name, int size, int crc32) =>
    '$name, ${byteCount(size)}, CRC-32 ${(crc32 & 0xFFFFFFFF).toRadixString(16).padLeft(8, '0')}';

/// [moduleImageLine] of an image's bytes, with the library's CRC-32 of them.
String moduleImageChosen(String name, List<int> image) => moduleImageLine(name, image.length, if820Crc32(image));

/// Why a module may not be updated, as the module's view shows it: the library's words
/// (`if820Unsupported`), ending `: update the firmware first` where a firmware update would allow
/// it (`if820UnsupportedReason`, C ABI 47: not LogAndStream, or LogAndStream too old).
String moduleRefusalLine(String why, If820Unsupported reason) {
  final bool mended = reason == If820Unsupported.notLogAndStream || reason == If820Unsupported.firmwareTooOld;
  return mended ? '$why: update the firmware first' : why;
}
