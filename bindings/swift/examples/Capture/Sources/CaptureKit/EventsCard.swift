// The event markers and audio recording in Shimmer Capture (bindings/CAPTURE.md): whether the
// firmware has each, as the probes found at READY; the event markers turned on and off, and each
// record listed as it arrives; the event channel's status and the audio recorder's status read; the
// list saved as CSV; an event file, a WAV or a fingerprint file opened from this host. The library
// does the event channel, the recorder and the files; the session keeps the records, and this holds
// what the view shows.

import Combine
import Foundation
import ShimmerHostCore
import ShimmerLogAndStream

/// What a probe said of the firmware: yes, no, or not asked yet.
public func probeText(_ answer: Bool?) -> String {
    guard let answer else { return "not asked yet" }
    return answer ? "yes" : "no"
}

/// The status's two audio flags, where the firmware records audio and the status holds them; nil
/// otherwise.
public func audioFlagsText(_ f: DeviceFigures) -> String? {
    guard f.audio == true, let status = f.status, let recording = status.audioRecording,
        let fault = status.audioFault
    else { return nil }
    return "Recording audio: \(recording ? "yes" : "no"). Audio fault: \(fault ? "yes" : "no")."
}

/// An event record's time on the device's clock: its ticks, at 32768 a second, as seconds.
public func eventSeconds(_ ticks: Int) -> String {
    String(format: "%.3f", Double(ticks) / 32768)
}

/// The event markers a device sent on this connection, or an event file's records in their place:
/// the newest first, at most the last 200 shown, every one since the list was last cleared kept for
/// its CSV, and how many records the link lost, which is the gaps in their sequence numbers.
public struct EventMarkerList: Equatable, Sendable {
    /// The most records shown.
    public static let limit = 200

    /// The newest first, at most the last 200.
    public private(set) var records: [EventRecord] = []
    /// Every record since the list was last cleared, the oldest first: what Save as CSV writes.
    public private(set) var all: [EventRecord] = []
    /// Records the link lost: the sequence numbers passed over.
    public private(set) var lost = 0
    /// The event file the list shows, by its name; nil while it shows the records sent live.
    public private(set) var file: String?
    /// Added to a record's ticks for its time since the Unix epoch: the event file's
    /// `rtc_offset_ticks`, and 0 for the records sent live.
    public private(set) var offsetTicks = 0
    /// The sequence number the next record should have; nil before any is known. A sequence number
    /// is 16 bits: after 65535 comes 0.
    private var expected: UInt16?

    public init() {}

    /// The link opted in: the device numbers its records from 0 again.
    public mutating func optedIn() {
        expected = 0
    }

    /// The CSV's source: `file` while the list shows an event file, `live` otherwise.
    public var source: String { file == nil ? "live" : "file" }

    /// A record arrived. A sequence number other than the one expected is records lost: as many as
    /// it is past the one expected, counted in 16 bits, so that a gap across 65535 counts as any
    /// other. One arriving while the list shows a file clears it, and starts it afresh.
    public mutating func add(_ record: EventRecord) {
        if file != nil { clear() }
        let seq = UInt16(truncatingIfNeeded: record.seq)
        if let expected {
            lost += Int(seq &- expected)
        }
        expected = seq &+ 1
        show(record)
    }

    /// An event file's records, read by the library, in place of the list: its name, its records
    /// after the header in the file's order, and its `rtc_offset_ticks`. The link's numbering goes
    /// on.
    public mutating func showFile(_ name: String, records: [EventRecord], offsetTicks: Int) {
        clear()
        file = name
        self.offsetTicks = offsetTicks
        for record in records { show(record) }
    }

    /// Empties the list, and its count of records lost, and shows the records sent live again. The
    /// numbering goes on.
    public mutating func clear() {
        records = []
        all = []
        lost = 0
        file = nil
        offsetTicks = 0
    }

