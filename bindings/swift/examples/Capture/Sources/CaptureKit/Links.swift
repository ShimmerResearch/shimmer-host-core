// The links a device can be on: BLE (CoreBluetooth, through the binding's BleLink), Bluetooth
// Classic (the serial port macOS makes for a paired device) and the recorded sensor. A link only
// moves bytes; the library does the rest.

import Foundation
import ShimmerLogAndStreamBLE

public enum Transport: String, Sendable {
    case ble = "BLE"
    case classic = "Classic"
    case recorded = "Recorded"
}

/// A device to connect: its name, and where to find it.
public struct Target: Hashable, Identifiable, Sendable {
    public var name: String
    public var transport: Transport
    /// BLE: the advertised name; Classic: the serial port's path; recorded: empty.
    public var address: String

    public var id: String { "\(transport.rawValue) \(address)" }

    public init(name: String, transport: Transport, address: String) {
        self.name = name
        self.transport = transport
        self.address = address
    }

    public static let recorded = Target(name: "Shimmer3R (recorded)", transport: .recorded, address: "")
}

public struct LinkError: Error, CustomStringConvertible {
    public var description: String
    public init(_ description: String) { self.description = description }
}

/// Moves bytes between a device and the library. `onBytes` and `onLost` may be called on any queue,
/// each in order.
public protocol Link: AnyObject, Sendable {
    func open(onBytes: @escaping @Sendable (Data) -> Void, onLost: @escaping @Sendable (String) -> Void) async throws
    func write(_ data: Data)
    func close() async
    /// What the Link figure shows: `BLE, MTU 515`, `Classic, /dev/cu.X`, `Recorded`.
    var summary: String { get }
    /// The Bluetooth module's update channel on the same device (bindings/HOST.md): over BLE, and the
    /// recorded sensor's; nil for a link without one.
    func moduleUpdate() -> ModuleUpdateChannel?
}

extension Link {
    public func moduleUpdate() -> ModuleUpdateChannel? { nil }
}

public func makeLink(_ target: Target) throws -> Link {
    switch target.transport {
    case .ble:
        return BleTransport(name: target.address)
    case .classic:
        #if os(macOS)
            return SerialLink(path: target.address)
        #else
            throw LinkError("Bluetooth Classic is not available on this platform")
        #endif
    case .recorded:
        return try RecordedSensor.standard()
    }
}

/// BLE, through the binding's BleLink.
final class BleTransport: Link, @unchecked Sendable {
    private let name: String
    private let link = BleLink()

    init(name: String) {
        self.name = name
    }

    func open(onBytes: @escaping @Sendable (Data) -> Void, onLost: @escaping @Sendable (String) -> Void) async throws {
        try await link.open(name: name, onBytes: onBytes, onLost: onLost)
    }

    func write(_ data: Data) {
        link.write(data)
    }

    func close() async {
        await link.close()
    }

    var summary: String { link.description }

    func moduleUpdate() -> ModuleUpdateChannel? { link.moduleUpdate() }
}

/// The Shimmers in range over BLE.
public func scanBle(seconds: Double = 8) async throws -> [Target] {
    try await BleScanner().scan(seconds: seconds).map { Target(name: $0, transport: .ble, address: $0) }
}

#if os(macOS)
    /// The serial ports macOS made for paired Bluetooth devices (`/dev/cu.<name>`), but its own.
    public func classicPorts() -> [Target] {
        let names = (try? FileManager.default.contentsOfDirectory(atPath: "/dev")) ?? []
        return names.filter { $0.hasPrefix("cu.") && $0 != "cu.Bluetooth-Incoming-Port" && $0 != "cu.debug-console" }
            .sorted()
            .map { Target(name: String($0.dropFirst(3)), transport: .classic, address: "/dev/\($0)") }
    }

    /// Bluetooth Classic, through the serial port macOS makes for a paired device. Opening it makes
    /// the Bluetooth connection, which can take some seconds.
    final class SerialLink: Link, @unchecked Sendable {
        private let path: String
        private let queue = DispatchQueue(label: "com.shimmerresearch.capture.serial")
        // On `queue`.
        private var fd: Int32 = -1
        private var source: DispatchSourceRead?
        private var closing = false

        init(path: String) {
            self.path = path
        }

        var summary: String { "Classic, \(path)" }

        func open(onBytes: @escaping @Sendable (Data) -> Void, onLost: @escaping @Sendable (String) -> Void) async throws {
            let path = path
            let fd: Int32 = try await withCheckedThrowingContinuation { c in
                DispatchQueue.global().async {
                    let fd = Darwin.open(path, O_RDWR | O_NOCTTY)
                    if fd < 0 {
                        c.resume(throwing: LinkError("cannot open \(path): \(String(cString: strerror(errno)))"))
                        return
                    }
                    var t = termios()
                    tcgetattr(fd, &t)
                    cfmakeraw(&t)
                    cfsetspeed(&t, speed_t(B115200))
                    t.c_cflag |= tcflag_t(CLOCAL | CREAD)
                    tcsetattr(fd, TCSANOW, &t)
                    c.resume(returning: fd)
                }
            }
            queue.sync {
                self.fd = fd
                let source = DispatchSource.makeReadSource(fileDescriptor: fd, queue: queue)
                source.setEventHandler { [weak self] in
                    guard let self, self.fd >= 0 else { return }
                    var buffer = [UInt8](repeating: 0, count: 4096)
                    let n = Darwin.read(self.fd, &buffer, buffer.count)
                    if n > 0 {
                        onBytes(Data(buffer[0..<n]))
                    } else if !self.closing {
                        let why = n == 0 ? "the serial port closed" : String(cString: strerror(errno))
                        self.shut()
                        onLost("the Classic link was lost: \(why)")
                    }
                }
                source.resume()
                self.source = source
            }
        }

        func write(_ data: Data) {
            queue.async {
                guard self.fd >= 0 else { return }
                data.withUnsafeBytes { buffer in
                    var offset = 0
                    while offset < buffer.count {
                        let n = Darwin.write(self.fd, buffer.baseAddress! + offset, buffer.count - offset)
                        if n <= 0 { return }
                        offset += n
                    }
                }
            }
        }

        func close() async {
            queue.sync {
                closing = true
                shut()
            }
        }

        private func shut() {
            source?.cancel()
            source = nil
            if fd >= 0 {
                Darwin.close(fd)
                fd = -1
            }
        }
    }
#endif
