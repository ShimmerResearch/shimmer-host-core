import CoreBluetooth
import Foundation

/// One BLE link to a Shimmer3 or Shimmer3R over CoreBluetooth, as a `LogAndStreamSession`'s
/// transport: the session's writes go to the device's serial characteristic, and every
/// notification goes to the session. Nothing here knows the protocol.
///
/// `open` runs the steps one at a time, waiting for each delegate callback, so it blocks: call it
/// off the main thread. CoreBluetooth's callbacks arrive on the link's own queue.
public final class CoreBluetoothLink: NSObject, LogAndStreamTransport {

    public enum LinkError: Error, CustomStringConvertible {
        /// Bluetooth is off, not allowed for this app, or not on this machine.
        case bluetoothUnavailable(String)
        /// A step had no answer in time.
        case timedOut(String)
        /// A step failed, or the link is closed.
        case failed(String)

        public var description: String {
            switch self {
            case .bluetoothUnavailable(let why): return "Bluetooth unavailable: \(why)"
            case .timedOut(let what): return "no \(what) in time"
            case .failed(let why): return why
            }
        }
    }

    /// The device's serial service over BLE, by its advertised name.
    struct Profile {
        let service: CBUUID
        let write: CBUUID
        let notify: CBUUID

        static func of(_ name: String) -> Profile {
            if name.contains("Shimmer3R") {
                let ca102 = CBUUID(string: "65333333-A115-11E2-9E9A-0800200CA102")
                return Profile(service: CBUUID(string: "65333333-A115-11E2-9E9A-0800200CA100"), write: ca102, notify: ca102)
            }
            // The Shimmer3's RN4678. Its data characteristic offers notifications and indications.
            return Profile(service: CBUUID(string: "49535343-FE7D-4AE5-8FA9-9FAFD205E455"),
                           write: CBUUID(string: "49535343-8841-43F4-A8D4-ECBE34729BB3"),
                           notify: CBUUID(string: "49535343-1E4D-4BD9-BA61-23C647249616"))
        }
    }

    private let queue = DispatchQueue(label: "CoreBluetoothLink")
    private var central: CBCentralManager!
    private let steps = Steps()
    /// Signalled on every change of Bluetooth's state, which CoreBluetooth reports from the start.
    private let stateChanged = DispatchSemaphore(value: 0)
    private let writeReady = DispatchSemaphore(value: 0)
    private let writeDone = DispatchSemaphore(value: 0)

    // On the link's queue, once open.
    private var namePrefix = ""
    private var peripheral: CBPeripheral?
    private var profile: Profile?
    private var writeChar: CBCharacteristic?
    private var notifyChar: CBCharacteristic?
    private var session: LogAndStreamSession?
    private var closed = false

    /// The name the device advertised, once found.
    public private(set) var deviceName: String?

    public override init() {
        super.init()
        central = CBCentralManager(delegate: self, queue: queue)
    }

    /// Scans for the first device whose name starts with `namePrefix`, connects, finds its serial
    /// service and subscribes to its notifications (not indications). Blocks until subscribed;
    /// returns the device's name. One link opens once.
    @discardableResult
    public func open(namePrefix: String, timeout: TimeInterval = 20) throws -> String {
        queue.sync { self.namePrefix = namePrefix }
        // Until the user answers macOS's or iOS's Bluetooth prompt, the state is not yet known.
        let deadline = DispatchTime.now() + timeout
        var state = queue.sync { central.state }
        while state == .unknown || state == .resetting {
            guard stateChanged.wait(timeout: deadline) == .success else {
                throw LinkError.timedOut("Bluetooth state")
            }
            state = queue.sync { central.state }
        }
        guard state == .poweredOn else {
            throw LinkError.bluetoothUnavailable(Self.describe(state))
        }
        queue.sync {
            central.scanForPeripherals(withServices: nil, options: nil)
        }
        try expect("Shimmer named \(namePrefix)*", timeout)
        try expect("connection", timeout)
        try expect("serial service", timeout)
        try expect("serial characteristics", timeout)
        try expect("subscription", timeout)
        return deviceName ?? namePrefix
    }

    /// Gives the session every notification from now on, and tells it if the link drops.
    public func attach(_ session: LogAndStreamSession) {
        queue.sync { self.session = session }
    }

    /// The longest write the link takes, plus the ATT header: the MTU the link negotiated.
    public var mtu: Int {
        queue.sync { (peripheral?.maximumWriteValueLength(for: .withoutResponse) ?? 20) + 3 }
    }

    /// Ends the link; the session hears nothing more from it.
    public func close() {
        queue.sync {
            closed = true
            session = nil
            central.stopScan()
            if let peripheral = peripheral {
                central.cancelPeripheralConnection(peripheral)
            }
        }
    }

    /// On the session's protocol queue, one at a time.
    public func write(_ bytes: [UInt8]) throws {
        let (peripheral, characteristic, isClosed) = queue.sync { (self.peripheral, writeChar, closed) }
        guard let p = peripheral, let c = characteristic, !isClosed else {
            throw LinkError.failed("link closed")
        }
        if c.properties.contains(.writeWithoutResponse) {
            while !queue.sync(execute: { p.canSendWriteWithoutResponse }) {
                if writeReady.wait(timeout: .now() + 2) == .timedOut {
                    throw LinkError.timedOut("room to write within 2 s")
                }
            }
            queue.sync { p.writeValue(Data(bytes), for: c, type: .withoutResponse) }
        } else {
            queue.sync { p.writeValue(Data(bytes), for: c, type: .withResponse) }
            if writeDone.wait(timeout: .now() + 2) == .timedOut {
                throw LinkError.timedOut("write response within 2 s")
            }
        }
    }

