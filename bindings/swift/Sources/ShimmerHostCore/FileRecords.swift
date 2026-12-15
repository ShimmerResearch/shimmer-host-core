import CShimmerHostCore
import Foundation

// The files the firmware writes beside a data file (C ABI 22). Each kind has a root of its own on
// the card, with the data file's path under it: events/ for the event file, which has the data
// file's name, and audio/ for the WAV and the fingerprint file, which add .WAV and .AFP to it.

/// A kind of file the firmware writes beside a data file: `all` lists them, and
/// `LogAndStreamProtocol.sdCompanionPath(_:kind:fileExtension:)` and `sdDataPath(forCompanion:)`
/// give the paths either way.
public struct SdCompanionKind: Equatable, Sendable {
    /// Its number in the C ABI: `sdCompanionPath(_:kind:fileExtension:)`'s `kind`.
    public var index: Int
    /// Its name, the root of its tree on the card: "events", "audio".
    public var name: String
    /// Its files' extensions, each with its dot (".WAV", ".AFP"), one file for each beside a data
    /// file; empty for the event file, which has the data file's own name.
    public var extensions: [String]

    public init(index: Int, name: String, extensions: [String]) {
        self.index = index
        self.name = name
        self.extensions = extensions
    }

    /// Every kind, in the C ABI's order.
    public static var all: [SdCompanionKind] {
        (0..<shimmer_host_core_logandstream_sd_companion_kind_count()).map { kind -> SdCompanionKind in
            let count: UInt32 = shimmer_host_core_logandstream_sd_companion_extension_count(kind)
            let extensions: [String] = (0..<count).map { i -> String in
                string(shimmer_host_core_logandstream_sd_companion_extension(kind, i)) ?? ""
            }
            return SdCompanionKind(
                index: Int(kind), name: string(shimmer_host_core_logandstream_sd_companion_kind_name(kind)) ?? "",
                extensions: extensions)
        }
    }
}

/// A file the firmware wrote beside a data file (an event file, an audio WAV's header, an audio
/// fingerprint file), read once from its bytes by the shimmer-host-core library every platform
/// uses, here through its C ABI, into records of named fields, as a factory test report is
/// (`VerisenseRecord`): a flag is 1 or 0, ticks are the Shimmer clock's, 32768 a second, and a
/// value the file does not give is not there. A file that does not read throws
/// `LogAndStreamError.refused` with the library's reason.
///
///     let events = try FileRecords.parseEventFile(Data(contentsOf: url))
///     let complete = events.header.number("complete") == 1
///     for record in events.records.dropFirst() { ... record.number("ticks"), record.text("describe") ... }
public struct FileRecords: Equatable, Sendable {
    /// The file's header first (record 0), then a record for each the file holds, in its order.
    public var records: [VerisenseRecord]

    public init(records: [VerisenseRecord]) {
        self.records = records
    }

    /// The file's header: record 0.
    public var header: VerisenseRecord {
        records.first ?? VerisenseRecord(fields: [])
    }

    /// Reads an event file, whole. The header: `version`, `header_length`, `record_length`,
    /// `hardware_version`, `file_open_ticks` (the data file's initial timestamp),
    /// `rtc_offset_ticks` (a Shimmer3's offset to real-world time, added to a record's ticks),
    /// `config_time`, `firmware_identifier`, `firmware_major`, `firmware_minor`,
    /// `firmware_internal`, `first_seq`, `opened_for` (1 the session's start, 2 a split) and
    /// `inputs`; then `trailing_bytes` (bytes after the last whole record) and `complete` (1 if it
    /// ends with a final record; a file without one was cut short). Each record after it is one
    /// event record: `kind`, `flags`, `seq`, `ticks`, `channel`, `state` and `dropped`, as an
    /// `EventRecord`'s, then `describe`, text, what it says.
    public static func parseEventFile(_ data: Data) throws -> FileRecords {
        let handle: OpaquePointer? = withBytes(data) { shimmer_host_core_logandstream_event_file_parse($0, $1) }
        return try read(handle)
    }

    /// Reads an audio WAV's header, from the file's first 512 bytes or more of it. `fileLength` is
    /// the whole file's length in bytes, from which a file cut short has its sample count; nil
    /// where it is not known, and then the count is from the bytes given where they are more than
    /// the header. One record: `format_version`, `hardware_version`, `mode`, `opened_for` (0 the
    /// session's start, 1 a split), `file_number`, `data_file_ticks`, `config_time`,
    /// `firmware_identifier`, `firmware_major`, `firmware_minor`, `firmware_internal`, `mac`
    /// (text), `decimation`, `gain`, `closed` (0 for a file cut short, whose sizes and summary are
    /// not to be trusted), `fault`, `escape_drains`, `write_errors`, `adf_errors`, `adf_saturation`
    /// and `adf_overflow`; then `data_offset`, `samples_in_header`, `data_bytes_in_header`,
    /// `samples` (the samples the file holds; not there where that is not known),
    /// `first_sample_ticks`, `last_sample_ticks` and `silence_samples`.
    public static func parseAudioWavHeader(_ data: Data, fileLength: UInt64? = nil) throws -> FileRecords {
        let length: UInt64 = fileLength ?? 0
        let handle: OpaquePointer? = withBytes(data) {
            shimmer_host_core_logandstream_audio_wav_header_parse($0, $1, length)
        }
        return try read(handle)
    }

    /// Reads an audio fingerprint file, whole. The header: the same fields as a WAV's from
    /// `format_version` to `adf_overflow`, then `layout_version`, `header_length`,
    /// `sample_rate_hz`, `frame_hop_samples`, `chunk_header_length`, `record_length`,
    /// `chunk_samples`, `chunk_hop_samples`, `first_chunk_ticks`, `chunks`, `last_chunk_ticks`,
    /// `records` and `chunks_skipped`; then `last_chunk_truncated` (1 where the last chunk holds
    /// fewer records than it says: ignore that chunk) and `trailing_bytes`. Then, in the file's
    /// order, a record per chunk, its `kind` the text CHUNK, with `index`, `start_ticks`,
    /// `declared_records` and `records` (those the file holds), each followed by a record per
    /// landmark of it, its `kind` the text LANDMARK, with `raw`, `t1`, `dt`, `df`, `f1`, `hash` and
    /// `record_ticks` (when it occurred).
    public static func parseAudioFingerprintFile(_ data: Data) throws -> FileRecords {
        let handle: OpaquePointer? = withBytes(data) {
            shimmer_host_core_logandstream_audio_fingerprint_file_parse($0, $1)
        }
        return try read(handle)
    }

    private static func read(_ r: OpaquePointer?) throws -> FileRecords {
        guard let r else {
            preconditionFailure("the shimmer-host-core library could not read a file's records")
        }
        defer { shimmer_host_core_file_records_free(r) }
        if let why = string(shimmer_host_core_file_records_refusal(r)) {
            throw LogAndStreamError.refused(why)
        }
        let records: [VerisenseRecord] = (0..<shimmer_host_core_file_records_record_count(r)).map { record in
            verisenseRecord(
                shimmer_host_core_file_records_field_count(r, record),
                key: { shimmer_host_core_file_records_field_key(r, record, $0) },
                number: { shimmer_host_core_file_records_field_number(r, record, $0) },
                text: { shimmer_host_core_file_records_field_text(r, record, $0) })
        }
        return FileRecords(records: records)
    }
}