    private mutating func show(_ record: EventRecord) {
        all.append(record)
        records.insert(record, at: 0)
        if records.count > EventMarkerList.limit {
            records.removeLast(records.count - EventMarkerList.limit)
        }
    }
}

// MARK: Save as CSV

/// The CSV's row of names.
public let eventCsvNames = "source,seq,type,event,channel,button,ttl,flags,ticks,unix_ms,time_utc,dropped"

/// A record's time in milliseconds since the Unix epoch: `(ticks + offset) / 32.768`, the offset an
/// event file's `rtc_offset_ticks` and 0 for a live record.
public func eventUnixMs(ticks: Int, offsetTicks: Int) -> Double {
    Double(ticks + offsetTicks) / 32.768
}

/// A time in milliseconds since the Unix epoch in UTC, as ISO 8601 with milliseconds
/// (`2026-11-16T09:30:00.125Z`): the milliseconds taken whole toward zero, as a JavaScript Date
/// takes them.
public func isoUtc(_ unixMs: Double) -> String {
    let ms = Int64(unixMs.rounded(.towardZero))
    var seconds = ms / 1000
    var milliseconds = ms % 1000
    if milliseconds < 0 {
        seconds -= 1
        milliseconds += 1000
    }
    let f = DateFormatter()
    f.locale = Locale(identifier: "en_US_POSIX")
    f.timeZone = TimeZone(identifier: "UTC")
    f.dateFormat = "yyyy-MM-dd'T'HH:mm:ss"
    return f.string(from: Date(timeIntervalSince1970: TimeInterval(seconds))) + String(format: ".%03dZ", Int(milliseconds))
}

/// A record's row: the source; the sequence number; the type; the library's words for it; the
/// channel (0 the button, 1 the TTL input, empty for none); the button held and the TTL input high,
/// 1 or 0; the flags as `0x` and two lower-case hex digits; the ticks; the time in milliseconds
/// since the Unix epoch with three decimals, and in UTC; the edges dropped. Cells as a recording's.
public func eventCsvRow(_ r: EventRecord, source: String, offsetTicks: Int) -> String {
    let unixMs = eventUnixMs(ticks: r.ticks, offsetTicks: offsetTicks)
    let cells: [String] = [
        source, "\(r.seq)", "\(r.kind)", r.message, r.channel == 255 ? "" : "\(r.channel)",
        r.state & 1 != 0 ? "1" : "0", r.state & 2 != 0 ? "1" : "0", String(format: "0x%02x", r.flags),
        "\(r.ticks)", String(format: "%.3f", unixMs), isoUtc(unixMs), "\(r.dropped)",
    ]
    return cells.map(csvCell).joined(separator: ",")
}

/// The list as CSV: the row of names, then a row per record since it was last cleared, the oldest
/// first; lines ending CRLF.
public func eventCsv(_ list: EventMarkerList) -> String {
    ([eventCsvNames] + list.all.map { eventCsvRow($0, source: list.source, offsetTicks: list.offsetTicks) })
        .map { $0 + "\r\n" }.joined()
}

/// `events_<source>_<time>.csv`: the source `live` or `file`, and when it was saved in UTC, ISO 8601
/// with `:` and `.` as `-` (`events_live_2026-11-16T09-30-00-125Z.csv`).
public func eventCsvFileName(source: String, saved: Date) -> String {
    let stamp = isoUtc(saved.timeIntervalSince1970 * 1000)
        .replacingOccurrences(of: ":", with: "-").replacingOccurrences(of: ".", with: "-")
    return "events_\(source)_\(stamp).csv"
}

// MARK: Opening a file

/// A file the firmware writes beside a data file, by its name's extension in any case: `.WAV` a WAV,
/// `.AFP` a fingerprint file, anything else an event file.
public enum CompanionFile: Equatable, Sendable {
    case events, wav, fingerprint