    private func expect(_ what: String, _ timeout: TimeInterval) throws {
        guard let step = steps.next(timeout: timeout) else {
            throw LinkError.timedOut(what)
        }
        if case .failure(let why) = step {
            throw LinkError.failed(why)
        }
    }

    private static func describe(_ state: CBManagerState) -> String {
        switch state {
        case .poweredOff: return "Bluetooth is off"
        case .unauthorized: return "this app is not allowed to use Bluetooth (System Settings > Privacy & Security > Bluetooth)"
        case .unsupported: return "no Bluetooth LE on this machine"
        case .resetting: return "Bluetooth is resetting"
        default: return "Bluetooth is not ready"
        }
    }

    /// A step's outcome, from a delegate callback to `open`.
    enum Step {
        case done
        case failure(String)
    }

    /// The steps' outcomes, in order: a queue `open` waits on.
    final class Steps {
        private var items: [Step] = []
        private let lock = NSLock()
        private let available = DispatchSemaphore(value: 0)

        func post(_ step: Step) {
            lock.lock()
            items.append(step)
            lock.unlock()
            available.signal()
        }

        func next(timeout: TimeInterval) -> Step? {
            guard available.wait(timeout: .now() + timeout) == .success else {
                return nil
            }
            lock.lock()
            defer { lock.unlock() }
            return items.removeFirst()
        }
    }
}

// MARK: The delegate callbacks, on the link's queue

extension CoreBluetoothLink: CBCentralManagerDelegate {

    public func centralManagerDidUpdateState(_ central: CBCentralManager) {
        stateChanged.signal()
        if peripheral != nil, central.state != .poweredOn, !closed {
            session?.onLinkLost(Self.describe(central.state))
        }
    }

    public func centralManager(_ central: CBCentralManager, didDiscover peripheral: CBPeripheral,
                               advertisementData: [String: Any], rssi: NSNumber) {
        let name = advertisementData[CBAdvertisementDataLocalNameKey] as? String ?? peripheral.name
        guard self.peripheral == nil, let found = name, found.hasPrefix(namePrefix) else {
            return
        }
        central.stopScan()
        deviceName = found
        profile = Profile.of(found)
        self.peripheral = peripheral
        peripheral.delegate = self
        steps.post(.done)
        central.connect(peripheral, options: nil)
    }

    public func centralManager(_ central: CBCentralManager, didConnect peripheral: CBPeripheral) {
        steps.post(.done)
        peripheral.discoverServices(profile.map { [$0.service] })
    }

    public func centralManager(_ central: CBCentralManager, didFailToConnect peripheral: CBPeripheral, error: Error?) {
        steps.post(.failure("could not connect: \(error.map { "\($0)" } ?? "no reason given")"))
    }

    public func centralManager(_ central: CBCentralManager, didDisconnectPeripheral peripheral: CBPeripheral,
                               error: Error?) {
        let reason = "disconnected" + (error.map { ": \($0.localizedDescription)" } ?? "")
        steps.post(.failure(reason))
        if !closed {
            session?.onLinkLost(reason)
        }
    }
}

extension CoreBluetoothLink: CBPeripheralDelegate {

    public func peripheral(_ peripheral: CBPeripheral, didDiscoverServices error: Error?) {
        guard let profile = profile, let service = peripheral.services?.first(where: { $0.uuid == profile.service }) else {
            steps.post(.failure("no serial service on \(deviceName ?? "the device")"))
            return
        }
        steps.post(.done)
        peripheral.discoverCharacteristics([profile.write, profile.notify], for: service)
    }

    public func peripheral(_ peripheral: CBPeripheral, didDiscoverCharacteristicsFor service: CBService, error: Error?) {
        guard let profile = profile,
              let write = service.characteristics?.first(where: { $0.uuid == profile.write }),
              let notify = service.characteristics?.first(where: { $0.uuid == profile.notify }) else {
            steps.post(.failure("no serial characteristics on \(deviceName ?? "the device")"))
            return
        }
        writeChar = write
        notifyChar = notify
        steps.post(.done)
        peripheral.setNotifyValue(true, for: notify)
    }

    public func peripheral(_ peripheral: CBPeripheral, didUpdateNotificationStateFor characteristic: CBCharacteristic,
                           error: Error?) {
        if let error = error {
            steps.post(.failure("subscribing refused: \(error.localizedDescription)"))
        } else {
            steps.post(.done)
        }
    }

    public func peripheral(_ peripheral: CBPeripheral, didUpdateValueFor characteristic: CBCharacteristic, error: Error?) {
        if characteristic.uuid == notifyChar?.uuid, let value = characteristic.value {
            session?.onBytes(value)
        }
    }

    public func peripheral(_ peripheral: CBPeripheral, didWriteValueFor characteristic: CBCharacteristic, error: Error?) {
        writeDone.signal()
    }

    public func peripheralIsReady(toSendWriteWithoutResponse peripheral: CBPeripheral) {
        writeReady.signal()
    }
}
