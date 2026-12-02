// How a BLE device is known as a Shimmer, and matched to a name asked for (bindings/HOST.md, finding
// a Shimmer over BLE). A device has two names: the local name in its advertisement, and its device
// name, which CoreBluetooth reads and caches as `peripheral.name`. A Shimmer3 advertises its stock
// BLE name, `S3BLE-XXXX`, while its device name is its Classic one, `Shimmer3-XXXX`.

/// The rule every binding applies to what a scan sees.
public enum ShimmerNames {
    /// The prefixes a Shimmer's names start with: `Shimmer3-XXXX`, `Shimmer3R-XXXX-BLE`, and a
    /// Shimmer3's stock BLE name, `S3BLE-XXXX`.
    public static let prefixes = ["Shimmer", "S3BLE"]

    /// Whether a device is a Shimmer: either of its names starts with one of `prefixes`, or it
    /// advertises the Shimmer3R's serial service (which a renamed Shimmer3R still does).
    public static func isShimmer(advertised: String?, device: String?, services: [String] = [], prefixes: [String] = prefixes) -> Bool {
        let shimmer3R = GattProfile.shimmer3R.service.uppercased()
        if services.contains(where: { $0.uppercased() == shimmer3R }) { return true }
        return [advertised, device].contains { name in
            guard let name else { return false }
            return prefixes.contains(where: name.hasPrefix)
        }
    }

    /// Whether a device answers to `name`: its advertised name or its device name starts with it.
    public static func matches(_ name: String, advertised: String?, device: String?) -> Bool {
        [advertised, device].contains { $0?.hasPrefix(name) == true }
    }

    /// The name a scan lists a device under: its device name where the platform reports one, else its
    /// advertised name.
    public static func shown(advertised: String?, device: String?) -> String? {
        if let device, !device.isEmpty { return device }
        if let advertised, !advertised.isEmpty { return advertised }
        return nil
    }
}
