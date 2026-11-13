// The event markers and audio recording in Shimmer Capture (bindings/CAPTURE.md): whether the
// firmware has each, as the probes found at READY; the event markers turned on and off, and each
// record listed as it arrives; the event channel's status and the audio recorder's status read. The
// library does the event channel and the recorder; the session keeps the records, and this holds
// what the view shows.

import Combine
import Foundation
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

/// The event markers a device sent on this connection: the newest first, at most the last 200, and
/// how many records the link lost, which is the gaps in their sequence numbers.
public struct EventMarkerList: Equatable, Sendable {
    /// The most records kept.
    public static let limit = 200

    /// The newest first.
    public private(set) var records: [EventRecord] = []
    /// Records the link lost: the sequence numbers passed over.
    public private(set) var lost = 0
    /// The sequence number the next record should have; nil before any is known. A sequence number
    /// is 16 bits: after 65535 comes 0.
    private var expected: UInt16?

    public init() {}

    /// The link opted in: the device numbers its records from 0 again.
    public mutating func optedIn() {
        expected = 0
    }

    /// A record arrived. A sequence number other than the one expected is records lost: as many as
    /// it is past the one expected, counted in 16 bits, so that a gap across 65535 counts as any
    /// other.
    public mutating func add(_ record: EventRecord) {
        let seq = UInt16(truncatingIfNeeded: record.seq)
        if let expected {
            lost += Int(seq &- expected)
        }
        expected = seq &+ 1
        records.insert(record, at: 0)
        if records.count > EventMarkerList.limit {
            records.removeLast(records.count - EventMarkerList.limit)
        }
    }

    /// Empties the list, and its count of records lost. The numbering goes on.
    public mutating func clear() {
        records = []
        lost = 0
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

    /// Why a command cannot be made now; nil if it can. The library fails the protocol on one made
    /// in another state than READY, so it is not made.
    private func notReady() -> String? {
        session.figures().ready ? nil : "the device is not READY"
    }
}
