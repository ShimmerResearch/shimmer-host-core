// The link, as bindings/HOST.md defines it in every binding: a byte link to one device, which
// `ShimmerSession` drives the protocol over, and the Bluetooth module's update channel beside it.
// Also the services every BLE link finds, by their UUIDs.

import 'dart:typed_data';

import 'if820_update.dart';

/// A byte link to one device: all a `ShimmerSession` needs from a transport, as bindings/HOST.md
/// defines a link in every binding. It moves bytes and does no protocol work. The session opens it.
abstract interface class Link {
  /// The device's name, for showing; its id if it gave none.
  String get name;

  /// What the link is, for showing (bindings/CAPTURE.md's Link figure): `BLE, MTU 515`,
  /// `Classic, /dev/cu.X`, `Recorded`.
  String get description;

  /// Connects, and completes once the link can carry bytes, or fails saying why; it gives up after
  /// its own time. Called once: a link is not reopened. From then on [onBytes] gets every byte the
  /// device sends, in order, in chunks of any size; and [onLost] is called once if the link ends
  /// without [close] (the device out of range, the radio off), never after it.
  Future<void> open(void Function(Uint8List bytes) onBytes, void Function(String reason) onLost);

  /// Sends one write, and completes once the platform has taken it; the session makes them one at
  /// a time, in order. A write that fails is a lost link.
  Future<void> write(Uint8List bytes);

  /// Ends the link; `onLost` is not called. Closing again does nothing.
  Future<void> close();

  /// The Bluetooth module's update channel on the same device, for a Shimmer3R over BLE; null for
  /// a link without one.
  UpdateChannel? moduleUpdate();
}

/// A Shimmer3R's Bluetooth module update channel: Infineon's OTA firmware upgrade service, beside
/// the serial service on the same BLE connection (bindings/HOST.md). It only reaches the service;
/// `ShimmerSession.updateModule` runs the library's update over it.
abstract interface class UpdateChannel {
  /// Finds either service, its control point and data characteristic, and subscribes to the
  /// control point: completes with the service, or fails with an [UpdateChannelException]. From
  /// then on [onStatus] gets each status byte, in order, and [onLost] is called once if the
  /// connection ends without [drop] or [close].
  Future<If820Service> open(void Function(int status) onStatus, void Function() onLost);

  /// Writes with response to the data characteristic, or else the control point; completes once
  /// the module has taken it.
  Future<void> write(bool toData, Uint8List bytes);

  /// Disconnects the device: the link is lost at the update's asking.
  void drop();

  /// Connects to the same device again and opens the channel as [open] did.
  Future<If820Service> reconnect();

  /// Unsubscribes and leaves the connection as it is; nothing from it is passed on afterwards.
  Future<void> close();
}

/// Why an update channel did not open: [transient] for the link's trouble, worth another try, not
/// for a device that has no update service.
final class UpdateChannelException implements Exception {
  const UpdateChannelException(this.message, {required this.transient});
  final String message;
  final bool transient;

  @override
  String toString() => message;
}

/// The device's serial service over BLE.
final class GattProfile {
  const GattProfile({required this.service, required this.write, required this.notify, this.flow, this.maxWrite});
  final String service;

  /// Host to device, write without response.
  final String write;

  /// Device to host, notify.
  final String notify;

  /// The Shimmer3R's RX flow characteristic, subscribed to as well, best effort.
  final String? flow;

  /// The most bytes the module takes in one write, where that is less than the link carries; null
  /// for no limit of its own.
  final int? maxWrite;
}

/// The most bytes a host writes to a Shimmer3R's IF820 at once (bindings/HOST.md). Its module
/// firmware v1.4.16.16, on every Shimmer3R shipped, never answers a write of 64 bytes or more: the
/// command goes unacknowledged and that connection answers nothing more. 20 is what every link
/// carries.
const shimmer3rMaxWrite = 20;

/// Shimmer3R, IF820 CYSPP: CA102 offers notify and write without response, and carries both
/// directions. Writes go in pieces of at most [shimmer3rMaxWrite] bytes.
const shimmer3rGatt = GattProfile(
  service: '65333333-a115-11e2-9e9a-0800200ca100',
  write: '65333333-a115-11e2-9e9a-0800200ca102',
  notify: '65333333-a115-11e2-9e9a-0800200ca102',
  flow: '65333333-a115-11e2-9e9a-0800200ca103',
  maxWrite: shimmer3rMaxWrite,
);

/// The most bytes one write without response carries on a link of [mtu] to a device with
/// [profile]: the ATT payload of the MTU, at least 20, and no more than the module takes.
int gattWritePiece(int mtu, GattProfile profile) {
  final carried = mtu - 3 > 20 ? mtu - 3 : 20;
  final most = profile.maxWrite;
  return most != null && most < carried ? most : carried;
}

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

/// A Shimmer3R's Bluetooth module update services (Infineon's OTA firmware upgrade, and the same
/// for signed images), with their control point and data characteristic. Neither is advertised.
abstract final class If820UpdateGatt {
  static const service = 'ae5d1e47-5c13-43a0-8635-82ad38a1381f';
  static const secureService = 'c7261110-f425-447a-a1bd-9d7246768bd8';
  static const controlPoint = 'a3dd50bf-f7a7-4e99-838e-570a086c661b';
  static const data = 'a2e86c7a-d961-4091-b74f-2409e72efe26';
}
