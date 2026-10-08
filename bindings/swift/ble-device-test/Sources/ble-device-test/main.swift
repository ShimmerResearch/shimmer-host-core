// ble-device-test: the library against a real Shimmer3 or Shimmer3R over CoreBluetooth, on a Mac.
// The Swift counterpart of tools/ble-device-test (Rust, Windows) and the Python binding's
// examples/stream_ble.py: it connects by name, then streams, or runs the firmware's data-rate test,
// through LogAndStreamSession, and reports what arrived.
//
//   swift run ble-device-test <name prefix> [seconds] [--rate-test]
//
// Run it from Terminal: macOS asks once whether Terminal may use Bluetooth.
import Foundation
import ShimmerLogAndStream

let arguments = Array(CommandLine.arguments.dropFirst())
let rateTest = arguments.contains("--rate-test")
let plain = arguments.filter { !$0.hasPrefix("--") }
guard let namePrefix = plain.first else {
    print("usage: ble-device-test <name prefix, e.g. Shimmer3R-2F31> [seconds] [--rate-test]")
    exit(2)
}
let seconds = plain.dropFirst().compactMap { Int($0) }.first ?? (rateTest ? 5 : 10)

func fail(_ why: String) -> Never {
    print("failed: \(why)")
    exit(1)
}

/// Waits up to `timeout` seconds for `condition`.
func wait(_ timeout: TimeInterval, _ condition: () -> Bool) -> Bool {
    let deadline = Date().addingTimeInterval(timeout)
    while !condition() {
        if Date() > deadline {
            return false
        }
        Thread.sleep(forTimeInterval: 0.02)
    }
    return true
}

/// What the session reported, from its event queue.
final class Report {
    private let lock = NSLock()
    private var initialisedText: String?
    private var problem: String?
    private var rateResult: (DataRate, String)?
    private var samples: [[Double]] = []

    func record(_ event: Event) {
        lock.lock()
        defer { lock.unlock() }
        switch event {
        case .initialised(let text):
            initialisedText = text
        case .sample(let values, _):
            samples.append(values)
        case .error(let text):
            problem = "error: \(text)"
        case .linkLost(let text):
            problem = "link lost: \(text)"
        case .dataRateProgress(let rate):
            print("  so far: \(rate)")
        case .dataRateResult(let rate, let message):
            rateResult = (rate, message)
        case .stateChanged, .discarded:
            break
        }
    }

    var initialised: String? { lock.lock(); defer { lock.unlock() }; return initialisedText }
    var failure: String? { lock.lock(); defer { lock.unlock() }; return problem }
    var result: (DataRate, String)? { lock.lock(); defer { lock.unlock() }; return rateResult }
    var allSamples: [[Double]] { lock.lock(); defer { lock.unlock() }; return samples }
}

let link = CoreBluetoothLink()
let started = Date()
print("scan: looking for \(namePrefix)*")
let name: String
do {
    name = try link.open(namePrefix: namePrefix)
} catch {
    fail("\(error)")
}
print("link: \(name) connected in \(Int(Date().timeIntervalSince(started) * 1000)) ms, MTU \(link.mtu), notifications")

let report = Report()
let session = LogAndStreamSession(transport: link, onEvent: { report.record($0) })
link.attach(session)
session.connect()
guard wait(30, { report.initialised != nil || report.failure != nil }), let device = report.initialised else {
    fail(report.failure ?? "no handshake within 30 s")
}
print("device: \(device)")

if rateTest {
    session.startDataRateTest(durationMs: UInt32(seconds * 1000))
    guard wait(TimeInterval(seconds) + 15, { report.result != nil || report.failure != nil }),
          let result = report.result else {
        fail(report.failure ?? "no data-rate result")
    }
    let (rate, message) = result
    print("result: \(message)")
    if !rate.complete {
        fail("the test did not complete")
    }
} else {
    session.startStreaming()
    _ = wait(10) { session.state == .streaming }
    Thread.sleep(forTimeInterval: TimeInterval(seconds))
    session.stopStreaming()
    _ = wait(10) { session.state == .ready }
    if let failure = report.failure {
        fail(failure)
    }
    // Samples missing by the device's own timestamp, a 24-bit count of 1/32768 s.
    let samples = report.allSamples
    let timestamp = session.channels.firstIndex { $0.name == "Timestamp" && $0.format == .raw }
    let perPacket = (32768 / session.samplingRate).rounded()
    var missing = 0
    if let ts = timestamp, perPacket > 0 {
        for (previous, sample) in zip(samples, samples.dropFirst()) {
            let step = Double((Int64(sample[ts]) - Int64(previous[ts])) & 0xFFFFFF)
            if step > perPacket {
                missing += Int(step / perPacket) - 1
            }
        }
    }
    print("result: \(samples.count) samples in about \(seconds) s at \(session.samplingRate) Hz; \(missing) missing by device timestamp")
    if samples.isEmpty {
        fail("no samples")
    }
}
session.close()
link.close()
