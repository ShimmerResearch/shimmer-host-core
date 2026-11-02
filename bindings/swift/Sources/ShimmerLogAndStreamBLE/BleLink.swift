// A Shimmer3 or Shimmer3R over Bluetooth LE, through CoreBluetooth: the link a host needs to drive
// the protocol over BLE, as the Python binding's BleLink is over bleak.
//
// Each device's Bluetooth module has its own serial service, found among the services the device
// offers rather than from its name: the Shimmer3R's IF820 offers Infineon's CYSPP, and the
// Shimmer3's RN4678 Microchip's transparent UART. Both carry the LogAndStream bytes as Bluetooth
// Classic does. Data arrives as notifications, and goes out as writes without response, each no
// longer than the link carries.

import CoreBluetooth
import Foundation

/// A Bluetooth module's serial service: where data comes in and goes out.
public struct GattProfile: Equatable, Sendable {
    public var name: String
    public var service: String
    /// Device to host, as notifications.
    public var notify: String
    /// Host to device, written without response.
    public var write: String
    /// Flow control the host subscribes to, where the module has it.
    public var flow: String?

    /// Shimmer3R: CYSPP's Unacknowledged Data characteristic (CA102) carries both directions. Its RX
    /// flow characteristic (CA103) is subscribed to as well: that tells the module the host honours
    /// its flow control.
    public static let shimmer3R = GattProfile(
        name: "IF820 CYSPP", service: "65333333-A115-11E2-9E9A-0800200CA100",
        notify: "65333333-A115-11E2-9E9A-0800200CA102", write: "65333333-A115-11E2-9E9A-0800200CA102",
        flow: "65333333-A115-11E2-9E9A-0800200CA103")

    /// Shimmer3 (RN4678): data comes on the transparent UART's TX characteristic and goes out on its
    /// RX one.
    public static let shimmer3 = GattProfile(
        name: "RN4678 transparent UART", service: "49535343-FE7D-4AE5-8FA9-9FAFD205E455",
        notify: "49535343-1E4D-4BD9-BA61-23C647249616", write: "49535343-8841-43F4-A8D4-ECBE34729BB3")

    public static let all = [shimmer3R, shimmer3]
}

public enum BleError: Error, Equatable, Sendable, CustomStringConvertible {
    /// Bluetooth is off, unsupported, or this process may not use it.
    case unavailable(String)
    /// A step did not finish in its time.
    case timedOut(String)
    case failed(String)
    /// The device offers neither serial service.
    case noSerialService

    public var description: String {
        switch self {
        case .unavailable(let why): "Bluetooth is not available: \(why)"
        case .timedOut(let what): "timed out waiting for \(what)"
        case .failed(let why): why
        case .noSerialService: "the device offers neither serial service"
        }
    }
}

/// A Shimmer over BLE: its serial service, subscribed to notifications. Open it once; for another
/// link, make another.
///
///     let link = BleLink()
///     try await link.open(name: "Shimmer3R-86F8", onBytes: { protocolQueue.async { ... } },
///                         onLost: { why in ... })
///     link.write(out.writes[0])        // one protocol write
///     await link.close()
///
/// `onBytes` and `onLost` are called on the link's own serial queue, in order.
public final class BleLink: NSObject, @unchecked Sendable {
    // Everything below is read and changed only on `queue`, where CoreBluetooth calls back.
    private let queue = DispatchQueue(label: "com.shimmerresearch.logandstream.ble")
    private var central: CBCentralManager?
    private var peripheral: CBPeripheral?
    private var notifyCharacteristic: CBCharacteristic?
    private var writeCharacteristic: CBCharacteristic?
    private var name = ""
    private var onBytes: (@Sendable (Data) -> Void)?
    private var onLost: (@Sendable (String) -> Void)?
    private var outbox: [Data] = []
    private var closing = false
    private var step: (id: Int, what: String, continuation: CheckedContinuation<Void, Error>)?
    private var steps = 0
    private var closed: CheckedContinuation<Void, Never>?
    private var _profile: GattProfile?
    private var _writeSize = 20
    private var _flowIndications = 0
    private var _advertisedName: String?

    // Read from the host, never from `onBytes` or `onLost`, which run on the link's queue.

    /// The serial service in use, once open.
    public var profile: GattProfile? { queue.sync { _profile } }
    /// What one write without response carries, once open: longer writes go in pieces.
    public var writeSize: Int { queue.sync { _writeSize } }
    /// Indications on CYSPP's RX flow characteristic.
    public var flowIndications: Int { queue.sync { _flowIndications } }
    /// The name the device was found by.
    public var advertisedName: String? { queue.sync { _advertisedName } }

