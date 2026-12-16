// The plot's panels, by the start of the library's channel names (the Java driver's), as
// bindings/CAPTURE.md lists them and the TypeScript page groups them (common/plot.js); and the event
// markers drawn on them.

import Foundation
import ShimmerHostCore
import ShimmerLogAndStream

public enum PlotPanel: String, CaseIterable, Sendable {
    case lowNoiseAccel = "Low-noise accel"
    case wideRangeAccel = "Wide-range accel"
    case gyro = "Gyro"
    case mag = "Mag"
    case battery = "Battery"
    case pressure = "Pressure"
    case temperature = "Temperature"
    case adc = "ADC"
    case exg = "ExG"
    case gsr = "GSR"
    case ppg = "PPG"
    case soundLevel = "Sound level"
    case other = "Other"
}

/// The panel a channel is drawn in; nil for the timestamps and the reception figures, which are not
/// signals.
public func plotPanel(for name: String) -> PlotPanel? {
    if name.contains("Timestamp") || name.hasPrefix("Packet_Reception_Rate") { return nil }
    if name.hasPrefix("Accel_LN_") { return .lowNoiseAccel }
    if name.hasPrefix("Accel_WR_") { return .wideRangeAccel }
    if name.hasPrefix("Gyro_") { return .gyro }
    if name.hasPrefix("Mag_") { return .mag }
    if name == "Battery" { return .battery }
    if name.hasPrefix("Pressure_") { return .pressure }
    if name.hasPrefix("Temperature_") || name == "Skin_Temperature" { return .temperature }
    if name.range(of: #"^(Int|Ext)_Exp_A\d+$"#, options: .regularExpression) != nil { return .adc }
    // The ExG status bytes are register readbacks, not signals: they go to Other.
    if name.range(of: #"^(ExG[12]_CH|Test_CHIP[12]_CH|ECG_|EMG_)"#, options: .regularExpression) != nil,
        name.range(of: #"_Status\d$"#, options: .regularExpression) == nil
    {
        return .exg
    }
    if name.hasPrefix("GSR_") { return .gsr }
    if name.range(of: #"^PPG\d?_A\d+$"#, options: .regularExpression) != nil { return .ppg }
    // A panel of its own: a few dB of change would be lost on an axis shared with the battery's percentage.
    if name == "Sound_Level" { return .soundLevel }
    return .other
}

/// One panel's lines over the window: x in seconds from the window's start, a line per channel; and
/// the event markers in the window, on the same x, drawn on every panel.
public struct PanelData: Identifiable, Sendable {
    public var panel: PlotPanel
    public var lines: [(name: String, units: String, points: [(x: Double, y: Double)])]
    public var markers: [PlotMarker] = []
    public var id: String { panel.rawValue }
}

/// The input an event marker is of, which its line's colour says.
public enum MarkerInput: Sendable {
    case button, ttl, other
}

/// An event record drawn on the plot: a dashed vertical line at `x`, with the library's words for it
/// beside it.
public struct PlotMarker: Equatable, Sendable {
    /// On the plot's time axis, in seconds.
    public var x: Double
    public var label: String
    public var input: MarkerInput
}

/// Where a record is drawn on the plot's time axis (bindings/CAPTURE.md): by its distance from the
/// latest sample the device sent, the low 24 bits of the record's ticks less that sample's raw
/// Timestamp, taken as a signed 24-bit difference, at 32768 ticks a second, added to where that
/// sample is. The records and the packets' timestamps are the one clock, so this holds on any axis,
/// and for a record that arrives after packets sampled later than its edge.
public func markerX(ticks: Int, latestTimestamp: Int, latestX: Double) -> Double {
    var delta = ((ticks & 0xFF_FFFF) - (latestTimestamp & 0xFF_FFFF)) & 0xFF_FFFF
    if delta >= 0x80_0000 { delta -= 0x100_0000 }
    return latestX + Double(delta) / 32768
}

/// A record as the plot draws it: an edge (type 1) or a loss of edges (type 4), placed by
/// `markerX`, coloured for its input; nil for the inputs' state (2) and a heartbeat (3), which are
/// listed but not drawn.
public func plotMarker(_ record: EventRecord, latestTimestamp: Int, latestX: Double) -> PlotMarker? {
    guard record.kind == 1 || record.kind == 4 else { return nil }
    let input: MarkerInput = record.channel == 0 ? .button : record.channel == 1 ? .ttl : .other
    return PlotMarker(
        x: markerX(ticks: record.ticks, latestTimestamp: latestTimestamp, latestX: latestX), label: record.message,
        input: input)
}

/// Which of the markers at these positions (in points, in order) have their label drawn: one that
/// would sit on the last one labelled, closer than `gap`, is left out; its line is drawn. One exactly
/// `gap` away is drawn.
public func markerLabelled(_ positions: [Double], gap: Double = 40) -> [Bool] {
    var last = -Double.infinity
    return positions.map { px in
        guard px - last >= gap else { return false }
        last = px
        return true
    }
}

/// The event markers on a device's plot: at most the last 500, in time order, the earliest dropped
/// first.
public struct PlotMarkerList: Sendable {
    /// The most markers kept.
    public static let limit = 500

    public private(set) var markers: [PlotMarker] = []

    public init() {}

    /// A marker drawn. A record can arrive after later samples, so the list is kept in time order.
    public mutating func add(_ marker: PlotMarker) {
        markers.append(marker)
        if markers.count > 1, markers[markers.count - 2].x > marker.x {
            markers.sort { $0.x < $1.x }
        }
        if markers.count > PlotMarkerList.limit {
            markers.removeFirst(markers.count - PlotMarkerList.limit)
        }
    }

    public mutating func clear() {
        markers = []
    }
}

/// The last samples a device streamed, for the plot: a ring of the arrival time and every value.
struct SampleRing {
    private var times: [Double] = []
    private var rows: [[Double]] = []
    private var start = 0
    let capacity: Int

    init(capacity: Int) {
        self.capacity = max(1, capacity)
    }

    mutating func append(time: Double, values: [Double]) {
        if rows.count < capacity {
            times.append(time)
            rows.append(values)
        } else {
            times[start] = time
            rows[start] = values
            start = (start + 1) % capacity
        }
    }

    mutating func clear() {
        times = []
        rows = []
        start = 0
    }

    /// The samples within `seconds` of the last, oldest first, at most `limit` of them evenly spread.
    func recent(seconds: Double, limit: Int) -> [(time: Double, values: [Double])] {
        guard let last = times.indices.last.map({ times[(start + $0) % times.count] }) else { return [] }
        var out: [(Double, [Double])] = []
        let count = rows.count
        var first = count
        while first > 0 && times[(start + first - 1) % count] >= last - seconds { first -= 1 }
        let step = max(1, (count - first) / max(1, limit))
        var i = first
        while i < count {
            let k = (start + i) % count
            out.append((times[k], rows[k]))
            i += step
        }
        return out
    }
}
