# shimmer-logandstream for Dart and Flutter

The Shimmer LogAndStream protocol (every LogAndStream release on a Shimmer3 or Shimmer3R), the device
model behind it, and a Verisense's messages, configuration and data, from the shimmer-logandstream
library. It is the same implementation every other language uses, called through its C ABI
(`include/shimmer_logandstream.h`) with `dart:ffi`. It is a plain Dart package, so a Flutter app
and a Dart command-line program use it the same way.

Every call through C ABI 19 is here, and every conformance trace and Verisense vector file replays
identically, but C ABI 20's: the dock protocol (C ABI 17, `DockProtocol`), a multi-slot dock's own
protocol (C ABI 18, `SmartDockProtocol`, the Base6 and the Base15), and SD sessions (`SdSession`),
the factory test report read test by test (`FactoryTestReport`) and streaming and logging together
(C ABI 19). C ABI 20's calls are to come in this binding: a Verisense's session
(`verisense_session_*`, `verisense_connect_retry_*`), its firmware update (`verisense_dfu_*`, the
WRITE_DFU_MODE request and `verisense_usb_dfu_refused`), its calibration blob
(`verisense_calibration_*`, `verisense_stream_set_calibration`, `verisense_files_set_calibration`)
and its factory test report (`verisense_factory_test_report_parse`); and C ABI 21's: the link's
checksum mode (`set_crc_mode`, `crc_mode`, `crc_failures`), the calibration dump applied again
(`update_calibration_dump`), memory by address (`read_configuration_memory`,
`write_configuration_memory`, `read_expansion_board_memory`, `write_expansion_board_memory`,
`memory_read`, `memory_read_values`), the dock's clock set time, board identity and bootloader entry
(`dock_read_clock_set_time`, `dock_clock_set_time`, `dock_write_expansion_board_id`,
`dock_enter_bootloader`), and a Shimmer3 before LogAndStream v0.5.4 configured by its setting
commands (`configure`, `config_new_from_older_device`). They come with `lib/src/native.dart`
regenerated from the header by `tool/ffigen.dart`, and the replay of their traces
(`verisense_session_*`, `verisense_dfu_*`, `factory_report_verisense_*`, `crc_mode_*`,
`calibration_dump_applied_again*`, `memory_*`, `older_configuration_*`, `dock_clock_set_time_*`,
`dock_bootloader_*`) and Verisense vectors (`firmware_update`, `calibration`). Until it is
regenerated, `native.dart`'s `SHIMMER_LOGANDSTREAM_ABI_VERSION` is 21, set by hand as ffigen sets
it from the header, so the binding loads the library; the calls it binds are C ABI 19's, which C
ABI 20 and 21 keep unchanged. C ABI 21's one change to them is the library's, and here already: on
a Shimmer3 before LogAndStream v0.5.4, `setSamplingRate`, `writeConfiguration` and
`writeExgRegisters` write by the settings' own commands. It also has the link and session `bindings/HOST.md` defines: `Link`, `TraceSensor`
(the recorded sensor) and `ShimmerSession`, whose commands return futures. Beside it:

| Path | What it is |
|---|---|
| `ble/` | A BLE link for Flutter apps (`shimmer_logandstream_ble`), over universal_ble, with the Shimmer3R's module update channel |
| `capture/` | Shimmer Capture in Flutter (`bindings/CAPTURE.md`), for macOS, Windows, Linux, iOS and Android |

Where the build hook has been checked in a Flutter app (Flutter 3.47.9, on macOS, by hand): the
core built, bundled and called in a macOS app, and in an Android app (arm64 and x86_64 in the APK)
on an Android 16 arm64 emulator. Not yet on iOS, a device, Windows or Linux apps; `dart test` runs
in CI on Windows, macOS and Linux.

## Building

Nothing to build by hand. The package has a build hook (`hook/build.dart`) that compiles the core,
two directories up, with cargo for whatever the app is built for. `dart test`, `dart run`,
`flutter run` and `flutter build` all run the hook and bundle the library with the app. The hook
needs:

- rustup, with the toolchain `rust-toolchain.toml` pins, which cargo installs on first use;
- the Rust target for each platform: `rustup target add aarch64-apple-ios aarch64-apple-ios-sim`
  for iOS, `aarch64-linux-android armv7-linux-androideabi x86_64-linux-android` for Android;
- for Android, Flutter's NDK, whose clang the hook links with.

It needs Dart 3.10 or later (Flutter 3.38 or later), the first with build hooks.

```
cd bindings/dart
dart test          # replays every trace and Verisense vector file, and tests the API
```

An app depends on it by its path, or by git with the package's path. Because the hook builds the
core from this checkout, the package is not published to pub.dev.