    override public var description: String {
        queue.sync { _profile == nil ? "BLE" : "BLE, MTU \(_writeSize + 3)" }
    }

    /// Finds the device whose advertised name starts with `name` (a link this Mac or iPhone already
    /// holds to it counts too), connects, finds its serial service and subscribes to it. Throws
    /// `BleError` if a step does not finish in its time.
    public func open(
        name: String, scanSeconds: Double = 20,
        onBytes: @escaping @Sendable (Data) -> Void, onLost: @escaping @Sendable (String) -> Void
    ) async throws {
        // Long enough for a person to answer macOS's or iOS's question whether this app may use it.
        try await run("Bluetooth to be on", seconds: 60) {
            self.name = name
            self.onBytes = onBytes
            self.onLost = onLost
            self.central = CBCentralManager(delegate: self, queue: self.queue)
        }
        do {
            try await run("a device named \(name)…", seconds: scanSeconds) { self.find() }
            try await run("the connection", seconds: 20) {
                self.central?.connect(self.peripheral!, options: nil)
            }
            try await run("the serial service", seconds: 10) {
                self.peripheral?.delegate = self
                self.peripheral?.discoverServices(GattProfile.all.map { CBUUID(string: $0.service) })
            }
            try await run("notifications", seconds: 10) {
                self.peripheral?.setNotifyValue(true, for: self.notifyCharacteristic!)
            }
        } catch {
            queue.sync {
                central?.stopScan()
                if let peripheral { central?.cancelPeripheralConnection(peripheral) }
            }
            throw error
        }
    }

    /// One protocol write, in pieces of at most `writeSize` bytes, in order: a write without
    /// response longer than the link carries is refused or cut short. The firmware reads the
    /// pieces as one stream, as it reads Bluetooth Classic. Returns at once; the pieces go as fast
    /// as the link takes them.
    public func write(_ data: Data) {
        queue.async {
            var offset = data.startIndex
            while offset < data.endIndex {
                let end = min(offset + self._writeSize, data.endIndex)
                self.outbox.append(data.subdata(in: offset..<end))
                offset = end
            }
            self.flush()
        }
    }

    /// Disconnects; `onLost` is not called for it.
    public func close() async {
        await withCheckedContinuation { (c: CheckedContinuation<Void, Never>) in
            queue.async {
                self.closing = true
                self.outbox = []
                guard let central = self.central, let peripheral = self.peripheral,
                    peripheral.state != .disconnected
                else {
                    self.central?.stopScan()
                    c.resume()
                    return
                }
                self.closed = c
                central.cancelPeripheralConnection(peripheral)
                self.queue.asyncAfter(deadline: .now() + 5) { self.finishClose() }
            }
        }
    }

    // MARK: Internals (on `queue`)

    /// Starts a step on the queue and waits for a callback to finish it, or for its time to run out.
    private func run(_ what: String, seconds: Double, _ start: @escaping @Sendable () -> Void) async throws {
        try await withCheckedThrowingContinuation { (c: CheckedContinuation<Void, Error>) in
            queue.async {
                self.steps += 1
                let id = self.steps
                self.step = (id, what, c)
                start()
                self.queue.asyncAfter(deadline: .now() + seconds) {
                    if self.step?.id == id { self.finish(.failure(BleError.timedOut(what))) }
                }
            }
        }
    }

    private func finish(_ result: Result<Void, Error>) {
        guard let step else { return }
        self.step = nil
        step.continuation.resume(with: result)
    }

    private func find() {
        guard let central, central.state == .poweredOn else { return }
        let services = GattProfile.all.map { CBUUID(string: $0.service) }
        if let held = central.retrieveConnectedPeripherals(withServices: services)
            .first(where: { $0.name?.hasPrefix(name) == true })
        {
            peripheral = held
            _advertisedName = held.name
            finish(.success(()))
            return
        }
        central.scanForPeripherals(withServices: nil, options: nil)
    }

    private func flush() {
        guard let peripheral, let writeCharacteristic else { return }
        while !outbox.isEmpty && peripheral.canSendWriteWithoutResponse {
            peripheral.writeValue(outbox.removeFirst(), for: writeCharacteristic, type: .withoutResponse)
        }
    }

