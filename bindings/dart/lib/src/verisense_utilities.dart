// What a host does around a Verisense (C ABI 23), named by the library so that every host does it
// the same: finding a unit by its advertised name, pairing, naming what it syncs, and the words for
// a charger status and a firmware version.

import 'dart:convert';
import 'dart:ffi';

import 'package:ffi/ffi.dart';

import 'core.dart';
import 'errors.dart';
import 'native.dart';

/// A Verisense's advertised name, `<prefix>-<passkey ID>-<ID>`, in its parts:
/// [VerisenseUtilities.parseAdvertisedName].
final class VerisenseAdvertisedName {
  const VerisenseAdvertisedName(this.prefix, this.passkeyId, this.uniqueId);

  /// The prefix, keeping its own dashes.
  final String prefix;
  final String passkeyId;
  final String uniqueId;

  @override
  bool operator ==(Object other) =>
      other is VerisenseAdvertisedName &&
      other.prefix == prefix &&
      other.passkeyId == passkeyId &&
      other.uniqueId == uniqueId;

  @override
  int get hashCode => Object.hash(prefix, passkeyId, uniqueId);

  @override
  String toString() => '$prefix-$passkeyId-$uniqueId';
}

/// A Verisense host's utilities (C ABI 23). Finding a unit by its advertised name
/// ([parseAdvertisedName], [buildAdvertisedName], [macIdFromName]); pairing ([pairingPin],
/// [defaultPasskeyForId]); naming what it syncs, which stays the host's to write (the file names by
/// the time the host passes, ms since 1970 written as UTC: pass the device's clock to name them by
/// local time; the folders; a duplicate's " (n)"; the tag in a device's file names); and what a
/// charger status means and how a firmware version is written.
///
/// Where the library refuses, a call throws [Refused] with its reason; a number past its field
/// throws [InvalidArgument].
abstract final class VerisenseUtilities {
  /// The folders under a sensor's ([sensorFolderSegments]): its synced binary files, its
  /// calibration CSV files, and the calibration blobs read from it.
  static const binaryFiles = 'BinaryFiles';
  static const calibrationParameters = 'CalibrationParameters';
  static const sensorCalibration = 'SensorCalibration';

  /// The six-digit PIN a unit with no passkey set pairs with, from its ID ([uniqueId], trimmed, a
  /// leading "Verisense-" dropped). Throws [Refused] unless at least 8 hex digits are left.
  static String pairingPin(String uniqueId) => _withMessages(
    (m, a) => _given(m, shimmer_logandstream_verisense_pairing_pin(m, stringIn(a, uniqueId)), 'a unique ID'),
  );

  /// The fixed passkey of passkey ID "01"; null for any other.
  static String? defaultPasskeyForId(String passkeyId) {
    checkAbi();
    return using((a) => string(shimmer_logandstream_verisense_default_passkey(stringIn(a, passkeyId))));
  }

  /// An advertised name's parts; null for a name that is not one (fewer than three parts, or one
  /// empty).
  static VerisenseAdvertisedName? parseAdvertisedName(String name) => _withMessages((m, a) {
    final n = stringIn(a, name);
    String? part(int i) => _maybe(m, shimmer_logandstream_verisense_advertised_name_part(m, n, i));
    final prefix = part(0);
    if (prefix == null) return null;
    return VerisenseAdvertisedName(prefix, part(1) ?? '', part(2) ?? '');
  });

  /// The advertised name of these parts, each trimmed; null where one is empty.
  static String? buildAdvertisedName(String prefix, String passkeyId, String uniqueId) => _withMessages(
    (m, a) => _maybe(
      m,
      shimmer_logandstream_verisense_build_advertised_name(
        m,
        stringIn(a, prefix),
        stringIn(a, passkeyId),
        stringIn(a, uniqueId),
      ),
    ),
  );

  /// The MAC ID at the end of an advertised name: the last four hex digits of its last part, upper
  /// case; null where it has fewer.
  static String? macIdFromName(String name) =>
      _withMessages((m, a) => _maybe(m, shimmer_logandstream_verisense_mac_id_from_name(m, stringIn(a, name))));

  /// The tag a host puts in a device's file names: the last four hex digits anywhere in an ID or a
  /// name, upper case; empty where it has fewer.
  static String deviceFileTag(String idOrName) => _withMessages(
    (m, a) => _given(m, shimmer_logandstream_verisense_device_file_tag(m, stringIn(a, idOrName)), 'an ID or a name'),
  );

  /// A synced binary file's name, yyMMdd_HHmmss_00000.bin. [firstPayloadIndex]: 0 to 65535.
  static String uploadBinaryFileName(int uploadTimeMs, int firstPayloadIndex) {
    final what = 'a first payload index of 0 to 65535, not $firstPayloadIndex';
    _fits([firstPayloadIndex], what);
    return _withMessages(
      (m, a) => _given(m, shimmer_logandstream_verisense_binary_file_name(m, uploadTimeMs, firstPayloadIndex), what),
    );
  }

  /// A calibration blob's file name, yyMMdd_HHmmss_XXXX.calib. [calibrationCrc]: 0 to 65535, as
  /// `VerisenseCalibration.crc` gives it.
  static String calibrationFileName(int readTimeMs, int calibrationCrc) {
    final what = 'a calibration CRC of 0 to 65535, not $calibrationCrc';
    _fits([calibrationCrc], what);
    return _withMessages(
      (m, a) => _given(m, shimmer_logandstream_verisense_calibration_file_name(m, readTimeMs, calibrationCrc), what),
    );
  }

