// The plot's panels, by the start of the library's channel names (the Java driver's), as
// bindings/CAPTURE.md lists them and the TypeScript page groups them (common/plot.js).

import Foundation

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

/// One panel's lines over the window: x in seconds from the window's start, a line per channel.
public struct PanelData: Identifiable, Sendable {
    public var panel: PlotPanel
    public var lines: [(name: String, units: String, points: [(x: Double, y: Double)])]
    public var id: String { panel.rawValue }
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
