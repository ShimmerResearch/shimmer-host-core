// C ABI 50 through the Swift binding: the clock-drift monitor. The fit, this host's clock being
// set and the device's clock stepping, a new baseline and a reset, the readings, and their CSV
// rows. A monitor is freed when it is released, so there is no closed monitor to call.

import Foundation
import ShimmerHostCore
import Testing

/// 2025-06-15T15:06:40Z.
private let driftT0 = 1_750_000_000.0
private let csvNames = "host_iso,host_unix_s,device_unix_s,offset_s,rtt_ms,perf_monotonic_s"

/// `n` readings every `everyS` seconds from `driftT0`, of a device whose clock runs `ppm` fast.
private func feed(_ drift: ClockDriftMonitor, _ n: Int, ppm: Double, everyS: Double = 300) throws {
    for i in 0..<n {
        let since = Double(i) * everyS
        try drift.add(
            hostS: driftT0 + since, deviceS: driftT0 + since + ppm / 1e6 * since, roundTripMs: 40,
            monotonicMs: since * 1000)
    }
}

@Suite struct Abi50Tests {
    @Test func theBindingIsAtAbi50AndItsCodesAreTheHeaders() throws {
        #expect(libraryAbiVersion() == 53)
        let text = try String(
            contentsOf: repository.appendingPathComponent("include/shimmer_host_core.h"), encoding: .utf8)
        var defined: [String: Int32] = [:]
        for line in text.split(whereSeparator: \.isNewline) where line.hasPrefix("#define ") {
            let fields = line.split(separator: " ")
            if fields.count >= 3, let value = Int32(fields[2]) {
                defined[String(fields[1])] = value
            }
        }
        #expect(defined["SHIMMER_HOST_CORE_ABI_VERSION"] == 53)
        let codes = defined.filter { $0.key.hasPrefix("SHIMMER_CLOCK_DRIFT_") }
        #expect(codes == [
            "SHIMMER_CLOCK_DRIFT_READING": ClockDriftEventKind.reading.rawValue,
            "SHIMMER_CLOCK_DRIFT_HOST_STEP": ClockDriftEventKind.hostStep.rawValue,
            "SHIMMER_CLOCK_DRIFT_DEVICE_STEP": ClockDriftEventKind.deviceStep.rawValue,
        ])
        #expect(ClockDriftEventKind.allCases.count == codes.count)
    }

    @Test func theFitRecoversTheRateADeviceDriftsAt() throws {
        let drift = ClockDriftMonitor()
        #expect(drift.ppm == nil)
        #expect(drift.elapsedMinutes == 0)
        try feed(drift, 1, ppm: 100)
        #expect(drift.ppm == nil)
        try drift.reset()
        try feed(drift, 12, ppm: 49.4)
        let ppm = try #require(drift.ppm)
        #expect(abs(ppm - 49.4) <= 0.0005, "\(ppm) ppm")
        #expect(drift.deviceSteps == 0)
        #expect(drift.hostSteps == 0)
        #expect(abs(drift.elapsedMinutes - 55) <= 55e-6, "\(drift.elapsedMinutes) minutes")
    }

    @Test func aWallClockJumpIsThisHostsAndStartsTheSeriesAgain() throws {
        let drift = ClockDriftMonitor()
        try feed(drift, 5, ppm: 1000)
        let last = try #require(drift.readings.last)
        // This host's clock is set back 1.4 s while its monotonic clock runs the usual 300 s.
        let event = try drift.add(
            hostS: last.hostS + 300 - 1.4, deviceS: last.deviceS + 300, roundTripMs: 40,
            monotonicMs: last.monotonicMs + 300_000)
        #expect(event.kind == .hostStep)
        #expect(abs(event.stepS + 1.4) <= 1e-6, "\(event.stepS) s")
        #expect(drift.hostSteps == 1)
        #expect(drift.deviceSteps == 0)
        #expect(drift.readings.count == 1)
        #expect(drift.ppm == nil)
    }

    @Test func aDeviceClockStepIsCountedAndStaysInTheSeries() throws {
        let drift = ClockDriftMonitor()
        try feed(drift, 3, ppm: 0)
        var last = try #require(drift.readings.last)
        var event = try drift.add(
            hostS: last.hostS + 300, deviceS: last.deviceS + 300 + 2.5, roundTripMs: 40,
            monotonicMs: last.monotonicMs + 300_000)
        #expect(event.kind == .deviceStep)
        #expect(abs(event.stepS - 2.5) <= 1e-6, "\(event.stepS) s")
        #expect(drift.deviceSteps == 1)
        #expect(drift.hostSteps == 0)
        #expect(drift.readings.count == 4)
        // A plain reading after it: no step.
        last = try #require(drift.readings.last)
        event = try drift.add(
            hostS: last.hostS + 300, deviceS: last.deviceS + 300, roundTripMs: 40,
            monotonicMs: last.monotonicMs + 300_000)
        #expect(event == ClockDriftEvent(kind: .reading, stepS: 0))
    }

    @Test func aNewBaselineKeepsTheStepCountsAndAResetClearsThem() throws {
        let drift = ClockDriftMonitor()
        try feed(drift, 3, ppm: 0)
        let last = try #require(drift.readings.last)
        try drift.add(
            hostS: last.hostS + 300, deviceS: last.deviceS + 302.5, roundTripMs: 40,
            monotonicMs: last.monotonicMs + 300_000)
        try drift.rebaseline()
        #expect(drift.readings.isEmpty)
        #expect(drift.deviceSteps == 1)
        // The first reading after it is never a step, though the offset has moved.
        let event = try drift.add(
            hostS: driftT0 + 5000, deviceS: driftT0 + 9000, roundTripMs: 40, monotonicMs: 5_000_000)
        #expect(event.kind == .reading)
        try drift.reset()
        #expect(drift.readings.isEmpty)
        #expect(drift.deviceSteps == 0)
        #expect(drift.hostSteps == 0)
    }

    @Test func aHostsOwnThresholds() throws {
        // One threshold alone, which other bindings refuse, cannot be written here: the
        // initializer takes both.
        let own = ClockDriftMonitor(deviceStepS: 0.25, hostStepS: 0.125)
        try own.add(hostS: 1024, deviceS: 1024, roundTripMs: 40, monotonicMs: 0)
        // Half a second on the device's clock, which the library's own threshold lets through.
        #expect(try own.add(hostS: 1088, deviceS: 1088.5, roundTripMs: 40, monotonicMs: 64_000).kind == .deviceStep)
        #expect(try own.add(hostS: 1152.25, deviceS: 1152.5, roundTripMs: 40, monotonicMs: 128_000).kind == .hostStep)
        let usual = ClockDriftMonitor()
        try usual.add(hostS: 1024, deviceS: 1024, roundTripMs: 40, monotonicMs: 0)
        #expect(try usual.add(hostS: 1088, deviceS: 1088.5, roundTripMs: 40, monotonicMs: 64_000).kind == .reading)
    }

    @Test func theReadingsAndTheirCsvRows() throws {
        let drift = ClockDriftMonitor()
        #expect(drift.csvRows() == [csvNames])
        try feed(drift, 2, ppm: 100)
        let readings = drift.readings
        #expect(readings.count == 2)
        #expect(
            readings.first
                == ClockDriftReading(hostS: driftT0, deviceS: driftT0, roundTripMs: 40, monotonicMs: 0, offsetS: 0))
        let second = try #require(readings.last)
        #expect(second.hostS == driftT0 + 300)
        #expect(second.roundTripMs == 40)
        #expect(second.monotonicMs == 300_000)
        #expect(abs(second.offsetS - 0.03) <= 1e-6, "\(second.offsetS) s")
        #expect(drift.csvRows() == [
            csvNames,
            "2025-06-15T15:06:40.000Z,1750000000.000,1750000000.00000,0.000,40,0.000",
            "2025-06-15T15:11:40.000Z,1750000300.000,1750000300.03000,0.030,40,300.000",
        ])
        let rows = drift.csvRows(metadata: [
            ("device", "Shimmer3R 95BC"), ("transport", "ble"), ("ppm_fit", "\(42.1)"),
            ("note", "  line1\r\nline2  "),
        ])
        #expect(Array(rows.prefix(5)) == [
            "# device: Shimmer3R 95BC", "# transport: ble", "# ppm_fit: 42.1", "# note: line1 line2", csvNames,
        ])
        #expect(rows.count == 7)
    }
}