  /// A parsed file's name, yyMMdd_HHmmss_<source>_00000.csv. [firstPayloadIndex]: 0 to 65535.
  /// Throws [Refused] for a source empty once trimmed.
  static String parsedCsvFileName(int startTimeMs, String dataSource, int firstPayloadIndex) {
    final what = 'a first payload index of 0 to 65535, not $firstPayloadIndex';
    _fits([firstPayloadIndex], what);
    return _withMessages(
      (m, a) => _given(
        m,
        shimmer_logandstream_verisense_parsed_csv_file_name(m, startTimeMs, stringIn(a, dataSource), firstPayloadIndex),
        what,
      ),
    );
  }

  /// The trial's, the participant's and the sensor's folders, each trimmed; the folders
  /// [binaryFiles], [calibrationParameters] and [sensorCalibration] go under the sensor's. Throws
  /// [Refused] where any is empty, "." or "..", or holds a slash or a backslash.
  static List<String> sensorFolderSegments(String trialId, String participantId, String sensorUniqueId) =>
      _withMessages((m, a) {
        final ids = (stringIn(a, trialId), stringIn(a, participantId), stringIn(a, sensorUniqueId));
        return [
          for (var i = 0; i < 3; i++)
            _given(m, shimmer_logandstream_verisense_sensor_folder(m, ids.$1, ids.$2, ids.$3, i), 'a folder'),
        ];
      });

  /// The file name with " (n)" before its extension, n being [duplicateIndex]. Throws [Refused] for
  /// an index under 2.
  static String applyDuplicateSuffix(String fileName, int duplicateIndex) {
    final what = 'a duplicate index of 2 or more, not $duplicateIndex';
    _fits([duplicateIndex], what);
    return _withMessages(
      (m, a) => _given(
        m,
        shimmer_logandstream_verisense_duplicate_file_name(m, stringIn(a, fileName), duplicateIndex),
        what,
      ),
    );
  }

  /// The first of [fileName] and its duplicates from " (2)" up that is none of [existing], the names
  /// already there. Throws [InvalidArgument] for a name that holds a NUL.
  static String nextAvailableDuplicateFileName(String fileName, List<String> existing) {
    if (existing.any((e) => e.contains('\u0000'))) throw const InvalidArgument('a file name holds a NUL');
    // Each name's UTF-8, ended by a NUL, one after another.
    final names = [
      for (final e in existing) ...[...utf8.encode(e), 0],
    ];
    return _withMessages(
      (m, a) => _given(
        m,
        shimmer_logandstream_verisense_next_available_file_name(
          m,
          stringIn(a, fileName),
          bytesIn(a, names),
          names.length,
        ),
        'file names that are not UTF-8',
      ),
    );
  }

  /// What a charger status value (0 to 7) means on the charger of the board of this hardware version
  /// and internal version: "Not read yet" for 7, "Unknown" for a value its chip does not give or a
  /// board whose chip is not known. Throws [InvalidArgument] for a number past its field.
  static String chargerStatusText(int hardwareMajor, int hardwareMinor, int hardwareInternal, int statusValue) {
    checkAbi();
    final what =
        'a hardware version of 0 to 255, 0 to 255 and 0 to 65535 and a status of 0 to 255; not '
        '$hardwareMajor, $hardwareMinor, $hardwareInternal and $statusValue';
    _fits([hardwareMajor, hardwareMinor, hardwareInternal, statusValue], what);
    final text = string(
      shimmer_logandstream_verisense_charger_status_text(hardwareMajor, hardwareMinor, hardwareInternal, statusValue),
    );
    return text ?? (throw InvalidArgument(what));
  }

  /// A firmware version as the library writes it: major.minor.internal, each unpadded ("2.1.3").
  static String firmwareVersionText(int major, int minor, int internal) {
    final what = 'a firmware version of 0 to 255, 0 to 255 and 0 to 65535, not $major.$minor.$internal';
    _fits([major, minor, internal], what);
    return _withMessages(
      (m, a) => _given(m, shimmer_logandstream_verisense_firmware_version_text(m, major, minor, internal), what),
    );
  }

  /// [f] with a messages handle of its own, freed after, and an arena for its arguments.
  static R _withMessages<R>(R Function(Pointer<ShimmerVerisenseMessages> m, Arena a) f) {
    final m = afterAbiCheck(shimmer_logandstream_verisense_new);
    if (m == nullptr) throw StateError("the shimmer-logandstream library could not make a Verisense's messages");
    try {
      return using((a) => f(m, a));
    } finally {
      shimmer_logandstream_verisense_free(m);
    }
  }

  /// A utility's text, copied; null where it gave none. Throws [Refused] with the library's reason
  /// where it refused.
  static String? _maybe(Pointer<ShimmerVerisenseMessages> m, Pointer<Char> text) {
    if (text != nullptr) return string(text);
    final why = string(shimmer_logandstream_verisense_refusal(m)) ?? '';
    if (why.isNotEmpty) throw Refused(why);
    return null;
  }

  /// A utility's text, which it always gives unless it refused: [InvalidArgument] for [what] where it
  /// gave none and refused nothing (a number past its field).
  static String _given(Pointer<ShimmerVerisenseMessages> m, Pointer<Char> text, String what) =>
      _maybe(m, text) ?? (throw InvalidArgument(what));

  /// Throws [InvalidArgument] for a number the C ABI's 32-bit field would not carry as it is.
  static void _fits(List<int> numbers, String what) {
    if (numbers.any((n) => n < 0 || n > 0xFFFFFFFF)) throw InvalidArgument(what);
  }
}
