# Shimmer Capture (Swift and Flutter): the ExG card, written; the Flutter half run 2026-12-08

**When:** 2026-12-02. **Commit:** the `DEV-1542_swift_dart_capture_exg` branch on `main` at
`a5fc8bd`. **Machine:** a Windows 11 laptop. **Hardware:** none.

**Nothing in this record was compiled or run.** The laptop has no Xcode, no Swift toolchain and no
Dart or Flutter SDK. The code was written against the bindings' sources and the TypeScript app's
card (`bindings/typescript/examples/capture/app.js`), and needs a run on macOS (`swift test` in
`bindings/swift/examples/Capture`, and the app opened) and a Flutter run (`flutter analyze
--fatal-infos` and `flutter test` in `bindings/dart/capture`) before any of it counts as tested.
`TESTED.md` is unchanged.

## What was written

In both apps, as `bindings/CAPTURE.md` ("The configuration", "The ExG card") and the TypeScript app
have it:

- **The ExG card** on a board with ExG (`exgModes` not empty), in place of the ExG sensors: Off and
  the board's modes, three unipolar inputs among them (custom only while the chips hold it), picked
  one at a time with `setExgMode`; what the chips hold (`exgMode`), with any ExG mode the library holds
  and its reason; the gain and resolution up front; under Advanced (a SwiftUI `DisclosureGroup`, a
  Flutter `ExpansionTile`) the rest of the library's `exg_*` settings and chip 1's and chip 2's
  register banks (configuration bytes 10-19 and 20-29) as editable hex. A bank edit makes a new
  configuration from the edited bytes and the device's identity (`Configuration(_:device:)`,
  `Configuration(bytes, identity)`), with the event channel's and audio's settings where the device
  said it has them; text that is not 10 bytes of hex is refused with why and changes nothing. The
  settings list leaves `exg_*` to the card.
- **Held sensors and settings:** the sensors of the layout the board does not carry, greyed with
  `sensorUnavailable`'s reason; the event channel's, audio and TCXO settings the library holds
  back, with `settingGate`'s.
- **Rate rows:** each of `rateRows` as "Gyroscope: 256 Hz, keeps up with the 51.2 Hz stream".
- **The calibration warning:** `calibrationWarnings` logged once per connection and shown on the
  calibration view.

The pure logic is in `bindings/swift/examples/Capture/Sources/CaptureKit/ExgCard.swift` and
`bindings/dart/capture/lib/kit/exg_card.dart`, the views in `CaptureUI/CaptureView.swift` and
`lib/ui/views/configure_view.dart` and `calibration_view.dart`.

## Tests written, not run

| Suite | Command | Result |
|---|---|---|
| Shimmer Capture (Swift), CaptureKitTests | `swift test` in `bindings/swift/examples/Capture` | **Not run.** Added `theExgCardOnTheRecordedSensorTakenAsAnSr47Board`, `anExgBankIsTenBytesOfHex`, `aRateRowReadsAsTheTypeScriptAppWritesIt` |
| Shimmer Capture (Flutter) | `flutter analyze --fatal-infos && flutter test` in `bindings/dart/capture` | **Not run.** Added `test/exg_card_test.dart` |

What the tests expect, on the recorded sensor's configuration taken as an SR47-8-1 board's: the
modes Off, ECG, EMG, Test signal, Respiration and Three unipolar inputs; the gain and resolution
up front, the rate, reference electrode and respiration settings under Advanced, none of them in
the list; ECG, then EMG with ECG off; three unipolar inputs picked, held, custom still not offered,
its reference Fixed Potential of Fixed Potential and Inverse of Ch1+Ch2, lead-off under Advanced;
the test signal's banks with 0x15 at bytes 3 and 4 of each and gain "1"; chip 1's
bank with 0x05 at bytes 3 and 4 giving gain "6", the configuration it was made from unchanged; a
bank of "zz" refused, changing nothing; Off turning the ExG sensors off. On the recording's own
board (GSR+): no card, ECG held with the SR48 and SR47 boards named, the TCXO held.

## 2026-12-07: three unipolar inputs offered

As the other Capture apps have done since #215 (DEV-1684), both cards now offer three unipolar
inputs, as Consensys's ECG/EMG tile does: `exgHeldOnly` is custom alone in each. The test above
expects it in the modes, and picks it. Still written on Windows, and not compiled or run.

## 2026-12-08: the Flutter half run on Windows

The branch with `main` at `6b56f118` (C ABI 39) merged, on a Windows 11 laptop with Flutter 3.50.2
(Dart 3.14.2) and no hardware. This is the first compile and run of the Flutter card. The Swift
half is still not compiled or run.

| Suite | Command | Result |
|---|---|---|
| Shimmer Capture (Flutter) | `flutter test` in `bindings/dart/capture` | **Passed**, 27 of 27, `test/exg_card_test.dart` among them |
| Shimmer Capture (Flutter) | `flutter analyze --fatal-infos` in `bindings/dart/capture` | **12 infos, no warnings or errors.** Every one is `deprecated_member_use` of `package:flutter/material.dart`, which Flutter deprecated after 3.47, in the 11 files of the app and one test that import it. None is in the card's own logic |
| Dart binding | `dart test` in `bindings/dart` | **Passed**, 517 of 517 |

The core was built first with `cargo build --lib --release` into the build hook's own target
folder, from a Visual Studio Build Tools prompt: the hook's own build picked a Visual Studio
install without the static C runtime and could not link.

What the run found, and what was fixed for it:

- **The Dart binding did not compile.** `ShimmerSession`'s constructor read `keepAlive` from a
  `Link` it had tested as a `KeepAliveLink`, and Dart does not promote a variable to an interface
  its type does not extend. The link is now tested as an `Object`. It had been so since C ABI 38,
  which was written on Windows and not compiled.
- **The apps' copies of the recorded traces were stale**, 17 of the Flutter app's 19 and 5 of the
  Swift app's, so the test that compares them with `conformance/traces` failed. They are copied
  again.
- **On Windows the copies were checked out with CRLF**, and the same test failed on the first line.
  `.gitattributes` now holds both apps' copies at LF, as it holds `conformance/`.
- **The window test's wait for READY and its probes was 4 s, and the connection took 4.1 s.** The
  wait is now 8 s at most; it still ends as soon as the device is ready.

Not run: the Swift app and binding (no Mac here), `flutter build` of the app for any platform, the
app opened by hand, and anything on a unit.

## Not run

- The Swift app: no compile or test. The Flutter app was analyzed and tested on 2026-12-08, above.
- A real ExG board, streaming in any ExG mode, and Write of an ExG configuration to a unit.