```yaml
dependencies:
  shimmer_logandstream:
    path: ../shimmer-logandstream/bindings/dart
```

## Using it

The host owns the transport (a BLE plugin, say) and the clocks. The protocol only turns calls into
bytes to write and events to deliver:

```dart
import 'package:shimmer_logandstream/shimmer_logandstream.dart';

final p = LogAndStreamProtocol();
var out = p.connect();                     // once the link is open
out = p.receive(notification);             // every chunk of bytes from the device, in order
final deadline = p.nextDeadline;
if (deadline != null && monotonicMs() >= deadline) {
  out = p.tick();
}
for (final write in out.writes) {          // send each to the device, in order
  await rx.write(write, withoutResponse: true);
}
for (final e in out.events) {              // then deliver the events
  if (e.type == EventType.sample) {
    final ax = p.channelIndex('Accel_LN_X');
    if (ax != null) print(e.values[ax]);
  }
}
```

Every call takes the time on two clocks, `monotonicMs` (timeouts) and `wallMs` (the device's clock,
the samples' PC timestamps), and both default to now. Each call returns an `Output`. Ignoring one
means the device never gets bytes it needed. A protocol serves one link from one isolate, and is
synchronous: each call returns at once, with no I/O.

A device's configuration is edited with `Configuration`, as the Java driver changes it, then
written:

```dart
final c = p.editConfiguration();           // once READY; or Configuration(bytes, identity)
if (c != null) {
  c.set('gsr_range', 1);
  final notes = c.setSensorEnabled('gsr', true);   // what else the driver's rules changed
  out = p.writeConfiguration(c.bytes);
}
```

SD data files are read with `SdDataFile`, in chunks of any size. A file this library does not read
throws `SdDataFileException`. A Shimmer3R's Bluetooth module is updated with `If820Update`, and a
Verisense is spoken to with `VerisenseMessages`, `VerisenseOperationalConfig`,
`VerisenseDataStream` and `VerisenseDataFile`.

Calls throw a `LogAndStreamException`: `Refused` (a configuration change refused, with the core's
reason), `InvalidArgument` (an argument it cannot pass on), or `InternalFailure` (the core failing).
A protocol failure (a timeout, an unsupported device) is not thrown. It is an ERROR event and the
FAILED state, as in every binding.

Each object holds native memory, freed when it is garbage collected, or at once with `dispose()`.

## The session

`ShimmerSession` hosts the protocol over any `Link`. It drives the protocol from the link's bytes and
its own timers, and returns each command's result as a future:

```dart
final session = ShimmerSession(link, onSample: (values, s) => ..., onEnded: (why, s) => ...);
await session.start();                         // opens the link, then the handshake; READY
await session.startStreaming();
final battery = await session.readBattery();   // also while streaming
await session.stopStreaming();
await session.close();
```

A command that cannot finish fails with a `SessionException` saying why. That covers a lost link, a
failed protocol, and a timeout. `TraceSensor` is a link that answers from the conformance traces,
for trying a host with no hardware. The BLE link for Flutter is `ble/`.

## The C ABI in Dart

`lib/src/native.dart` is the header's declarations as `@Native` functions, generated by
`tool/ffigen.dart` (ffigen, with Xcode's libclang on macOS). Run it again whenever the header
changes; CI fails if the file differs from what it generates. The build hook names its library
after that file, so the functions find the core without naming it.

The binding is at C ABI 19 (`bindingAbiVersion`), and refuses a library of any other version: each
class that makes a handle in the core checks it first. Beside `LogAndStreamProtocol`,
`SdDataFile`, `If820Update` and the Verisense classes, it has:

- `DockProtocol`, the dock protocol over a Shimmer3R's USB-C port or a Shimmer3's dock (C ABI 17):
  the device's identity, battery, clock, configuration, expansion board memory and names, the
  Bluetooth module's version and the factory test;
- `SmartDockProtocol`, a multi-slot base's command port (Base6, Base15; C ABI 18): its occupancy,
  the slot routed, a slot selected with or without its SD card;
- `SdSession`, a session's SD files read as one recording, and `FactoryTestReport`, a factory test's
  report read test by test (C ABI 19);
- `startStreamingAndLogging` and `stopStreamingAndLogging` on `LogAndStreamProtocol` (C ABI 19).

There is no USB link or dock session for Dart yet: a host drives `DockProtocol` over a serial port
of its own.

## Tests

`test/traces_test.dart` replays every conformance trace (`conformance/`) through the binding, each a
case of its own, and must reproduce every line. `test/verisense_vectors_test.dart` does the same for
the Verisense vectors. `test/api_test.dart` and `test/abi_17_to_19_test.dart` check what they
do not, as the Swift and Python bindings' tests do. CI runs them on Windows, macOS and Linux.
