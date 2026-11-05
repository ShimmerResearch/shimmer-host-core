// The Shimmers in range over BLE, for a host to offer before it connects one with BleLink: each by
// its device name, else its advertised name (bindings/HOST.md, finding a Shimmer over BLE).

import CoreBluetooth
import Foundation

/// Scans for Shimmers: devices either of whose names starts with one of `prefixes` (`ShimmerNames`'s
/// by default: `Shimmer3-XXXX`, `Shimmer3R-XXXX-BLE`, a Shimmer3's `S3BLE-XXXX`), or that advertise
/// the Shimmer3R's serial service; and lists those a link this machine already holds is open to as
/// well, which do not advertise.
///
///     let names = try await BleScanner().scan(seconds: 8)
public final class BleScanner: NSObject, @unchecked Sendable {
    // Read and changed only on `queue`, where CoreBluetooth calls back.
    private let queue = DispatchQueue(label: "com.shimmerresearch.logandstream.ble.scan")
    private var central: CBCentralManager?
    private var prefixes: [String] = []
    private var found: [String] = []
    private var powered: CheckedContinuation<Void, Error>?

    /// The names found in `seconds`, sorted. Throws `BleError.unavailable` if Bluetooth is off or
    /// this app may not use it.
    public func scan(seconds: Double = 8, prefixes: [String] = ShimmerNames.prefixes) async throws -> [String] {
        try await withCheckedThrowingContinuation { (c: CheckedContinuation<Void, Error>) in
            queue.async {
                self.prefixes = prefixes
                self.found = []
                self.powered = c
                self.central = CBCentralManager(delegate: self, queue: self.queue)
                // Long enough for a person to answer the question whether this app may use it.
                self.queue.asyncAfter(deadline: .now() + 60) {
                    self.resumePowered(.failure(BleError.timedOut("Bluetooth to be on")))
                }
            }
        }
        queue.sync {
            let services = GattProfile.all.map { CBUUID(string: $0.service) }
            for held in central?.retrieveConnectedPeripherals(withServices: services) ?? [] {
                note(advertised: nil, device: held.name, services: [])
            }
            central?.scanForPeripherals(withServices: nil, options: nil)
        }
        try await Task.sleep(nanoseconds: UInt64(seconds * 1e9))
        return queue.sync {
            central?.stopScan()
            central = nil
            return found.sorted()
        }
    }

    private func note(advertised: String?, device: String?, services: [String]) {
        guard ShimmerNames.isShimmer(advertised: advertised, device: device, services: services, prefixes: prefixes),
            let name = ShimmerNames.shown(advertised: advertised, device: device), !found.contains(name)
        else { return }
        found.append(name)
    }

    private func resumePowered(_ result: Result<Void, Error>) {
        guard let powered else { return }
        self.powered = nil
        powered.resume(with: result)
    }
}

extension BleScanner: CBCentralManagerDelegate {
    public func centralManagerDidUpdateState(_ central: CBCentralManager) {
        switch central.state {
        case .poweredOn: resumePowered(.success(()))
        case .unauthorized: resumePowered(.failure(BleError.unavailable("this app is not allowed to use Bluetooth")))
        case .unsupported: resumePowered(.failure(BleError.unavailable("this machine has no Bluetooth LE")))
        case .poweredOff: resumePowered(.failure(BleError.unavailable("Bluetooth is off")))
        default: break
        }
    }

    public func centralManager(
        _ central: CBCentralManager, didDiscover peripheral: CBPeripheral,
        advertisementData: [String: Any], rssi RSSI: NSNumber
    ) {
        let services = (advertisementData[CBAdvertisementDataServiceUUIDsKey] as? [CBUUID])?.map(\.uuidString) ?? []
        note(advertised: advertisementData[CBAdvertisementDataLocalNameKey] as? String, device: peripheral.name, services: services)
    }
}
