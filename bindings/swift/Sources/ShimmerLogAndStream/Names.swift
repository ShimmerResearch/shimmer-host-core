// A device's names, as the library reads and writes them (C ABI 15).

/// The device's four names, as the C ABI numbers them (SHIMMER_NAME_).
public enum NameField: UInt32, CaseIterable, Sendable {
    /// The Bluetooth Classic name's prefix.
    case btClassic = 0
    /// The BLE name's prefix.
    case ble = 1
    /// The USB product name's prefix.
    case usbProduct = 2
    /// The USB manufacturer, as it is.
    case usbManufacturer = 3
}

/// The platform that wrote a name record, as its flags give it (C ABI 47,
/// SHIMMER_LOGANDSTREAM_NAME_PLATFORM_): recorded by the firmware that wrote the names, never
/// enforced.
public enum NamePlatform: Int32, CaseIterable, Sendable {
    /// Not recorded.
    case unknown = 0
    case shimmer3 = 1
    case shimmer3R = 2
    case shimmer4Sdk = 3
}

/// Why a device's Bluetooth module may not be updated, as
/// `LogAndStreamProtocol.if820UnsupportedReason` gives it (C ABI 47, SHIMMER_IF820_REASON_). A
/// firmware update mends `notLogAndStream` and `firmwareTooOld`; the update was never for a device
/// that is `notShimmer3R`.
public enum If820Unsupported: Int32, CaseIterable, Sendable {
    /// The module may be updated.
    case none = 0
    /// The device's hardware and firmware versions are not known (before the handshake).
    case unknown = 1
    case notShimmer3R = 2
    /// A Shimmer3R on firmware other than LogAndStream.
    case notLogAndStream = 3
    /// A Shimmer3R on LogAndStream before v1.01.022.
    case firmwareTooOld = 4
    /// An image that is a test build, and a Shimmer3R on LogAndStream before v1.01.027, which does
    /// not name the build its module runs (C ABI 48).
    case buildNotReported = 5
}

/// The four names, each a prefix the device completes with its MAC's last four hex digits but the
/// manufacturer.
public struct Names: Equatable, Sendable {
    public var btClassic: String
    public var ble: String
    public var usbProduct: String
    public var usbManufacturer: String

    public init(btClassic: String, ble: String, usbProduct: String, usbManufacturer: String) {
        self.btClassic = btClassic
        self.ble = ble
        self.usbProduct = usbProduct
        self.usbManufacturer = usbManufacturer
    }

    public subscript(field: NameField) -> String {
        get {
            switch field {
            case .btClassic: btClassic
            case .ble: ble
            case .usbProduct: usbProduct
            case .usbManufacturer: usbManufacturer
            }
        }
        set {
            switch field {
            case .btClassic: btClassic = newValue
            case .ble: ble = newValue
            case .usbProduct: usbProduct = newValue
            case .usbManufacturer: usbManufacturer = newValue
            }
        }
    }
}

/// The name record as last read (`LogAndStreamProtocol.names`).
public struct NameRecord: Equatable, Sendable {
    /// Its names, as far as they could be read.
    public var names: Names
    /// The firmware takes it; otherwise it uses its stock names.
    public var valid: Bool
}

/// How a names read or write ended (`Event.names`).
public struct NamesResult: Equatable, Sendable {
    /// 0x69 for a read, 0x67 for a write.
    public var command: Int
    /// A read answered; a write read back as written.
    public var complete: Bool
    /// Whether the record read (or read back) is valid; nil if none was read.
    public var valid: Bool?
    public var message: String

    /// From NAMES_RESULT's values and message.
    public init(values v: [Double], message: String) {
        complete = v.count > 0 && v[0] != 0
        command = v.count > 1 ? Int(v[1]) : 0
        valid = v.count > 2 && v[2] >= 0 ? v[2] == 1 : nil
        self.message = message
    }
}
