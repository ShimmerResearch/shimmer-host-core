import CShimmerLogAndStream
import Foundation

/// A Verisense's advertised name, `<prefix>-<passkey ID>-<ID>`, in its parts
/// (`VerisenseUtilities.parseAdvertisedName(_:)`).
public struct VerisenseAdvertisedName: Equatable, Sendable {
    /// Dashes and all: `My-Trial` in `My-Trial-00-21071503ABCD`.
    public var prefix: String
    public var passkeyId: String
    public var uniqueId: String

    public init(prefix: String, passkeyId: String, uniqueId: String) {
        self.prefix = prefix
        self.passkeyId = passkeyId
        self.uniqueId = uniqueId
    }
}

/// What a host does around a Verisense (C ABI 23), named by the shimmer-logandstream library so
/// that every host does it the same: finding a unit by its advertised name, pairing, and naming
/// what it syncs, which stays the host's to write. Each call makes the library's messages handle,
/// copies the text and frees it.
///
/// Where the library refuses (an ID that is not one, an empty data source, a folder that is not
/// one), a call throws `LogAndStreamError.refused` with the library's reason; a number out of its
/// field's range throws `LogAndStreamError.invalidArgument`. Times are milliseconds since 1970,
/// written as UTC: pass the device's clock to name files by local time.
public enum VerisenseUtilities {
    /// The folders under a sensor's: its synced binary files, its calibration CSV files, and the
    /// calibration blobs read from it.
    public static let binaryFiles = SHIMMER_VERISENSE_BINARY_FILES_FOLDER
    public static let calibrationParameters = SHIMMER_VERISENSE_CALIBRATION_PARAMETERS_FOLDER
    public static let sensorCalibration = SHIMMER_VERISENSE_SENSOR_CALIBRATION_FOLDER

    /// The six-digit PIN a unit with no passkey set pairs with, from its ID (trimmed, a leading
    /// `Verisense-` dropped). Throws `LogAndStreamError.refused` unless at least 8 hex digits are
    /// left.
    public static func pairingPin(_ uniqueId: String) throws -> String {
        try withMessages { m in
            try answer(m, shimmer_logandstream_verisense_pairing_pin(m, uniqueId), "no pairing PIN")
        }
    }

    /// The fixed passkey of a passkey ID: "123456" for "01"; nil for any other, which has none to
    /// write.
    public static func defaultPasskeyForId(_ passkeyId: String) -> String? {
        string(shimmer_logandstream_verisense_default_passkey(passkeyId))
    }

    /// An advertised name's parts, the prefix keeping its dashes; nil for a name that is not one
    /// (fewer than three parts, or one empty: a name without a passkey ID is not split).
    public static func parseAdvertisedName(_ name: String) -> VerisenseAdvertisedName? {
        withMessages { m -> VerisenseAdvertisedName? in
            // Each part's text lasts until the next call: each is copied before it.
            guard let prefix = string(shimmer_logandstream_verisense_advertised_name_part(m, name, 0)),
                let passkeyId = string(shimmer_logandstream_verisense_advertised_name_part(m, name, 1)),
                let uniqueId = string(shimmer_logandstream_verisense_advertised_name_part(m, name, 2))
            else { return nil }
            return VerisenseAdvertisedName(prefix: prefix, passkeyId: passkeyId, uniqueId: uniqueId)
        }
    }

    /// The advertised name of its parts, each trimmed, joined by dashes; nil where any part is
    /// empty.
    public static func buildAdvertisedName(prefix: String, passkeyId: String, uniqueId: String) -> String? {
        withMessages { m in
            string(shimmer_logandstream_verisense_build_advertised_name(m, prefix, passkeyId, uniqueId))
        }
    }

    /// The four-hex-digit MAC ID at the end of an advertised name, in upper case; nil where its
    /// last part has fewer than four hex digits.
    public static func macIdFromName(_ name: String) -> String? {
        withMessages { m in string(shimmer_logandstream_verisense_mac_id_from_name(m, name)) }
    }

    /// The tag a host puts in a device's file names: the last four hex digits anywhere in an ID or
    /// a name, in upper case; empty where it holds fewer than four.
    public static func deviceFileTag(_ idOrName: String) -> String {
        withMessages { m in string(shimmer_logandstream_verisense_device_file_tag(m, idOrName)) } ?? ""
    }

    /// A synced binary file's name, `yyMMdd_HHmmss_00000.bin`: when it was synced, and its first
    /// payload's index (0 to 65535).
    public static func uploadBinaryFileName(uploadTimeMs: Int64, firstPayloadIndex: Int) throws -> String {
        try withMessages { m in
            try answer(
                m, shimmer_logandstream_verisense_binary_file_name(m, uploadTimeMs, number(firstPayloadIndex)),
                "a first payload index is 0 to 65535, not \(firstPayloadIndex)")
        }
    }

    /// A calibration blob's name, `yyMMdd_HHmmss_XXXX.calib`: when it was read, and its CRC
    /// (`VerisenseCalibration.crc(_:)`, 0 to 65535).
    public static func calibrationFileName(readTimeMs: Int64, calibrationCrc: Int) throws -> String {
        try withMessages { m in
            try answer(
                m, shimmer_logandstream_verisense_calibration_file_name(m, readTimeMs, number(calibrationCrc)),
                "a calibration's CRC is 0 to 65535, not \(calibrationCrc)")
        }
    }

