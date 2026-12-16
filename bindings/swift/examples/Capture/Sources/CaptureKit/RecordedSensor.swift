// The recorded sensor every Capture app offers (bindings/CAPTURE.md): a Shimmer3R that answers from
// the conformance traces, for trying the app with nothing on the desk. It is the package's
// `RecordedSensor`, the core's (C ABI 25, bindings/HOST.md): what it answers, and how, is the
// library's, the same in every binding. This is CaptureKit's `Link` over it, a new link to the same
// device at each open, and its update channel as the BLE link's protocol has it.
//
// It is not a simulation: it answers what was recorded, each write as the first trace that recorded
// it answered it, in turn, the last answer again after that. What a replay cannot give, the device
// keeps: a configuration written reads back as written, its clock runs from when the handshake set
// it, the red LED shows in its status, and each connection starts with no link checksum.

import Foundation
import ShimmerHostCore
import ShimmerIf820
import ShimmerHostCoreBLE

public final class RecordedSensor: Link, @unchecked Sendable {
    /// The traces the spec names, in order, the first that recorded a write answering it. The factory
    /// test's are one suite each; the LED operating states are answered by the first, the LEDs'.
    /// First, the event markers and audio view's, whose handshake is the recorded Shimmer3R's with
    /// its firmware version set to v1.01.026, the first that records the event markers and audio: so
    /// the recorded sensor answers as v1.01.026. Then the handshake set to v1.01.022, the first the
    /// module's update is offered on, and the unit as it was recorded.
    ///
    /// The view's trace holds the configuration read twice, as the handshake read it and as it read
    /// back after the view's write, so every configuration read after the handshake's is answered
    /// with bytes 232 and 233 as the view writes them (0x25 and 0x01).
    ///
    /// After the SD card's, the same card with the files the firmware writes beside a data file
    /// (`sd_card_companions`): the companion folders of its session listed, and a second session
    /// downloaded with its event files, WAVs and fingerprint files, then deleted.
    public static let traces = [
        "events_and_audio_view",
        "if820_shimmer3r_v1_01_022", "shimmer3r_session", "status_read_on_demand_while_ready", "config_sampling_rate_written", "data_rate_test",
        "factory_test_leds", "factory_test_chips_pass", "factory_test_everything_fail", "clock_read_and_set",
        "bt_version_read", "red_led_toggled", "logging_started", "logging_stopped", "sd_log_config_updated",
        "calibration_written", "sd_card_browsed", "sd_card_companions", "names_view",
    ]

    /// The recorded sensor every Capture app offers (bindings/CAPTURE.md).
    public static func standard() throws -> RecordedSensor {
        let texts = try traces.map { name -> String in
            guard let url = Bundle.module.url(forResource: name, withExtension: "trace", subdirectory: "Traces") else {
                throw LinkError("the recorded sensor's trace \(name) is missing from the app")
            }
            return try String(contentsOf: url, encoding: .utf8)
        }
        return RecordedSensor(traces: texts)
    }

    /// The device it answers as, the package's: it lasts across this link's connections, and its
    /// test hooks (hold, fail next, push, drop) and update options are its.
    public let device: ShimmerHostCore.RecordedSensor

    private let lock = NSLock()
    /// The connection open, or the last one.
    private var link: TraceSensor?

    /// `traces` are the text of each trace, the first taking precedence where two record a write.
    /// Each must be a trace: these are the app's own, which a test keeps equal to the conformance
    /// traces.
    public init(traces: [String]) {
        do {
            device = try ShimmerHostCore.RecordedSensor(traces: traces, name: Target.recorded.name)
        } catch {
            preconditionFailure("the recorded sensor's traces: \(error)")
        }
    }

    public var summary: String { "Recorded" }

    /// Every write the host made, in order, on every connection.
    public var writes: [Data] { device.writes }

    public func open(onBytes: @escaping @Sendable (Data) -> Void, onLost: @escaping @Sendable (String) -> Void) async throws {
        let link = device.link()
        lock.withLock { self.link = link }
        try await link.open(onBytes: onBytes, onLost: onLost)
    }

    public func write(_ data: Data) {
        let link = lock.withLock { self.link }
        link?.write(data)
    }

    public func close() async {
        let link = lock.withLock { self.link }
        await link?.close()
    }

    /// A Bluetooth module update channel answering as a healthy IF820 would (bindings/CAPTURE.md):
    /// any image taken, checked against VERIFY's CRC-32, and after a good VERIFY the module
    /// restarts, which drops the link.
    public func moduleUpdate() -> ModuleUpdateChannel? {
        RecordedModuleUpdate(device.moduleUpdate())
    }

    /// The link drops, as a device going out of range would.
    public func drop(_ reason: String = "the link dropped") {
        device.drop(reason)
    }
}

/// The package's recorded update channel, as the BLE link's `ModuleUpdateChannel`.
private final class RecordedModuleUpdate: ModuleUpdateChannel, @unchecked Sendable {
    private let channel: RecordedUpdateChannel

    init(_ channel: RecordedUpdateChannel) {
        self.channel = channel
    }

    func open(onStatus: @escaping @Sendable (UInt8) -> Void, onLost: @escaping @Sendable () -> Void) async throws
        -> UpdateService
    {
        let service = try await channel.open(onStatus: onStatus)
        return service == .secure ? .secure : .plain
    }

    func reconnect() async throws -> UpdateService {
        let service = try await channel.reconnect()
        return service == .secure ? .secure : .plain
    }

    func write(toData: Bool, _ bytes: Data) async throws {
        try await channel.write(toData: toData, bytes)
    }

    func drop() {
        channel.drop()
    }

    func close() async {
        await channel.close()
    }
}
