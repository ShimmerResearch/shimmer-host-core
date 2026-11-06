// The checks on a stream, as hil/checks.py makes them for the Python binding: loss and rate by the
// unit's own timestamps, so that a loss is a gap in its sequence rather than the host's scheduling;
// silence on the link; the accel of a unit lying still; and, for stream.rollover, the library's
// unwrap of the 3-byte counter.

import Foundation

public let ticksHz = 32768.0
public let timestampModulus = Double(1 << 24)
public let gravityMs2 = 9.81

/// What a stream delivered: every sample's device timestamp (raw ticks), when each arrived
/// (monotonic seconds), the calibrated accel, where the configuration has one, and the library's
/// calibrated timestamp (ms). Not `Stream`, which is Foundation's.
public struct SampleStream {
    public var rateHz: Double
    public var ticks: [Double] = []
    public var arrived: [Double] = []
    public var accel: [(Double, Double, Double)] = []
    public var calibratedMs: [Double] = []

    public init(rateHz: Double) {
        self.rateHz = rateHz
    }
}

/// The rate a unit samples at: on a Shimmer3R an odd divider samples one tick early, every
/// 2 x floor(divider / 2) ticks (DEV-1238).
public func effectiveRateHz(_ platform: String, _ rateHz: Double) -> Double {
    let divider = (ticksHz / rateHz).rounded(.toNearestOrEven)
    if platform == "shimmer3r" && Int(divider) % 2 == 1 {
        return ticksHz / (2 * (divider / 2).rounded(.down))
    }
    return ticksHz / divider
}

public struct Figures {
    public var samples: Int
    public var missing: Int
    public var repeated: Int
    public var expectedHz: Double
    public var measuredHz: Double
    public var longestSilenceS: Double
    public var accelMs2: Double?

    public var lossPercent: Double {
        let total = samples + missing
        return total > 0 ? 100 * Double(missing) / Double(total) : 0
    }

    public var summary: String {
        let accel = accelMs2.map { String(format: ", accel %.2f m/s^2", $0) } ?? ""
        return String(
            format: "%d samples, %d missing (%.2f %%), %.3f Hz measured against %.3f, longest silence %.0f ms",
            samples, missing, lossPercent, measuredHz, expectedHz, longestSilenceS * 1000) + accel
    }
}

/// The step between two raw timestamps, the 3-byte counter's wrap taken into account.
public func step(_ a: Double, _ b: Double) -> Double {
    let d = (b - a).truncatingRemainder(dividingBy: timestampModulus)
    return d < 0 ? d + timestampModulus : d
}

func median(_ values: [Double]) -> Double {
    let sorted = values.sorted()
    let mid = sorted.count / 2
    return sorted.count % 2 == 1 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2
}

public func figures(_ stream: SampleStream, _ platform: String) -> Figures {
    let expected = effectiveRateHz(platform, stream.rateHz)
    let period = ticksHz / expected
    let steps = zip(stream.ticks, stream.ticks.dropFirst()).map { step($0, $1) }
    let missing = steps.filter { $0 > 1.5 * period }
        .reduce(0) { $0 + Int(($1 / period).rounded(.toNearestOrEven)) - 1 }
    let repeated = steps.filter { $0 == 0 }.count
    let measured = steps.isEmpty ? 0 : ticksHz / median(steps)
    let gaps = zip(stream.arrived, stream.arrived.dropFirst()).map { $1 - $0 }
    let accel = stream.accel.isEmpty
        ? nil
        : stream.accel.map { ($0.0 * $0.0 + $0.1 * $0.1 + $0.2 * $0.2).squareRoot() }.reduce(0, +)
            / Double(stream.accel.count)
    return Figures(
        samples: stream.ticks.count, missing: missing, repeated: repeated, expectedHz: expected,
        measuredHz: measured, longestSilenceS: gaps.max() ?? 0, accelMs2: accel)
}

/// What the figures fail, in words; empty if nothing.
public func failures(
    _ f: Figures, maxLossPercent: Double = 1, rateTolerance: Double = 0.01, maxSilenceS: Double = 1,
    accelToleranceMs2: Double? = 1
) -> [String] {
    if f.samples < 2 {
        return ["only \(f.samples) sample(s) arrived"]
    }
    var out: [String] = []
    if f.lossPercent > maxLossPercent {
        out.append(String(format: "%d samples missing (%.2f %%, over %g %%)", f.missing, f.lossPercent, maxLossPercent))
    }
    if f.repeated > 0 {
        out.append("a timestamp repeated \(f.repeated) time(s)")
    }
    if abs(f.measuredHz - f.expectedHz) > rateTolerance * f.expectedHz {
        out.append(String(format: "the rate is %.3f Hz, not %.3f", f.measuredHz, f.expectedHz))
    }
    if f.longestSilenceS > maxSilenceS {
        out.append(String(format: "the stream went silent for %.1f s", f.longestSilenceS))
    }
    if let tolerance = accelToleranceMs2, let accel = f.accelMs2, abs(accel - gravityMs2) > tolerance {
        out.append(String(format: "accel at rest is %.2f m/s^2, more than %g from 9.81", accel, tolerance))
    }
    return out
}

/// How many times the unit's 3-byte counter wrapped: every 2^24 ticks, 512 s.
public func wraps(_ ticks: [Double]) -> Int {
    zip(ticks, ticks.dropFirst()).filter { $1 < $0 }.count
}

/// Where the library's calibrated timestamps do not step as the raw ticks do: its unwrap of the
/// 3-byte counter (DEV-1023). Empty if they agree throughout. The ticks step the shorter way round,
/// so a packet a few ticks early steps back, as the unwrap takes it. A tick of 0 is a record the
/// firmware never stamped: the unwrap holds it at the last time, so the steps into and out of it
/// are not compared.
public func timelineFaults(_ stream: SampleStream, maxErrorMs: Double = 1) -> [String] {
    var out: [String] = []
    let half = timestampModulus / 2
    let count = min(stream.ticks.count, stream.calibratedMs.count)
    if count >= 2 {
        for i in 1..<count {
            let ta = stream.ticks[i - 1], tb = stream.ticks[i]
            if ta == 0 || tb == 0 {
                continue
            }
            let d = step(ta, tb)
            let expected = (d > half ? d - timestampModulus : d) * 1000 / ticksHz
            let stepped = stream.calibratedMs[i] - stream.calibratedMs[i - 1]
            if abs(stepped - expected) > maxErrorMs {
                out.append(
                    String(
                        format: "sample %d: the timeline stepped %.3f ms where the ticks stepped %.3f ms", i, stepped,
                        expected))
            }
        }
    }
    if out.count > 3 {
        out = Array(out.prefix(3)) + ["and \(out.count - 3) more"]
    }
    return out
}