    /// A parsed CSV file's name, `yyMMdd_HHmmss_<source>_00000.csv`: when its data starts, what it
    /// holds (trimmed), and its first payload's index (0 to 65535). Throws
    /// `LogAndStreamError.refused` for a source empty once trimmed.
    public static func parsedCsvFileName(startTimeMs: Int64, dataSource: String, firstPayloadIndex: Int) throws
        -> String
    {
        try withMessages { m in
            try answer(
                m,
                shimmer_logandstream_verisense_parsed_csv_file_name(
                    m, startTimeMs, dataSource, number(firstPayloadIndex)),
                "a first payload index is 0 to 65535, not \(firstPayloadIndex)")
        }
    }

    /// The three folders a sensor's files go in, each trimmed: the trial's, the participant's and
    /// the sensor's, with `binaryFiles`, `calibrationParameters` and `sensorCalibration` under the
    /// sensor's. Throws `LogAndStreamError.refused` where any is empty, `.` or `..`, or holds a
    /// slash or a backslash.
    public static func sensorFolderSegments(trialId: String, participantId: String, sensorUniqueId: String) throws
        -> [String]
    {
        try withMessages { m in
            try (0..<UInt32(3)).map { i -> String in
                let folder = shimmer_logandstream_verisense_sensor_folder(
                    m, trialId, participantId, sensorUniqueId, i)
                return try answer(m, folder, "no sensor folder")
            }
        }
    }

    /// A file's name as its duplicate `duplicateIndex`: ` (n)` before its extension. Throws
    /// `LogAndStreamError.refused` for an index under 2.
    public static func applyDuplicateSuffix(_ fileName: String, duplicateIndex: Int) throws -> String {
        guard let n = UInt32(exactly: duplicateIndex) else {
            throw LogAndStreamError.invalidArgument("a duplicate's index is 2 or more, not \(duplicateIndex)")
        }
        return try withMessages { m in
            try answer(m, shimmer_logandstream_verisense_duplicate_file_name(m, fileName, n), "no duplicate's name")
        }
    }

    /// The first of `fileName`, then its duplicates from ` (2)` up, that none of the names already
    /// there is. Throws `LogAndStreamError.invalidArgument` for a name holding a NUL, which no file
    /// name does.
    public static func nextAvailableDuplicateFileName(_ fileName: String, existing: [String]) throws -> String {
        // The names as the C ABI takes them: each one's UTF-8 ended by a NUL, one after another.
        var names = Data()
        for name in existing {
            if name.utf8.contains(0) {
                throw LogAndStreamError.invalidArgument("\"\(name)\" holds a NUL, which no file name does")
            }
            names.append(contentsOf: name.utf8)
            names.append(0)
        }
        return try withMessages { m -> String in
            let next: UnsafePointer<CChar>? = withBytes(names) {
                shimmer_logandstream_verisense_next_available_file_name(m, fileName, $0, $1)
            }
            return try answer(m, next, "no file name")
        }
    }

    /// What a charger status value (0 to 7) means on the charger of the board of this hardware
    /// version (0 to 255 each) and internal version (0 to 65535): "Not read yet" for 7, "Unknown"
    /// for a value its chip does not give or a board whose chip is not known.
    public static func chargerStatusText(
        hardwareMajor: Int, hardwareMinor: Int, hardwareInternal: Int, statusValue: Int
    ) throws -> String {
        let meaning = shimmer_logandstream_verisense_charger_status_text(
            number(hardwareMajor), number(hardwareMinor), number(hardwareInternal), number(statusValue))
        guard let text = string(meaning) else {
            throw LogAndStreamError.invalidArgument(
                "a charger status \(statusValue) on hardware \(hardwareMajor).\(hardwareMinor).\(hardwareInternal) is out of its range")
        }
        return text
    }

    /// A firmware version, `major.minor.internal`, each unpadded ("2.1.3"): major and minor 0 to
    /// 255, internal 0 to 65535.
    public static func firmwareVersionText(major: Int, minor: Int, internal: Int) throws -> String {
        let internalVersion = `internal`
        return try withMessages { m in
            try answer(
                m,
                shimmer_logandstream_verisense_firmware_version_text(
                    m, number(major), number(minor), number(internalVersion)),
                "a firmware version \(major).\(minor).\(internalVersion) is out of its range")
        }
    }

    // MARK: Internals

    /// A messages handle for one call, freed after it.
    private static func withMessages<R>(_ body: (OpaquePointer) throws -> R) rethrows -> R {
        guard let m = shimmer_logandstream_verisense_new() else {
            preconditionFailure("the shimmer-logandstream library could not make a Verisense's messages")
        }
        defer { shimmer_logandstream_verisense_free(m) }
        return try body(m)
    }

    /// A call's text, copied. Where it gave none: the library's refusal, with why; or, where it
    /// did not refuse, a number out of its field's range, saying `outOfRange`.
    private static func answer(_ m: OpaquePointer, _ text: UnsafePointer<CChar>?, _ outOfRange: String) throws
        -> String
    {
        if let text { return String(cString: text) }
        let why = string(shimmer_logandstream_verisense_refusal(m)) ?? ""
        throw why.isEmpty ? LogAndStreamError.invalidArgument(outOfRange) : LogAndStreamError.refused(why)
    }

    /// A number as the C ABI takes it: one that does not fit is passed as the most it takes, for
    /// the library to refuse as out of its field's range.
    private static func number(_ value: Int) -> UInt32 {
        UInt32(exactly: value) ?? .max
    }
}
