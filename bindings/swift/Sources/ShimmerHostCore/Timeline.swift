// How a stream's RealTime values were placed (C ABI 32): each streamed sample's time on the
// device's clock, as log-and-stream-common's docs/SHIMMER3_TIMEKEEPING.md §7.1 places a stream on
// an absolute timeline.

/// Where a stream's RealTime values come from (`Timeline.source`). The last clock read before the
/// stream (`LogAndStreamProtocol.readRealTimeClock`) anchors it.
public enum TimelineSource: Int, Sendable {
    /// The first packet's arrival on the host's clock, as System_Timestamp_Plot: no clock read
    /// since the clock was last set, or a status saying the clock was never set.
    case host = 1
    /// A Shimmer3: the clock is the packet counter plus an offset the firmware never sends over
    /// Bluetooth, so the offset is taken from the clock read's midpoint against the arrival of the
    /// packet with the least delay in the stream's first 500 ms, its samples held until then.
    case estimated = 2
    /// A Shimmer3R: the packet timestamp is the low 24 bits of the clock the read gave.
    case exact = 3
}

/// How a stream's RealTime values were placed (`LogAndStreamProtocol.timeline`). Samples are
/// spaced by the device's counter whatever the source.
public struct Timeline: Equatable, Sendable {
    public var source: TimelineSource
    /// The stream's first sample, in milliseconds since the Unix epoch on the device's clock.
    public var firstSampleMs: Double
    /// How far that may be off, in milliseconds: 0 exact, half the clock read's round trip
    /// estimated, NaN on the host's clock.
    public var uncertaintyMs: Double
    /// The counter's wraps that a gap in the stream hid and the host's clock showed, added back.
    public var recoveredWraps: Int
    /// Exact only: how much further the host's estimate of the first sample could have been off
    /// before another wrap's value would have been nearer, in milliseconds; NaN otherwise.
    public var wrapMarginMs: Double
    /// The device's clock minus the host's, in milliseconds, from the clock read that anchored the
    /// stream: the value read against the host's clock at the read's midpoint, give or take half
    /// its round trip. Above 0 when the device is ahead; NaN on the host's clock (C ABI 37).
    public var skewMs: Double

    /// From the C ABI's 6 values, in its order; nil when the source is 0 (not placed yet).
    init?(values v: [Double]) {
        guard v.count >= 6, v[0].isFinite, v[3].isFinite, let source = TimelineSource(rawValue: Int(v[0])) else {
            return nil
        }
        self.source = source
        firstSampleMs = v[1]
        uncertaintyMs = v[2]
        recoveredWraps = Int(v[3])
        wrapMarginMs = v[4]
        skewMs = v[5]
    }
}
