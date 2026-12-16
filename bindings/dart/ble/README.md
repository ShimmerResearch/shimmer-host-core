# shimmer-host-core BLE link, for Flutter

A BLE link for the Dart binding (`bindings/dart`), over
[universal_ble](https://pub.dev/packages/universal_ble): macOS, iOS, Android, Windows and Linux. It
meets the link `bindings/HOST.md` defines in every binding, so `ShimmerSession` runs over it as over
the recorded sensor.

- `BleScanner` lists the Shimmers in range by `bindings/HOST.md`'s rule (`isShimmer`: a name
  starting `Shimmer` or `S3BLE`, a Shimmer3's stock BLE name, or the Shimmer3R's advertised service),
  after asking for the platform's Bluetooth permissions. It sets no platform filter, which would hide
  a Shimmer3.
- `BleLink` connects to one and finds its serial service among those it offers: the Shimmer3R's
  IF820 CYSPP (and its RX flow characteristic, best effort) or the Shimmer3's RN4678 transparent
  UART. It asks for an MTU of 515 and cuts each write to the ATT payload of the MTU it gets, written
  without response, the pieces of two writes never interleaved. A connection that fails while it
  settles is tried again, three times in all.
- On a Shimmer3R, `moduleUpdate()` reaches the Bluetooth module's update service (Infineon's OTA
  service, plain or secure) on the same connection, for `ShimmerSession.updateModule`.

```dart
import 'package:shimmer_host_core/logandstream.dart';   // ShimmerSession
import 'package:shimmer_host_core_ble/shimmer_host_core_ble.dart';

final scanner = BleScanner();
await BleScanner.ready();
await scanner.start((found) => print('${found.name} ${found.id}'));
// ...
final session = ShimmerSession(BleLink(id, name: name), onSample: (values, s) => ...);
await session.start();
```

An app that uses it says why in its platform's files: `NSBluetoothAlwaysUsageDescription` in
`Info.plist` (macOS and iOS), the `com.apple.security.device.bluetooth` entitlement on macOS, and
`BLUETOOTH_SCAN` and `BLUETOOTH_CONNECT` in Android's manifest. Shimmer Capture (`../capture`) has
them all.

**Not tested on a unit yet.** The link is built to HOST.md's rules and runs in Shimmer Capture, but
it has not yet been run against a real Shimmer3 or Shimmer3R.