    public init(name: String) {
        switch (name as NSString).pathExtension.uppercased() {
        case "WAV": self = .wav
        case "AFP": self = .fingerprint
        default: self = .events
        }
    }

    /// Reads the file's bytes, whole, by the library's parser for its kind: a WAV by its header, with
    /// its length. Throws the library's refusal.
    public func read(_ data: Data) throws -> FileRecords {
        switch self {
        case .events: return try FileRecords.parseEventFile(data)
        case .wav: return try FileRecords.parseAudioWavHeader(data, fileLength: UInt64(data.count))
        case .fingerprint: return try FileRecords.parseAudioFingerprintFile(data)
        }
    }
}

/// What the view shows of a file the library read: its name, then each field of its header as the
/// library names it, `key: value`, a number as the recording writes one and text as it is; for a
/// fingerprint file, then the count of its CHUNK records and of its LANDMARK records.
public func fileSummary(name: String, kind: CompanionFile, _ file: FileRecords) -> [String] {
    var lines = [name]
    for field in file.header.fields {
        switch field.value {
        case .number(let n): lines.append("\(field.key): \(csvNumber(n))")
        case .text(let t): lines.append("\(field.key): \(t)")
        }
    }
    if kind == .fingerprint {
        let kinds: [String?] = file.records.dropFirst().map { $0.text("kind") }
        lines.append("CHUNK records: \(kinds.filter { $0 == "CHUNK" }.count)")
        lines.append("LANDMARK records: \(kinds.filter { $0 == "LANDMARK" }.count)")
    }
    return lines
}

/// An event file's records after its header, as the event channel sends them.
public func eventFileRecords(_ file: FileRecords) -> [EventRecord] {
    file.records.dropFirst().map { r -> EventRecord in
        let integer = { (key: String) -> Int in r.number(key).map { Int($0) } ?? 0 }
        return EventRecord(
            kind: integer("kind"), flags: integer("flags"), seq: integer("seq"), ticks: integer("ticks"),
            channel: integer("channel"), state: integer("state"), dropped: integer("dropped"),
            message: r.text("describe") ?? "")
    }
}

@MainActor
public final class EventsCard: ObservableObject {
    /// The records listed, and how many the link lost.
    @Published public private(set) var markers = EventMarkerList()
    /// What the probes said: whether the firmware has the event markers, and records audio; nil
    /// until asked.
    @Published public private(set) var eventChannel: Bool?
    @Published public private(set) var audio: Bool?
    /// The status's two audio flags, where the firmware records audio.
    @Published public private(set) var audioFlags: String?
    /// Whether the device is READY, which every command here needs.
    @Published public private(set) var ready = false
    /// Whether the event markers are on, by the last on or off the device acknowledged.
    @Published public private(set) var markersOn = false
    /// The last on or off: the library's message, and whether the device acknowledged it.
    @Published public private(set) var streamResult: (message: String, complete: Bool)?
    /// The event channel's status and the audio recorder's, each in the library's words, or why it
    /// was not read.
    @Published public private(set) var eventStatus: String?
    @Published public private(set) var audioStatus: String?
    @Published public private(set) var busy = false
    /// The file last opened: what the library read of it (`fileSummary`), or its name and the
    /// library's refusal.
    @Published public private(set) var opened: (lines: [String], refused: Bool)?

    public let session: DeviceSession

    public init(session: DeviceSession) {
        self.session = session
    }

    /// Takes what the session holds now: the records, what the probes said, the audio flags.
    public func refresh() {
        let list = session.eventMarkers()
        if list != markers { markers = list }
        let f = session.figures()
        if f.eventChannel != eventChannel { eventChannel = f.eventChannel }
        if f.audio != audio { audio = f.audio }
        let flags = audioFlagsText(f)
        if flags != audioFlags { audioFlags = flags }
        if f.ready != ready { ready = f.ready }
        if f.eventMarkersOn != markersOn { markersOn = f.eventMarkersOn }
    }

