import CShimmerHostCore
import Foundation
import ShimmerHostCore

/// An SD data file this library does not read: one from unsupported hardware or firmware, one
/// whose header is cut short, or one logged with SD sync, which is not supported (Consensys PRO
/// imports those). The message is the core's. The reader takes nothing more after it.
public struct SdDataFileError: Error, Equatable, Sendable, CustomStringConvertible {
    public var message: String
    /// What the same call produced before the error, in order; usually nothing.
    public var eventsBefore: [Event]

    public var description: String { message }
}

/// Reads one SD data file a LogAndStream device logged to its SD card (`000`, `001`, ... in a
/// session's folder), as Consensys imports it: the shimmer-host-core library every platform
/// uses, here through its C ABI.
///
/// The host passes the file's bytes to `receive(_:)` in order, in chunks of any size, then calls
/// `finish()` at the end. Each call returns the events it produced: INITIALISED once the header is
/// read, when `channels` is known; a SAMPLE per record, with the same channels as a streamed packet
/// and the SD clocks in place of the Bluetooth-only ones; and DISCARDED for a record the firmware
/// never stamped, or bytes at the end that are not a whole record. A file this library does not
/// read throws `SdDataFileError`.
///
///     let file = SdDataFile()
///     let handle = try FileHandle(forReadingFrom: url)
///     while let chunk = try handle.read(upToCount: 1 << 16), !chunk.isEmpty {
///         for event in try file.receive(chunk) { ... }
///     }
///     _ = try file.finish()
///
/// Not thread-safe: one thread (or one actor) at a time. One object reads one file, since each
/// file of a session carries its own header and clocks.
public final class SdDataFile {
    private let f: OpaquePointer
    /// The columns of every sample, in the order of `Event.values`: known from the INITIALISED
    /// event on. Empty before.
    public private(set) var channels: [Channel] = []

    public init() {
        guard let f = shimmer_host_core_logandstream_sd_data_file_new() else {
            preconditionFailure("the shimmer-host-core library could not make an SD data file reader")
        }
        self.f = f
    }

    deinit {
        shimmer_host_core_logandstream_sd_data_file_free(f)
    }

    /// The file's next bytes, in order.
    public func receive(_ data: Data) throws -> [Event] {
        try check(withBytes(data) { shimmer_host_core_logandstream_sd_data_file_receive(f, $0, $1) })
        return try drain()
    }

    /// The end of the file: reports what was left over.
    public func finish() throws -> [Event] {
        try check(shimmer_host_core_logandstream_sd_data_file_finish(f))
        return try drain()
    }

    /// The sampling rate in Hz, from the header; NaN before.
    public var samplingRate: Double {
        shimmer_host_core_logandstream_sd_data_file_sampling_rate(f)
    }

    /// Records read so far, including those dropped.
    public var records: Int {
        Int(shimmer_host_core_logandstream_sd_data_file_records(f))
    }

    /// Records dropped because the firmware never stamped them.
    public var droppedRecords: Int {
        Int(shimmer_host_core_logandstream_sd_data_file_dropped_records(f))
    }

    /// The header's byte 225 (C ABI 22): configuration byte 232, the event channel's settings, as
    /// the firmware acted on it for this file, raw (0xFF from firmware before the field). Nil until
    /// the header is read.
    public var buttonLogMode: Int? {
        let mode = shimmer_host_core_logandstream_sd_data_file_button_log_mode(f)
        return mode < 0 ? nil : Int(mode)
    }

    /// A Shimmer3R header's byte 226 (C ABI 22): configuration byte 233, the audio settings, as the
    /// firmware acted on it for this file, raw (0xFF from firmware before the field;
    /// `Configuration.audioModeRecordsSpeech(_:)` reads it). Nil until the header is read, and for
    /// a Shimmer3.
    public var audioMode: Int? {
        let mode = shimmer_host_core_logandstream_sd_data_file_audio_mode(f)
        return mode < 0 ? nil : Int(mode)
    }

    /// What to tell a person about the header's calibrations (C ABI 30), as
    /// `LogAndStreamProtocol.calibrationWarnings` for a connection; empty until the header is read.
    /// Found afresh each time. See `CalibrationWarning`.
    public var calibrationWarnings: [CalibrationWarning] {
        (0..<shimmer_host_core_logandstream_sd_data_file_calibration_warning_count(f)).map { i in
            CalibrationWarning(
                key: string(shimmer_host_core_logandstream_sd_data_file_calibration_warning_key(f, i)) ?? "",
                message: string(shimmer_host_core_logandstream_sd_data_file_calibration_warning(f, i)) ?? "")
        }
    }

    /// Where a channel is in `Event.values`; nil if there is none.
    public func channelIndex(_ name: String, format: Format = .calibrated) -> Int? {
        channels.index(of: name, format)
    }

    // MARK: Internals

    /// Every event the last call produced; an ERROR is thrown, after the events before it.
    private func drain() throws -> [Event] {
        var events: [Event] = []
        var error: String?
        var count: UInt32 = 0
        while case let kind = shimmer_host_core_logandstream_sd_data_file_next_event(f), kind != SHIMMER_EVENT_NONE {
            switch EventType(rawValue: kind) {
            case .sample:
                let values = doubles(shimmer_host_core_logandstream_sd_data_file_event_values(f, &count), count)
                let record = data(shimmer_host_core_logandstream_sd_data_file_event_packet(f, &count), count)
                events.append(Event(type: .sample, values: values, packet: record))
            case .initialised:
                channels = try readChannels(
                    count: shimmer_host_core_logandstream_sd_data_file_channel_count(f),
                    name: { shimmer_host_core_logandstream_sd_data_file_channel_name(self.f, $0) },
                    units: { shimmer_host_core_logandstream_sd_data_file_channel_units(self.f, $0) },
                    format: { shimmer_host_core_logandstream_sd_data_file_channel_format(self.f, $0) })
                events.append(Event(type: .initialised, message: text()))
            case .discarded:
                events.append(Event(type: .discarded, message: text()))
            case .error:
                error = text()
            default:
                throw ShimmerLibraryError.unknownEvent(kind)
            }
        }
        if let error {
            throw SdDataFileError(message: error, eventsBefore: events)
        }
        return events
    }

    private func text() -> String {
        string(shimmer_host_core_logandstream_sd_data_file_event_text(f)) ?? ""
    }
}
