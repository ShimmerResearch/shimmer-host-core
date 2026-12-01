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
    /// The most bytes the module takes in one write, where that is less than the link carries; nil
    /// for no limit of its own.
    public var maxWrite: Int? = nil

    /// The most bytes a host writes to a Shimmer3R's IF820 at once (bindings/HOST.md). Its module
    /// firmware v1.4.16.16, on every Shimmer3R shipped, never answers a write of 64 bytes or more: the
    /// command goes unacknowledged and that connection answers nothing more. 20 is what every link
    /// carries.
    public static let shimmer3RMaxWrite = 20

    /// Shimmer3R: CYSPP's Unacknowledged Data characteristic (CA102) carries both directions. Its RX
    /// flow characteristic (CA103) is subscribed to as well: that tells the module the host honours
    /// its flow control. Writes go in pieces of at most `shimmer3RMaxWrite` bytes.
    public static let shimmer3R = GattProfile(
        name: "IF820 CYSPP", service: "65333333-A115-11E2-9E9A-0800200CA100",
        notify: "65333333-A115-11E2-9E9A-0800200CA102", write: "65333333-A115-11E2-9E9A-0800200CA102",
        flow: "65333333-A115-11E2-9E9A-0800200CA103", maxWrite: shimmer3RMaxWrite)

    /// Shimmer3 (RN4678): data comes on the transparent UART's TX characteristic and goes out on its
    /// RX one.
    public static let shimmer3 = GattProfile(
        name: "RN4678 transparent UART", service: "49535343-FE7D-4AE5-8FA9-9FAFD205E455",
        notify: "49535343-1E4D-4BD9-BA61-23C647249616", write: "49535343-8841-43F4-A8D4-ECBE34729BB3")

    public static let all = [shimmer3R, shimmer3]

    /// The most bytes one write carries, given what the platform says one write without response
    /// carries: at least 20, and no more than the module takes.
    public func writePiece(carried: Int) -> Int {
        let size = max(20, carried)
        return maxWrite.map { min(size, $0) } ?? size
    }
}

/// A Shimmer3R's Bluetooth module update service (Infineon's OTA firmware upgrade), and the same for
/// signed images, with their control point and data characteristic (bindings/HOST.md). Neither is
/// advertised.
public enum If820UpdateGatt {
    public static let service = "AE5D1E47-5C13-43A0-8635-82AD38A1381F"
    public static let secureService = "C7261110-F425-447A-A1BD-9D7246768BD8"
    public static let controlPoint = "A3DD50BF-F7A7-4E99-838E-570A086C661B"
    public static let data = "A2E86C7A-D961-4091-B74F-2409E72EFE26"
}

/// Which of the two update services a link found.
public enum UpdateService: Equatable, Sendable {
    case plain, secure
}

/// Why an update channel did not open, or a write did not go: `transient` for the link's trouble,
/// worth another try, not for a device without the update service.
public struct UpdateChannelError: Error, Equatable, Sendable, CustomStringConvertible {
    public var description: String
    public var transient: Bool

    public init(_ description: String, transient: Bool) {
        self.description = description
        self.transient = transient
    }
}

/// A Shimmer3R's Bluetooth module update channel: Infineon's OTA firmware upgrade service, beside
/// the serial service on the same BLE connection (bindings/HOST.md). It only reaches the service; a
/// host runs the library's update (`If820Update`) over it.
public protocol ModuleUpdateChannel: AnyObject, Sendable {
    /// Finds either service, its control point and data characteristic, and subscribes to the
    /// control point. From then on `onStatus` gets each status byte, in order, and `onLost` is
    /// called once if the connection ends without `drop()` or `close()`. A second channel on the
    /// same device fails to open until this one has closed.
    func open(onStatus: @escaping @Sendable (UInt8) -> Void, onLost: @escaping @Sendable () -> Void) async throws
        -> UpdateService
    /// Writes with response to the data characteristic, or else the control point; returns once
    /// the module has taken it.
    func write(toData: Bool, _ bytes: Data) async throws
    /// Disconnects the device: the link is lost at the update's asking.
    func drop()
    /// Connects to the same device again and opens the channel as `open` did.
    func reconnect() async throws -> UpdateService
    /// Unsubscribes and leaves the connection as it is; nothing from it is passed on afterwards.
    func close() async
}

