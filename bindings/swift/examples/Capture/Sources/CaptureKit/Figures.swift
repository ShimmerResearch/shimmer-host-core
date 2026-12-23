// How well one device's samples are arriving, counted as bindings/CAPTURE.md says (and as the Python
// app and the Java capture app count them), so that the apps compare.

import Foundation
import ShimmerHostCore
import ShimmerIf820
import ShimmerLogAndStream

/// A device's reception over the window since the last one ended: a point of the Reception chart.
public struct ReceptionPoint: Sendable {
    /// When the window ended, in seconds since the app started.
    public var at: Double
    public var samples: Int
    public var missing: Int
    public var seconds: Double
    public var worstDelayMs: Double

    public var rate: Double { seconds > 0 ? Double(samples) / seconds : 0 }
    public var reception: Double { percent(samples, missing) }
}

func percent(_ received: Int, _ missing: Int) -> Double {
    received + missing > 0 ? 100 * Double(received) / Double(received + missing) : .nan
}

/// Missing: a step of more than one sampling period between consecutive device timestamps counts
/// the samples that should have filled it. Delay: each sample's arrival minus its device time, less
/// the least such difference so far; it grows when the link falls behind and data queues up.
struct ReceptionStats {
    private(set) var samples = 0
    private(set) var missing = 0
    private var periodMs = Double.nan
    private var lastDeviceMs = Double.nan
    private var minOffset = Double.nan
    private var lastOffset = Double.nan
    private(set) var worstDelayMs = Double.nan
    private(set) var lastReceived: Double?
    private var window = (samples: 0, missing: 0, worstDelayMs: Double.nan, start: 0.0)

    init(samplingRateHz: Double = .nan, now: Double = 0) {
        periodMs = samplingRateHz > 0 ? 1000 / samplingRateHz : .nan
        window.start = now
    }

    var delayMs: Double { lastOffset - minOffset }
    var reception: Double { percent(samples, missing) }

    mutating func sample(deviceMs: Double, arrivalMs: Double, now: Double) {
        samples += 1
        window.samples += 1
        lastReceived = now
        guard !deviceMs.isNaN else { return }
        if !lastDeviceMs.isNaN && !periodMs.isNaN {
            let gap = Int(((deviceMs - lastDeviceMs) / periodMs).rounded()) - 1
            if gap > 0 {
                missing += gap
                window.missing += gap
            }
        }
        lastDeviceMs = deviceMs
        guard !arrivalMs.isNaN else { return }
        let offset = arrivalMs - deviceMs
        if minOffset.isNaN || offset < minOffset { minOffset = offset }
        lastOffset = offset
        let delay = offset - minOffset
        worstDelayMs = worstDelayMs.isNaN ? delay : max(worstDelayMs, delay)
        window.worstDelayMs = window.worstDelayMs.isNaN ? delay : max(window.worstDelayMs, delay)
    }

    /// Ends the window: its figures, and a new one from `now`.
    mutating func endWindow(now: Double, at: Double) -> ReceptionPoint {
        let point = ReceptionPoint(
            at: at, samples: window.samples, missing: window.missing, seconds: now - window.start,
            worstDelayMs: window.worstDelayMs)
        window = (0, 0, .nan, now)
        return point
    }
}

/// One row of the device table, and what the chosen device shows besides.
public struct DeviceFigures: Sendable {
    public var name = ""
    public var link = ""
    public var state: State?
    public var rateHz = Double.nan
    public var rxPerSecond = 0.0
    public var samples = 0
    public var missing = 0
    public var reception = Double.nan
    public var prr = Double.nan
    public var delayMs = Double.nan
    public var worstDelayMs = Double.nan
    /// Since the last sample; nil before any.
    public var sinceLastMs: Double?
    public var stalled = false
    public var battery = Double.nan
    public var linkLost = 0
    public var errors = 0
    public var lastError: String?
    /// The last data-rate test: figures, then the result's message.
    public var dataRate: String?
    public var dataRateMessage: String?
    public var dataRateSteadyKiBs: Double?
    /// The last factory test, and when it ended.
    public var factoryTest: FactoryTestResult?
    public var factoryTestAt: Date?
    /// The device's Bluetooth MAC address, from its configuration.
    public var macAddress: String?
    /// The Bluetooth module's own version text, once read.
    public var bluetoothModule: String?
    /// The module as the app shows it (`bluetoothModuleShown`): the library's label for that text;
    /// nil until it is read.
    public var bluetoothModuleLabel: String?
    /// The device's clock, as last read.
    public var clock: ClockReading?
    /// The clock drift measured, and whether it is being measured.
    public var drift: ClockDrift?
    public var measuringDrift = false
    public var hardware: String?
    public var batteryDetail: Battery?
    public var status: DeviceStatus?
    public var statusText: String?
    /// Whether the firmware has the event markers, and whether it records audio, as the probes at
    /// READY found: nil until asked.
    public var eventChannel: Bool?
    public var audio: Bool?
    /// Whether the event markers are on, by the last on or off the device acknowledged.
    public var eventMarkersOn = false
    public var configurationResult: String?
    /// Configuration writes ended (the sampling rate, the ExG registers, the configuration), for a
    /// window to take the configuration afresh after each.
    public var configurationWrites = 0
    /// Whether the last configuration write wrote every change.
    public var configurationComplete: Bool?
    public var recording: URL?
    public var recordedRows = 0
    public var connecting = false
    public var ended = false
    /// The Bluetooth module's update: whether it runs, its progress, what it says, and its last result.
    public var updatingModule = false
    public var moduleSent = 0
    public var moduleTotal = 0
    public var moduleStatus: String?
    public var moduleResult: ModuleUpdateResult?

    public var connected: Bool { state != nil && state != .disconnected && state != .failed && !ended }
    public var streaming: Bool { state == .streaming }
    public var ready: Bool { state == .ready }
    public var factoryTesting: Bool { state == .factoryTesting }
}

/// The factory test's suites, as the firmware numbers them.
public let factoryTestSuites = ["Everything", "LEDs only", "Chips only", "LED operating states"]

/// A factory test's result in a few words: the suite, then PASS, FAIL and its mask, or how it ended.
public func factoryTestSummary(_ r: FactoryTestResult) -> String {
    let suite = r.suite < factoryTestSuites.count ? factoryTestSuites[r.suite] : "Suite \(r.suite)"
    switch r.outcome {
    case .complete:
        switch r.verdict {
        case .pass: return "\(suite): PASS"
        case .fail: return "\(suite): FAIL (0x\(String(r.failureMask, radix: 16, uppercase: true)))"
        case .none: return "\(suite): done, no verdict: the LEDs are checked by eye"
        }
    case .refused: return "\(suite): refused, the sensor is streaming or logging"
    case .unanswered: return "\(suite): not answered"
    case .incomplete: return "\(suite): the report did not finish"
    case .linkLost: return "\(suite): the link was lost"
    }
}

/// A state as the library names it: `factoryTesting` is FACTORY_TESTING.
public func stateName(_ state: State) -> String {
    "\(state)".replacingOccurrences(of: "([a-z])([A-Z])", with: "$1_$2", options: .regularExpression).uppercased()
}

public func formatted(_ value: Double, _ decimals: Int) -> String {
    value.isNaN ? "-" : String(format: "%.\(decimals)f", value)
}
