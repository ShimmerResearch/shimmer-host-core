// The link, as bindings/HOST.md defines it in every binding: a byte link to one device, which
// `ShimmerSession` drives the protocol over, and the Bluetooth module's update channel beside it.
// A Shimmer3's and Shimmer3R's BLE services, by their UUIDs, are LogAndStream's
// (logandstream/ble.dart), and the module update's are the IF820's (if820/if820_update.dart).

import 'dart:typed_data';

import 'if820/if820_update.dart';

/// A byte link to one device: all a `ShimmerSession` needs from a transport, as bindings/HOST.md
/// defines a link in every binding. It moves bytes and does no protocol work. The session opens it.
/// A link that says whether a session keeps it awake while it is quiet
/// ([LogAndStreamProtocol.keepAlive]). A link that is not one is kept awake, as a byte stream
/// (Bluetooth Classic, USB) needs: it slows when left quiet. BLE does not, and its `BleLink` says
/// false.
abstract interface class KeepAliveLink {
  /// Whether the session keeps this link awake while it is quiet.
  bool get keepAlive;
}

/// A link that says whether a session has a Shimmer3R's first command wait for the link's quiet
/// spell ([LogAndStreamProtocol.firstStreamQuiet]). A link that is not one does not wait. A BLE
/// link on macOS says true: macOS reads the device's name by itself, and a Shimmer3R that is
/// busy often never answers it.
abstract interface class FirstStreamQuietLink {
  /// Whether a Shimmer3R's first command on this link waits for the quiet spell.
  bool get firstStreamQuiet;
}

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
