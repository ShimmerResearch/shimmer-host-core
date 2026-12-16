import CShimmerHostCore
import Foundation
import ShimmerHostCore

// The recorded sensor's Bluetooth module update channel (C ABI 25, bindings/HOST.md): an IF820's
// update, so it is this module's, while the recorded sensor is common.

extension RecordedSensor {
    /// A Bluetooth module update channel answering as a healthy IF820 would (bindings/CAPTURE.md):
    /// any image taken, checked against VERIFY's CRC-32, and after a good VERIFY the module restarts,
    /// which drops the link. `setUpdateOptions(_:)` makes it less healthy.
    public func moduleUpdate() -> RecordedUpdateChannel {
        RecordedUpdateChannel(sensor: self)
    }
}

extension TraceSensor {
    /// The Bluetooth module's update channel on the device (`RecordedSensor.moduleUpdate()`).
    public func moduleUpdate() -> RecordedUpdateChannel {
        sensor.moduleUpdate()
    }
}

/// The recorded sensor's Bluetooth module update channel: the core's module, on the sensor's
/// queue. Shaped as a BLE link's update channel (`ModuleUpdateChannel` in ShimmerHostCoreBLE),
/// which this module does not depend on.
public final class RecordedUpdateChannel: RecordedUpdateHandler, @unchecked Sendable {
    private let sensor: RecordedSensor
    // On the sensor's queue.
    private var onStatus: (@Sendable (UInt8) -> Void)?
    private var openings: [CheckedContinuation<If820Service, Error>] = []
    private var pending: [CheckedContinuation<Void, Error>] = []
    private var closed = false

    fileprivate init(sensor: RecordedSensor) {
        self.sensor = sensor
    }

    /// Opens the channel, its plain service; from then on `onStatus` gets each status byte, in order.
    public func open(onStatus: @escaping @Sendable (UInt8) -> Void) async throws -> If820Service {
        try await withCheckedThrowingContinuation { (c: CheckedContinuation<If820Service, Error>) in
            self.sensor.queue.async {
                self.onStatus = onStatus
                self.opening(c) { shimmer_host_core_recorded_update_open($0, monotonicMs()) }
            }
        }
    }

    /// Opens the channel again, as after a stall, its transfer kept.
    public func reconnect() async throws -> If820Service {
        try await withCheckedThrowingContinuation { (c: CheckedContinuation<If820Service, Error>) in
            self.sensor.queue.async {
                // A write the module never took (a stall) is abandoned: its completion must not go
                // to a later write.
                let stalled = RecordedSensorError("the update channel was opened again")
                for p in self.pending { p.resume(throwing: stalled) }
                self.pending = []
                self.opening(c) { shimmer_host_core_recorded_update_reconnect($0, monotonicMs()) }
            }
        }
    }

    /// Writes to the data characteristic, or else the control point; returns once the module has
    /// taken it.
    public func write(toData: Bool, _ bytes: Data) async throws {
        try await withCheckedThrowingContinuation { (c: CheckedContinuation<Void, Error>) in
            self.sensor.queue.async {
                self.pending.append(c)
                let code = withBytes(bytes) {
                    shimmer_host_core_recorded_update_write(self.sensor.s, toData ? 1 : 0, $0, $1, monotonicMs())
                }
                do {
                    try check(code)
                } catch {
                    self.pending.removeLast()
                    c.resume(throwing: error)
                    return
                }
                self.sensor.carryOut()
            }
        }
    }

    /// Drops the link, at the update's asking.
    public func drop() {
        sensor.drop("the link was dropped for the Bluetooth module's update")
    }

    /// Closes the channel: nothing from it is passed on afterwards, and what is still pending fails.
    public func close() async {
        sensor.onQueue { () -> Void in
            self.closed = true
            _ = shimmer_host_core_recorded_update_close(self.sensor.s)
            let error = RecordedSensorError("the update channel was closed")
            for c in self.openings { c.resume(throwing: error) }
            for c in self.pending { c.resume(throwing: error) }
            self.openings = []
            self.pending = []
        }
    }

    /// On the sensor's queue.
    private func opening(_ c: CheckedContinuation<If820Service, Error>, _ call: (OpaquePointer) -> Int32) {
        sensor.update = self
        openings.append(c)
        do {
            try check(call(sensor.s))
        } catch {
            openings.removeLast()
            c.resume(throwing: error)
            return
        }
        sensor.carryOut()
    }

    /// The channel opened, after its time. On the sensor's queue.
    package func opened() {
        if !openings.isEmpty { openings.removeFirst().resume(returning: .plain) }
    }

    /// The oldest write still pending was written. On the sensor's queue.
    package func written() {
        if !pending.isEmpty { pending.removeFirst().resume() }
    }

    /// A status from the module; none once the channel is closed. On the sensor's queue.
    package func status(_ status: UInt8) {
        if !closed { onStatus?(status) }
    }
}
