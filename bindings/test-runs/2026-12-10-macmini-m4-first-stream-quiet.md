# C ABI 40, a Shimmer3R's first stream waits for the link's quiet spell: every binding on a Mac, and the Swift BLE HIL on a Shimmer3R

- **When:** 2026-12-10
- **Commit:** `f398e413` (main), with the change that adds this file
- **Where:** macmini-m4, macOS Version 26.6.2 (Build 25G83)
- **Toolchains:** the library 0.1.0 (ABI 40); Rust 1.99.0, Xcode 26.6 (Swift 6.3.3), OpenJDK
  21.0.13, .NET 10.0.403, Python 3.13.14 (bleak 3.1.0), Node 26.13.0, Dart 3.13.7, Flutter 3.47.9
- **Units:** Shimmer3R-EB67: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 256 Hz

## What changed

`set_first_stream_quiet` (C ABI 40, off by default): with it on, the first stream, or data-rate
test, of a Shimmer3R's link is written once the host has written nothing to the unit for 2.5 s. It
is a way round DEV-1622 from the host: macOS reads a connected device's name by itself shortly
after the app's writes stop, a Shimmer3R that is streaming hard often never answers it, and no
write leaves the Mac afterwards. Each binding's BLE link turns it on on a Mac and nowhere else
(`bindings/HOST.md`).

## No hardware

| What | Result |
|---|---|
| The core, the traces and the C ABI: `cargo test --release` | passed, 1,996 |
| The WebAssembly build, and `node conformance/run_traces.mjs` | passed: 401 of 401 traces and 9 of 9 Verisense vector files, at ABI 40 |
| Swift: `swift test` in `bindings/swift`, on the XCFramework built here | passed, 85 |
| Swift Capture: `swift test` in `bindings/swift/examples/Capture` | passed, 31 |
| The Swift HIL runners: `swift build -c release` in `hil/swift-ble`, `hil/swift-usb`, `hil/swift-classic` | all three build |
| Python: `python -m pytest` in `bindings/python` | passed, 688; 7 skipped |
| The Python HIL with no rig file: `python -m pytest hil` | passed, 68; 9 skipped |
| Java: `./gradlew test` in `bindings/java` | passed, 540 |
| C#: `dotnet test` in `bindings/csharp`, the binding's tests | passed, 516 |
| C# Capture's tests, in the same run | **failed**, 54 of 55: `SdCardTests.ACardPathThatWouldLeaveTheChosenFolderMakesNothing` (`Assert.Contains`, sub-string not found). It fails the same way on main at `f398e413` on this Mac, without this change. Its UI tests passed, 7 |
| TypeScript: `npm test` and `npm run typecheck` in `bindings/typescript` | passed, 634; the typecheck clean |
| React Native, the package's tests under Node: `npm test` in `bindings/typescript/react-native` | passed, 71; `cpp/NativeCoreFunctions.cpp` regenerated, 534 functions |
| React Native, the example app: `npm run typecheck` | clean |
| React Native, the example app on the iOS Simulator (iPhone 17 Pro, iOS 26.5), release build: `sh scripts/replay-ios.sh` | **failed**, 535 of 536 files: the app builds with the native module's new `onMac`, loads it, and replays every `first_stream_quiet_*` trace and the Capture check's 79 steps; 521 of 534 core functions called. `timeline_host_with_a_missed_wrap.trace` (C ABI 37's) differs at line 116 in the sign bit of its NaNs, `fff8000000000000` for `7ff8000000000000`: how the app's JavaScript engine gives a NaN's bits, and not this change's. React Native had not run on iOS since C ABI 21 |
| React Native, the example app for a Mac ("Designed for iPad"), release build with `xcodebuild` | builds and signs; not run (below) |
| Dart: `dart analyze --fatal-infos` and `dart test` in `bindings/dart` | no issues; passed, 531 |
| Flutter, the BLE link: `flutter analyze --fatal-infos` in `bindings/dart/ble` | no issues |
| Flutter Capture: `flutter analyze --fatal-infos` and `flutter test` in `bindings/dart/capture` | no issues; passed, 27 |

## The Swift BLE HIL on Shimmer3R-EB67, with the wait on

The quick group (`smoke.quick`, `stream.rest`, `stream.in_stream`, `link.data_rate`,
`link.start_on_connected`, `link.reconnect_loop`), run three times in full, each item on fresh
links, about 30 links in all. The runner turns the wait on from `BleLink.firstStreamQuiet`.

| Run | Result |
|---|---|
| 1 | 6 of 6 passed |
| 2 | 6 of 6 passed |
| 3 | 6 of 6 passed |

Without the wait, the same unit, firmware and Mac failed 4 of the 6 in every run earlier the same
day, each at a stop that was never acknowledged
([run](2026-12-10-macmini-m4-hil-swift.md)). These three runs were made on the core and the Swift
binding as they are in this change, before the other bindings were brought to ABI 40; the core and
the Swift code did not change after them.

## Not run, and why

- **A Shimmer3 on hardware.** Shimmer3-BE69 was not found in three scans: it had stopped
  advertising, and its battery read 3.26 V in the run before. That a Shimmer3 is never held is
  covered by the core's test and its trace (`first_stream_quiet_shimmer3`), not on a unit.
- **The wait through any binding's link but Swift's, on a unit.** Python's, Flutter's, the web
  page's and React Native's links turn it on by the same rule, and their tests above cover the
  rule, not a unit.
- **The detection of a Mac in a browser, in a browser.** `onMac` is tested on the values Chrome
  gives, under Node.
- **React Native's HIL on a Mac, on a unit.** The example app was built for the Mac with
  `xcodebuild`, which makes an iOS app macOS will not launch as it is: Xcode installs it in a
  wrapper when it runs it. A copy wrapped by hand was refused by macOS as damaged, so the app did
  not run, and it takes Xcode's Run on "My Mac (Designed for iPad)". So that `onMac()` is true on
  a Mac is by the platform's documentation of `isiOSAppOnMac`, not seen here. On the Simulator it
  is false, and the app ran as before.
- **React Native on an iPhone or iPad, and on Android.**
- **iOS and Android.** The wait is off there, and whether they need it has not been measured.
- **The Swift USB and Classic HIL runners on a unit**, and the iOS Simulator's tests.
- **Android's tests** (no emulator here), and anything on Windows or Linux.
