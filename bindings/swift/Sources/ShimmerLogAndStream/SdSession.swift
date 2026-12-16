import CShimmerHostCore
import Foundation
import ShimmerHostCore

/// Reads the files of one logging session a LogAndStream device wrote to its SD card (`000`, `001`,
/// ...: the firmware opens a new one every hour of sampling) one after another as one recording, as
/// Consensys imports a session: the shimmer-host-core library every platform uses, here through
/// its C ABI.
///
/// `chooseFiles(_:)` chooses the files from the names in the session's folder, in the order to read
/// them. Then, for each in turn, `startFile(_:)` with its name, its bytes to `receive(_:)` in order
/// and in chunks of any size, and `finishFile()`; and `finish()` at the end. Each call returns the
/// events it produced, as `SdDataFile`'s do: INITIALISED once, for the first file, when `channels`
/// is known; a SAMPLE per record; DISCARDED for a record the firmware never stamped. An ERROR is
/// returned as an event, not thrown, since the session goes on after it: a file whose header is not
/// the first's (the MAC address, the sampling rate, the enabled sensors, the trial ID) is refused,
/// the error naming it and saying why, and the rest of it ignored; and `finish()` gives one if no
/// file held a sample. A file holding only its header, or nothing, adds nothing.
///
///     let session = SdSession()
///     for name in try SdSession.chooseFiles(try FileManager.default.contentsOfDirectory(atPath: folder)) {
///         var events = try session.startFile(name)
///         events += try session.receive(Data(contentsOf: URL(fileURLWithPath: folder + "/" + name)))
///         events += try session.finishFile()
///     }
///     _ = try session.finish()
///
/// Not thread-safe: one thread (or one actor) at a time.
public final class SdSession {
    private let s: OpaquePointer
    /// The columns of every sample, in the order of `Event.values`, the same in every file: known
    /// from the INITIALISED event on. Empty before.
    public private(set) var channels: [Channel] = []

    public init() {
        guard let s = shimmer_host_core_logandstream_sd_session_new() else {
            preconditionFailure("the shimmer-host-core library could not make an SD session reader")
        }
        self.s = s
    }

    deinit {
        shimmer_host_core_logandstream_sd_session_free(s)
    }

    /// A session's data files from the names in its folder, in the order to read them, which is by
    /// number (`999` before `1000`). A name with a dot is not a data file and is left out; every
    /// other name must be a file's number, given once. Throws `ShimmerLibraryError.refused` with the
    /// library's reason for a name that is neither, a number given twice, or no data file at all;
    /// `ShimmerLibraryError.invalidArgument` for a name holding a line feed, which no file name does.
    public static func chooseFiles(_ names: [String]) throws -> [String] {
        if let name = names.first(where: { $0.contains("\n") }) {
            throw ShimmerLibraryError.invalidArgument("\"\(name)\" holds a line feed, which no file name does")
        }
        let session = SdSession()
        let rc = shimmer_host_core_logandstream_sd_session_choose_files(session.s, names.joined(separator: "\n"))
        if rc == SHIMMER_ERROR_REFUSED {
            throw ShimmerLibraryError.refused(string(shimmer_host_core_logandstream_sd_session_refusal(session.s)) ?? "")
        }
        try check(rc)
        return (0..<UInt32(rc)).map { string(shimmer_host_core_logandstream_sd_session_file_name(session.s, $0)) ?? "" }
    }

    /// Starts the session's next file, `name` the name it was chosen by, which what the events say
    /// about the file names. A file still open is finished first, and its last events returned.
    public func startFile(_ name: String) throws -> [Event] {
        try check(shimmer_host_core_logandstream_sd_session_start_file(s, name))
        return try drain()
    }

    /// The open file's next bytes, in order.
    public func receive(_ data: Data) throws -> [Event] {
        try check(withBytes(data) { shimmer_host_core_logandstream_sd_session_receive(s, $0, $1) })
        return try drain()
    }

    /// The end of the open file: reports what was left over.
    public func finishFile() throws -> [Event] {
        try check(shimmer_host_core_logandstream_sd_session_finish_file(s))
        return try drain()
    }

    /// The end of the session: finishes the open file, then an ERROR if no file held a sample.
    public func finish() throws -> [Event] {
        try check(shimmer_host_core_logandstream_sd_session_finish(s))
        return try drain()
    }

    /// The sampling rate in Hz, from the headers; NaN before.
    public var samplingRate: Double {
        shimmer_host_core_logandstream_sd_session_sampling_rate(s)
    }

    /// Records read in the session's files so far, including those dropped.
    public var records: Int {
        Int(shimmer_host_core_logandstream_sd_session_records(s))
    }

    /// Records dropped because the firmware never stamped them, in all the session's files.
    public var droppedRecords: Int {
        Int(shimmer_host_core_logandstream_sd_session_dropped_records(s))
    }

    /// The header's byte 225 (C ABI 22), as `SdDataFile.buttonLogMode`, of the session's last file
    /// whose header was accepted. Nil before one is.
    public var buttonLogMode: Int? {
        let mode = shimmer_host_core_logandstream_sd_session_button_log_mode(s)
        return mode < 0 ? nil : Int(mode)
    }

    /// A Shimmer3R header's byte 226 (C ABI 22), as `SdDataFile.audioMode`, of the session's last
    /// file whose header was accepted. Nil before one is, and for a Shimmer3.
    public var audioMode: Int? {
        let mode = shimmer_host_core_logandstream_sd_session_audio_mode(s)
        return mode < 0 ? nil : Int(mode)
    }

    /// Where a channel is in `Event.values`; nil if there is none.
    public func channelIndex(_ name: String, format: Format = .calibrated) -> Int? {
        channels.index(of: name, format)
    }

    // MARK: Internals

    /// Every event the last call produced, an ERROR among them.
    private func drain() throws -> [Event] {
        var events: [Event] = []
        var count: UInt32 = 0
        while case let kind = shimmer_host_core_logandstream_sd_session_next_event(s), kind != SHIMMER_EVENT_NONE {
            switch EventType(rawValue: kind) {
            case .sample:
                let values = doubles(shimmer_host_core_logandstream_sd_session_event_values(s, &count), count)
                let record = data(shimmer_host_core_logandstream_sd_session_event_packet(s, &count), count)
                events.append(Event(type: .sample, values: values, packet: record))
            case .initialised:
                channels = try readChannels(
                    count: shimmer_host_core_logandstream_sd_session_channel_count(s),
                    name: { shimmer_host_core_logandstream_sd_session_channel_name(self.s, $0) },
                    units: { shimmer_host_core_logandstream_sd_session_channel_units(self.s, $0) },
                    format: { shimmer_host_core_logandstream_sd_session_channel_format(self.s, $0) })
                events.append(Event(type: .initialised, message: text()))
            case .discarded:
                events.append(Event(type: .discarded, message: text()))
            case .error:
                events.append(Event(type: .error, message: text()))
            default:
                throw ShimmerLibraryError.unknownEvent(kind)
            }
        }
        return events
    }

    private func text() -> String {
        string(shimmer_host_core_logandstream_sd_session_event_text(s)) ?? ""
    }
}
