import CShimmerHostCore
import Foundation

// The clock drift (C ABI 50): how fast a device's clock runs against this host's, measured over a
// live link, as the core fits it.

/// What a reading showed when it was added (the C ABI's SHIMMER_CLOCK_DRIFT_).
public enum ClockDriftEventKind: Int32, CaseIterable, Sendable {
    /// One more reading in the series.
    case reading = 1
    /// This host's wall clock was set: the series starts again from this reading.
    case hostStep = 2
    /// The device's clock stepped. The reading is in the series.
    case deviceStep = 3
}

/// What `ClockDriftMonitor.add` found.
public struct ClockDriftEvent: Equatable, Sendable {
    public var kind: ClockDriftEventKind
    /// How far this host's clock was set (`.hostStep`) or the device's stepped (`.deviceStep`), in
    /// seconds; 0 for a `.reading`.
    public var stepS: Double

    public init(kind: ClockDriftEventKind, stepS: Double = 0) {
        self.kind = kind
        self.stepS = stepS
    }
}

/// The device's clock read once.
public struct ClockDriftReading: Equatable, Sendable {
    /// This host's wall clock at the middle of the read's round trip, in seconds since the Unix
    /// epoch.
    public var hostS: Double
    /// The device's clock as read, in seconds since the Unix epoch.
    public var deviceS: Double
    /// The read's round trip, in milliseconds.
    public var roundTripMs: Double
    /// This host's monotonic clock at the read, in milliseconds.
    public var monotonicMs: Double
    /// The device's clock less this host's, in seconds.
    public var offsetS: Double

    public init(hostS: Double, deviceS: Double, roundTripMs: Double, monotonicMs: Double, offsetS: Double) {
        self.hostS = hostS
        self.deviceS = deviceS
        self.roundTripMs = roundTripMs
        self.monotonicMs = monotonicMs
        self.offsetS = offsetS
    }
}

/// The readings of one measurement of a device's clock against this host's, and what they show, as
/// the shimmer-host-core library keeps them through its C ABI (the header's "The clock drift"). No
/// I/O and no timers of its own: the host reads the device's clock every so often and gives each
/// reading to `add`, with its own wall clock at the middle of the read's round trip and its
/// monotonic clock. The fit (`ppm`) is the least-squares slope of (device less host) against the
/// host's time. Two things would spoil it, and `add` says which a reading showed: this host's wall
/// clock being set, which starts the series again from that reading, and the device's clock
/// stepping, which is counted with the reading kept. A host that writes the device's clock calls
/// `rebaseline`.
///
/// Not thread-safe: one thread (or one actor) at a time.
public final class ClockDriftMonitor {
    private let m: OpaquePointer

    /// A monitor with the core's thresholds: an offset that jumps by more than 1 s is the device's
    /// clock stepping, and this host's wall and monotonic clocks disagreeing by more than 0.5 s is
    /// its clock being set.
    public init() {
        guard let m = shimmer_host_core_clock_drift_new() else {
            preconditionFailure("the shimmer-host-core library could not make a clock-drift monitor")
        }
        self.m = m
    }

    /// A monitor with the host's own thresholds, both in seconds.
    public init(deviceStepS: Double, hostStepS: Double) {
        guard let m = shimmer_host_core_clock_drift_new_with_thresholds(deviceStepS, hostStepS) else {
            preconditionFailure("the shimmer-host-core library could not make a clock-drift monitor")
        }
        self.m = m
    }

    deinit {
        shimmer_host_core_clock_drift_free(m)
    }

    /// Adds a reading: this host's wall clock at the middle of the read's round trip and the
    /// device's clock, both in seconds since the Unix epoch; the round trip in milliseconds; and
    /// this host's monotonic clock in milliseconds. Returns what the reading showed.
    @discardableResult
    public func add(
        hostS: Double, deviceS: Double, roundTripMs: Double, monotonicMs: Double
    ) throws -> ClockDriftEvent {
        let code = shimmer_host_core_clock_drift_add(m, hostS, deviceS, roundTripMs, monotonicMs)
        try check(code)
        guard let kind = ClockDriftEventKind(rawValue: code) else {
            throw ShimmerLibraryError.unknownEvent(code)
        }
        return ClockDriftEvent(kind: kind, stepS: shimmer_host_core_clock_drift_last_step_s(m))
    }

    /// Drops the readings and keeps the step counts. For when the device's clock is written: the
    /// write moves the offset, so the fit must not run across it.
    public func rebaseline() throws {
        try check(shimmer_host_core_clock_drift_rebaseline(m))
    }

    /// Drops the readings and both step counts: a new measurement.
    public func reset() throws {
        try check(shimmer_host_core_clock_drift_reset(m))
    }

    /// The drift in ppm, positive for a device that runs fast; nil until the series has two
    /// readings at different times.
    public var ppm: Double? {
        let fit = shimmer_host_core_clock_drift_ppm(m)
        return fit.isNaN ? nil : fit
    }

    /// How long the series under way spans, in minutes; 0 with fewer than two readings.
    public var elapsedMinutes: Double {
        shimmer_host_core_clock_drift_elapsed_minutes(m)
    }

    /// How many times the device's clock stepped, over the whole measurement.
    public var deviceSteps: Int {
        Int(shimmer_host_core_clock_drift_device_steps(m))
    }

    /// How many times this host's clock was set, over the whole measurement.
    public var hostSteps: Int {
        Int(shimmer_host_core_clock_drift_host_steps(m))
    }

    /// The readings of the series under way, oldest first.
    public var readings: [ClockDriftReading] {
        var out: [ClockDriftReading] = []
        var count: UInt32 = 0
        for i in 0..<shimmer_host_core_clock_drift_reading_count(m) {
            let v = doubles(shimmer_host_core_clock_drift_reading(m, i, &count), count)
            // The C ABI gives 5 values, and none past the last reading.
            guard v.count >= 5 else { break }
            out.append(
                ClockDriftReading(hostS: v[0], deviceS: v[1], roundTripMs: v[2], monotonicMs: v[3], offsetS: v[4]))
        }
        return out
    }

    /// The series under way as the rows of a CSV file, without line endings. `metadata` comes
    /// first, a `# name: value` row each in its order, so that a saved file says what it came
    /// from; a value's line breaks become one space. Then the names
    /// (`host_iso,host_unix_s,device_unix_s,offset_s,rtt_ms,perf_monotonic_s`), then a row per
    /// reading.
    public func csvRows(metadata: [(name: String, value: String)] = []) -> [String] {
        var rows: [String] = []
        for item in metadata {
            let row = withoutNul(item.name).withCString { name in
                withoutNul(item.value).withCString {
                    string(shimmer_host_core_clock_drift_csv_metadata_row(m, name, $0))
                }
            }
            if let row {
                rows.append(row)
            }
        }
        var index: UInt32 = 0
        while let row = string(shimmer_host_core_clock_drift_csv_row(m, index)) {
            rows.append(row)
            index += 1
        }
        return rows
    }
}

/// A name or a value as the core takes it: no NUL, which would end it early.
private func withoutNul(_ value: String) -> String {
    value.replacingOccurrences(of: "\0", with: " ")
}