/// The devices whose module an update holds, by peripheral: one update at a time per device.
private final class UpdateLeases: @unchecked Sendable {
    static let shared = UpdateLeases()
    private let lock = NSLock()
    private var held = Set<UUID>()

    func take(_ id: UUID) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        return held.insert(id).inserted
    }

    func give(_ id: UUID) {
        lock.lock()
        held.remove(id)
        lock.unlock()
    }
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
    /// What one write without response carries, as the platform says, once open.
    private var _carried = 20
    private var _flowIndications = 0
    private var _advertisedName: String?
    /// The module update's channel, while one is open (bindings/HOST.md).
    private var update: UpdateState?

    private struct UpdateState {
        /// Bumped by each open, reconnect, drop and close: a callback for an earlier one is passed over.
        var generation = 0
        var leased: UUID?
        var service: UpdateService?
        var control: CBCharacteristic?
        var data: CBCharacteristic?
        var onStatus: (@Sendable (UInt8) -> Void)?
        var onLost: (@Sendable () -> Void)?
        var opening: CheckedContinuation<UpdateService, Error>?
        var connecting: CheckedContinuation<Void, Error>?
        var writing: CheckedContinuation<Void, Error>?
        var dropped = false
    }

    // Read from the host, never from `onBytes` or `onLost`, which run on the link's queue.

    /// The serial service in use, once open.
    public var profile: GattProfile? { queue.sync { _profile } }
    /// What one write without response carries, once open, and the module takes: longer writes go in
    /// pieces.
    public var writeSize: Int { queue.sync { _writeSize } }
    /// Indications on CYSPP's RX flow characteristic.
    public var flowIndications: Int { queue.sync { _flowIndications } }
    /// The name the device was found by.
    public var advertisedName: String? { queue.sync { _advertisedName } }

    override public var description: String {
        queue.sync { _profile == nil ? "BLE" : "BLE, MTU \(_carried + 3)" }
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

    /// The Bluetooth module's update channel on this device, once the link is open.
    public func moduleUpdate() -> ModuleUpdateChannel {
        BleUpdateChannel(link: self)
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

    // MARK: The module update's channel (on `queue`)

    fileprivate func updateOpen(
        onStatus: @escaping @Sendable (UInt8) -> Void, onLost: @escaping @Sendable () -> Void
    ) async throws -> UpdateService {
        try await withCheckedThrowingContinuation { (c: CheckedContinuation<UpdateService, Error>) in
            queue.async {
                guard let peripheral = self.peripheral, peripheral.state == .connected else {
                    c.resume(throwing: UpdateChannelError("the device is not connected", transient: true))
                    return
                }
                var u = self.update ?? UpdateState()
                if u.leased == nil {
                    guard UpdateLeases.shared.take(peripheral.identifier) else {
                        let why = "another update of this device's Bluetooth module is running"
                        c.resume(throwing: UpdateChannelError(why, transient: false))
                        return
                    }
                    u.leased = peripheral.identifier
                }
                u.onStatus = onStatus
                u.onLost = onLost
                self.update = u
                self.updateDiscover(c)
            }
        }
    }

    fileprivate func updateReconnect() async throws -> UpdateService {
        try await withCheckedThrowingContinuation { (connected: CheckedContinuation<Void, Error>) in
            queue.async {
                guard let central = self.central, let peripheral = self.peripheral, self.update?.leased != nil else {
                    connected.resume(throwing: UpdateChannelError("the update channel is closed", transient: false))
                    return
                }
                // A reconnect given up on, still waiting, ends here: this one is the update's now.
                self.update?.connecting?.resume(throwing: UpdateChannelError("given up: a later attempt", transient: true))
                self.update?.generation += 1
                self.update?.dropped = false
                self.update?.connecting = connected
                central.connect(peripheral, options: nil)
            }
        }
        return try await withCheckedThrowingContinuation { (c: CheckedContinuation<UpdateService, Error>) in
            queue.async {
                guard self.update != nil else {
                    c.resume(throwing: UpdateChannelError("the update channel was closed", transient: true))
                    return
                }
                self.updateDiscover(c)
            }
        }
    }

    /// Discovers the update service on the connection as it is, then its characteristics, then
    /// subscribes: `c` ends with the service, or why not.
    private func updateDiscover(_ c: CheckedContinuation<UpdateService, Error>) {
        update?.generation += 1
        update?.opening?.resume(throwing: UpdateChannelError("given up: a later attempt", transient: true))
        update?.opening = c
        update?.control = nil
        update?.data = nil
        peripheral?.discoverServices([CBUUID(string: If820UpdateGatt.service), CBUUID(string: If820UpdateGatt.secureService)])
    }

    private func updateOpened(_ result: Result<UpdateService, Error>) {
        guard let c = update?.opening else { return }
        update?.opening = nil
        if case .success(let service) = result { update?.service = service }
        c.resume(with: result)
    }

    fileprivate func updateWrite(toData: Bool, _ bytes: Data) async throws {
        try await withCheckedThrowingContinuation { (c: CheckedContinuation<Void, Error>) in
            queue.async {
                guard let peripheral = self.peripheral, let u = self.update,
                    let characteristic = toData ? u.data : u.control
                else {
                    c.resume(throwing: UpdateChannelError("the update channel is not open", transient: true))
                    return
                }
                self.update?.writing = c
                peripheral.writeValue(bytes, for: characteristic, type: .withResponse)
            }
        }
    }

    fileprivate func updateDrop() {
        queue.async {
            guard let central = self.central, let peripheral = self.peripheral else { return }
            self.update?.generation += 1
            self.update?.dropped = true
            self.updateFailPending("the link was dropped for the update")
            central.cancelPeripheralConnection(peripheral)
        }
    }

    fileprivate func updateClose() async {
        await withCheckedContinuation { (c: CheckedContinuation<Void, Never>) in
            queue.async {
                guard let u = self.update else {
                    c.resume()
                    return
                }
                self.updateFailPending("the update channel was closed")
                if let control = u.control, let peripheral = self.peripheral, peripheral.state == .connected {
                    peripheral.setNotifyValue(false, for: control)
                }
                if let connecting = u.connecting {
                    self.update?.connecting = nil
                    connecting.resume(throwing: UpdateChannelError("the update channel was closed", transient: true))
                    if let central = self.central, let peripheral = self.peripheral { central.cancelPeripheralConnection(peripheral) }
                }
                if let id = u.leased { UpdateLeases.shared.give(id) }
                self.update = nil
                c.resume()
            }
        }
    }

    /// Ends what is under way on the channel, saying why.
    private func updateFailPending(_ why: String) {
        let error = UpdateChannelError(why, transient: true)
        if let c = update?.opening {
            update?.opening = nil
            c.resume(throwing: error)
        }
        if let c = update?.writing {
            update?.writing = nil
            c.resume(throwing: error)
        }
    }
}

/// The update channel over CoreBluetooth, on its link's queue.
private final class BleUpdateChannel: ModuleUpdateChannel, @unchecked Sendable {
    private let link: BleLink

    init(link: BleLink) {
        self.link = link
    }

    func open(onStatus: @escaping @Sendable (UInt8) -> Void, onLost: @escaping @Sendable () -> Void) async throws
        -> UpdateService
    {
        try await link.updateOpen(onStatus: onStatus, onLost: onLost)
    }

    func write(toData: Bool, _ bytes: Data) async throws {
        try await link.updateWrite(toData: toData, bytes)
    }

    func drop() {
        link.updateDrop()
    }

    func reconnect() async throws -> UpdateService {
        try await link.updateReconnect()
    }

    func close() async {
        await link.updateClose()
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
        // Either name: a Shimmer3 advertises `S3BLE-XXXX` while its device name is `Shimmer3-XXXX`.
        let advertised = advertisementData[CBAdvertisementDataLocalNameKey] as? String
        guard self.peripheral == nil, ShimmerNames.matches(name, advertised: advertised, device: peripheral.name) else { return }
        central.stopScan()
        self.peripheral = peripheral
        _advertisedName = ShimmerNames.shown(advertised: advertised, device: peripheral.name)
        finish(.success(()))
    }

    public func centralManager(_ central: CBCentralManager, didConnect peripheral: CBPeripheral) {
        if let connecting = update?.connecting {
            update?.connecting = nil
            connecting.resume()
            return
        }
        finish(.success(()))
    }

    public func centralManager(
        _ central: CBCentralManager, didFailToConnect peripheral: CBPeripheral, error: Error?
    ) {
        if let connecting = update?.connecting {
            update?.connecting = nil
            let why = "could not reconnect: \(error?.localizedDescription ?? "no reason given")"
            connecting.resume(throwing: UpdateChannelError(why, transient: true))
            return
        }
        finish(.failure(BleError.failed("could not connect: \(error?.localizedDescription ?? "no reason given")")))
    }

    public func centralManager(
        _ central: CBCentralManager, didDisconnectPeripheral peripheral: CBPeripheral, error: Error?
    ) {
        if let u = update, !u.dropped {
            // Lost under the update, not at its asking: it hears once, and nothing pending waits on.
            updateFailPending("the BLE link was lost")
            update?.generation += 1
            update?.dropped = true
            u.onLost?()
        }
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
        if update?.opening != nil {
            let plain = offered.first { $0.uuid == CBUUID(string: If820UpdateGatt.service) }
            let secure = offered.first { $0.uuid == CBUUID(string: If820UpdateGatt.secureService) }
            guard let service = plain ?? secure else {
                updateOpened(
                    .failure(
                        error.map { UpdateChannelError("finding the update service: \($0.localizedDescription)", transient: true) }
                            ?? UpdateChannelError("the device has no Bluetooth module update service", transient: false)))
                return
            }
            update?.service = plain != nil ? .plain : .secure
            let wanted = [If820UpdateGatt.controlPoint, If820UpdateGatt.data].map { CBUUID(string: $0) }
            peripheral.discoverCharacteristics(wanted, for: service)
            return
        }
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
        let updateServices = [If820UpdateGatt.service, If820UpdateGatt.secureService].map { CBUUID(string: $0) }
        if updateServices.contains(service.uuid) {
            guard update?.opening != nil else { return }
            let found = service.characteristics ?? []
            let control = found.first { $0.uuid == CBUUID(string: If820UpdateGatt.controlPoint) }
            let data = found.first { $0.uuid == CBUUID(string: If820UpdateGatt.data) }
            guard let control, let data else {
                updateOpened(.failure(UpdateChannelError("the update service lacks its characteristics", transient: false)))
                return
            }
            update?.control = control
            update?.data = data
            peripheral.setNotifyValue(true, for: control)
            return
        }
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
        _carried = max(20, peripheral.maximumWriteValueLength(for: .withoutResponse))
        _writeSize = profile.writePiece(carried: _carried)
        finish(.success(()))
    }

    public func peripheral(
        _ peripheral: CBPeripheral, didUpdateNotificationStateFor characteristic: CBCharacteristic, error: Error?
    ) {
        if let control = update?.control, characteristic == control, update?.opening != nil {
            if let error {
                let why = "could not subscribe to the update control point: \(error.localizedDescription)"
                updateOpened(.failure(UpdateChannelError(why, transient: true)))
            } else if characteristic.isNotifying, let service = update?.service {
                updateOpened(.success(service))
            }
            return
        }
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
        if let control = update?.control, characteristic == control {
            if let status = characteristic.value?.first, update?.opening == nil { update?.onStatus?(status) }
            return
        }
        if characteristic == notifyCharacteristic, let value = characteristic.value {
            onBytes?(value)
        } else if characteristic != notifyCharacteristic {
            _flowIndications += 1
        }
    }

    public func peripheralIsReady(toSendWriteWithoutResponse peripheral: CBPeripheral) {
        flush()
    }

    public func peripheral(_ peripheral: CBPeripheral, didWriteValueFor characteristic: CBCharacteristic, error: Error?) {
        guard let c = update?.writing else { return }
        update?.writing = nil
        if let error {
            c.resume(throwing: UpdateChannelError("the write failed: \(error.localizedDescription)", transient: true))
        } else {
            c.resume()
        }
    }
}