    private func finishClose() {
        guard let closed else { return }
        self.closed = nil
        closed.resume()
    }
}

extension BleLink: CBCentralManagerDelegate {
    public func centralManagerDidUpdateState(_ central: CBCentralManager) {
        switch central.state {
        case .poweredOn:
            if step?.what == "Bluetooth to be on" { finish(.success(())) }
        case .unauthorized:
            finish(.failure(BleError.unavailable("this process is not allowed to use Bluetooth")))
        case .unsupported:
            finish(.failure(BleError.unavailable("this machine has no Bluetooth LE")))
        case .poweredOff:
            finish(.failure(BleError.unavailable("Bluetooth is off")))
        default:
            break  // unknown or resetting: wait
        }
    }

    public func centralManager(
        _ central: CBCentralManager, didDiscover peripheral: CBPeripheral,
        advertisementData: [String: Any], rssi RSSI: NSNumber
    ) {
        let advertised = advertisementData[CBAdvertisementDataLocalNameKey] as? String ?? peripheral.name
        guard self.peripheral == nil, let advertised, advertised.hasPrefix(name) else { return }
        central.stopScan()
        self.peripheral = peripheral
        _advertisedName = advertised
        finish(.success(()))
    }

    public func centralManager(_ central: CBCentralManager, didConnect peripheral: CBPeripheral) {
        finish(.success(()))
    }

    public func centralManager(
        _ central: CBCentralManager, didFailToConnect peripheral: CBPeripheral, error: Error?
    ) {
        finish(.failure(BleError.failed("could not connect: \(error?.localizedDescription ?? "no reason given")")))
    }

    public func centralManager(
        _ central: CBCentralManager, didDisconnectPeripheral peripheral: CBPeripheral, error: Error?
    ) {
        if closing {
            finishClose()
            return
        }
        let why = "the BLE link was lost" + (error.map { ": \($0.localizedDescription)" } ?? "")
        if step != nil {
            finish(.failure(BleError.failed(why)))
        } else {
            onLost?(why)
        }
    }
}

extension BleLink: CBPeripheralDelegate {
    public func peripheral(_ peripheral: CBPeripheral, didDiscoverServices error: Error?) {
        let offered = peripheral.services ?? []
        for profile in GattProfile.all {
            if let service = offered.first(where: { $0.uuid == CBUUID(string: profile.service) }) {
                _profile = profile
                let wanted = [profile.notify, profile.write] + (profile.flow.map { [$0] } ?? [])
                peripheral.discoverCharacteristics(wanted.map { CBUUID(string: $0) }, for: service)
                return
            }
        }
        finish(.failure(error.map { BleError.failed($0.localizedDescription) } ?? BleError.noSerialService))
    }

    public func peripheral(
        _ peripheral: CBPeripheral, didDiscoverCharacteristicsFor service: CBService, error: Error?
    ) {
        guard let profile = _profile else { return }
        let found = service.characteristics ?? []
        notifyCharacteristic = found.first { $0.uuid == CBUUID(string: profile.notify) }
        writeCharacteristic = found.first { $0.uuid == CBUUID(string: profile.write) }
        guard notifyCharacteristic != nil, writeCharacteristic != nil else {
            finish(.failure(BleError.failed("\(profile.name) lacks its data characteristics")))
            return
        }
        // Best effort, as the firmware's HIL rig does.
        if let flow = profile.flow, let characteristic = found.first(where: { $0.uuid == CBUUID(string: flow) }) {
            peripheral.setNotifyValue(true, for: characteristic)
        }
        _writeSize = max(20, peripheral.maximumWriteValueLength(for: .withoutResponse))
        finish(.success(()))
    }

    public func peripheral(
        _ peripheral: CBPeripheral, didUpdateNotificationStateFor characteristic: CBCharacteristic, error: Error?
    ) {
        guard characteristic == notifyCharacteristic else { return }
        if let error {
            finish(.failure(BleError.failed("could not subscribe: \(error.localizedDescription)")))
        } else {
            finish(.success(()))
        }
    }

    public func peripheral(
        _ peripheral: CBPeripheral, didUpdateValueFor characteristic: CBCharacteristic, error: Error?
    ) {
        if characteristic == notifyCharacteristic, let value = characteristic.value {
            onBytes?(value)
        } else if characteristic != notifyCharacteristic {
            _flowIndications += 1
        }
    }

    public func peripheralIsReady(toSendWriteWithoutResponse peripheral: CBPeripheral) {
        flush()
    }
}