    /// Turns the event markers on or off: from READY, and only where the probe said the firmware
    /// has them. What failed, or nil.
    public func setMarkers(_ on: Bool) async -> String? {
        var why = notReady()
        if why == nil && session.figures().eventChannel != true {
            why = "the firmware has not said it has the event markers"
        }
        if let why {
            streamResult = (why, false)
            return why
        }
        busy = true
        defer { busy = false }
        let e = await session.await({ try $0.setEventStream(on) }) { $0.type == .eventStreamResult }
        let r = e?.eventStream
        streamResult = (r?.message ?? "the event markers call did not finish", r?.complete == true)
        refresh()
        return r?.complete == true ? nil : streamResult?.message
    }

    /// Reads the event channel's status: from READY; where the probe did not say yes the library
    /// refuses it, saying why. What failed (that refusal among it), or nil.
    public func readEventStatus() async -> String? {
        if let why = notReady() {
            eventStatus = why
            return why
        }
        busy = true
        defer { busy = false }
        let e = await session.await({ try $0.readEventChannelStatus() }) {
            $0.type == .eventChannelStatus
                || ($0.type == .discarded && ($0.message ?? "").hasPrefix("read_event_channel_status()"))
        }
        if let status = e?.eventChannelStatus {
            eventStatus = status.message
            return nil
        }
        eventStatus = e?.message ?? "the event status read did not finish"
        return eventStatus
    }

    /// Reads the audio recorder's status, as the event channel's is read. What failed, or nil.
    public func readAudioStatus() async -> String? {
        if let why = notReady() {
            audioStatus = why
            return why
        }
        busy = true
        defer { busy = false }
        let e = await session.await({ try $0.readAudioStatus() }) {
            $0.type == .audioStatus || ($0.type == .discarded && ($0.message ?? "").hasPrefix("read_audio_status()"))
        }
        if let status = e?.audioStatus {
            audioStatus = status.message
            return nil
        }
        audioStatus = e?.message ?? "the audio status read did not finish"
        return audioStatus
    }

    /// Empties the list, and its count of records lost.
    public func clear() {
        session.clearEventMarkers()
        refresh()
    }

    /// Saves the list as CSV in `folder`, where a recording is saved; its URL.
    public func saveCsv(folder: URL, saved: Date = Date()) throws -> URL {
        let list = session.eventMarkers()
        guard !list.all.isEmpty else { throw LinkError("no record to save") }
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let url = folder.appendingPathComponent(eventCsvFileName(source: list.source, saved: saved))
        try Data(eventCsv(list).utf8).write(to: url)
        session.note(.info, "saved \(list.all.count) event marker(s) to \(url.lastPathComponent)")
        return url
    }

    /// Opens a file from this host, read by the library whole: an event file, whose records replace
    /// the list; a WAV; a fingerprint file. What the library read is shown; a file it does not read
    /// shows its refusal, and the list is unchanged. The refusal, or nil.
    public func open(name: String, data: Data) -> String? {
        let kind = CompanionFile(name: name)
        let file: FileRecords
        do {
            file = try kind.read(data)
        } catch ShimmerLibraryError.refused(let why) {
            opened = ([name, why], true)
            return "\(name): \(why)"
        } catch {
            opened = ([name, "\(error)"], true)
            return "\(name): \(error)"
        }
        opened = (fileSummary(name: name, kind: kind, file), false)
        if kind == .events {
            let offset = file.header.number("rtc_offset_ticks").map { Int($0) } ?? 0
            session.showEventFile(name, records: eventFileRecords(file), offsetTicks: offset)
            refresh()
        }
        session.note(.info, "opened \(name): \(file.records.count - 1) record(s) after its header")
        return nil
    }

    /// Why a command cannot be made now; nil if it can. The library refuses one made in another
    /// state than READY unsent, so it is not made.
    private func notReady() -> String? {
        session.figures().ready ? nil : "the device is not READY"
    }
}
