// A Shimmer3 or Shimmer3R over BLE: its serial services, by their UUIDs, and finding one by its
// names (bindings/HOST.md).

/// The device's serial service over BLE.
final class GattProfile {
  const GattProfile({required this.service, required this.write, required this.notify, this.flow});
  final String service;

  /// Host to device, write without response.
  final String write;

  /// Device to host, notify.
  final String notify;

  /// The Shimmer3R's RX flow characteristic, subscribed to as well, best effort.
  final String? flow;
}

/// Shimmer3R, IF820 CYSPP: CA102 offers notify and write without response, and carries both
/// directions.
const shimmer3rGatt = GattProfile(
  service: '65333333-a115-11e2-9e9a-0800200ca100',
  write: '65333333-a115-11e2-9e9a-0800200ca102',
  notify: '65333333-a115-11e2-9e9a-0800200ca102',
  flow: '65333333-a115-11e2-9e9a-0800200ca103',
);

/// Shimmer3, RN4678 transparent UART.
const shimmer3Gatt = GattProfile(
  service: '49535343-fe7d-4ae5-8fa9-9fafd205e455',
  write: '49535343-8841-43f4-a8d4-ecbe34729bb3',
  notify: '49535343-1e4d-4bd9-ba61-23c647249616',
);

// --- Finding a Shimmer over BLE (bindings/HOST.md) ---------------------------------------------
//
// A device has two names: the local name in its advertisement, and its device name, which a
// platform reads and caches. A Shimmer3 advertises its stock BLE name, S3BLE-XXXX, while its device
// name is its Classic one, Shimmer3-XXXX.

/// The prefixes a Shimmer's names start with: Shimmer3-XXXX, Shimmer3R-XXXX-BLE, and a Shimmer3's
/// stock BLE name, S3BLE-XXXX.
const shimmerNamePrefixes = ['Shimmer', 'S3BLE'];

/// Whether a device is a Shimmer: either of its names starts with one of [shimmerNamePrefixes], or
/// it advertises the Shimmer3R's serial service (which a renamed Shimmer3R still does).
bool isShimmer(String? advertised, String? device, [Iterable<String> services = const []]) {
  if (services.any((s) => s.toLowerCase() == shimmer3rGatt.service)) return true;
  return [advertised, device].any((n) => n != null && shimmerNamePrefixes.any(n.startsWith));
}

/// Whether a device answers to [name]: its advertised name or its device name starts with it.
bool matchesShimmerName(String name, String? advertised, String? device) =>
    [advertised, device].any((n) => n != null && n.startsWith(name));

/// The name a scan lists a device under: its device name where the platform reports one, else its
/// advertised name.
String? shownShimmerName(String? advertised, String? device) =>
    (device?.isNotEmpty ?? false) ? device : ((advertised?.isNotEmpty ?? false) ? advertised : null);
