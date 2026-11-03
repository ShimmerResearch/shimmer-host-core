// The device's clock against this host's (bindings/CAPTURE.md): one reading, and the drift measured
// over many, fitted by least squares.

import Foundation

/// The device's clock read once, with this host's at the middle of the round trip.
public struct ClockReading: Equatable, Sendable {
    /// The device's clock, in milliseconds since the Unix epoch (UTC).
    public var deviceMs: Double
    /// This host's, at the middle of the round trip.
    public var hostMs: Double
    public var roundTripMs: Double

    /// The device's clock less this host's.
    public var offsetMs: Double { deviceMs - hostMs }

    public init(deviceMs: Double, sentMs: Double, backMs: Double) {
        self.deviceMs = deviceMs
        hostMs = (sentMs + backMs) / 2
        roundTripMs = backMs - sentMs
    }
}

/// How fast the device's clock runs against this host's: readings over time, and the least-squares
/// slope of their offsets. A step in this host's own clock (NTP setting it) starts a new fit.
public struct ClockDrift: Sendable {
    public struct Sample: Equatable, Sendable {
        public var reading: ClockReading
        /// Which fit it belongs to, from 0.
        public var fit: Int
    }

    public let startedAt: Date
    public private(set) var samples: [Sample] = []
    public private(set) var fit = 0
    /// This host's wall clock less its monotonic one, at the last sample.
    private var base: Double?

    public init(startedAt: Date = Date()) {
        self.startedAt = startedAt
    }

    /// Adds a reading. `wallMinusMonotonicMs` is this host's wall clock less its monotonic clock
    /// now: when it moves by more than a second, the wall clock was set, and a new fit starts.
    /// The step, if there was one.
    @discardableResult
    public mutating func add(_ reading: ClockReading, wallMinusMonotonicMs: Double) -> Double? {
        var step: Double?
        if let base, abs(wallMinusMonotonicMs - base) > 1000 {
            step = wallMinusMonotonicMs - base
            fit += 1
        }
        base = wallMinusMonotonicMs
        samples.append(Sample(reading: reading, fit: fit))
        return step
    }

    /// The samples of the fit under way.
    public var current: [Sample] { samples.filter { $0.fit == fit } }

    /// The slope of offset against this host's time, a fraction (1e-6 is 1 ppm); NaN under 3 samples.
    public var slope: Double {
        let points = current.map { (x: $0.reading.hostMs, y: $0.reading.offsetMs) }
        guard points.count >= 3 else { return .nan }
        let n = Double(points.count)
        let mx = points.reduce(0) { $0 + $1.x } / n
        let my = points.reduce(0) { $0 + $1.y } / n
        let sxx = points.reduce(0) { $0 + ($1.x - mx) * ($1.x - mx) }
        let sxy = points.reduce(0) { $0 + ($1.x - mx) * ($1.y - my) }
        return sxx > 0 ? sxy / sxx : .nan
    }

    /// Over how long the fit under way has measured, in seconds.
    public var seconds: Double {
        let c = current
        guard let first = c.first, let last = c.last else { return 0 }
        return (last.reading.hostMs - first.reading.hostMs) / 1000
    }

    /// A row of names, then a row per sample.
    public func csv() -> String {
        var lines = ["host_ms,device_ms,round_trip_ms,offset_ms,fit"]
        for s in samples {
            let r = s.reading
            lines.append([r.hostMs, r.deviceMs, r.roundTripMs, r.offsetMs].map(csvNumber).joined(separator: ",") + ",\(s.fit + 1)")
        }
        return lines.joined(separator: "\n") + "\n"
    }
}

/// A clock difference: "+1.234 s", or past a minute "-31 d 14:16:14.931".
public func clockDifference(_ ms: Double) -> String {
    let sign = ms >= 0 ? "+" : "-"
    let a = abs(ms) / 1000
    if a < 60 { return sign + String(format: "%.3f s", a) }
    let d = Int(a / 86400)
    let h = Int(a.truncatingRemainder(dividingBy: 86400) / 3600)
    let m = Int(a.truncatingRemainder(dividingBy: 3600) / 60)
    let s = a.truncatingRemainder(dividingBy: 60)
    return sign + (d > 0 ? "\(d) d " : "") + String(format: "%d:%02d:%06.3f", h, m, s)
}
