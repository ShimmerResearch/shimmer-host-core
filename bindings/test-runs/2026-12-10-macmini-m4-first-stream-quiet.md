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
| React Native, the example app for a Mac ("Designed for iPad"), release build with `xcodebuild` | builds and signs; macOS does not launch that build as it is, so the Mac run below was Xcode's |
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

## React Native's HIL on the Mac, on Shimmer3R-EB67, with the wait on

The example app run by Xcode on "My Mac (Designed for iPad)", a debug build served by Metro, and
its HIL mode opened with `open -b shimmerresearch.hostcorereactnative.example
"hostcore://hil?unit=Shimmer3R-EB67"`. The app logged `on a Mac: yes`, from the native module's
`onMac()`, so its `BlePlxLink` had the wait on. Two runs, one after the other, each of the five
items the React Native runner covers, on fresh links, 256 Hz, LogAndStream v1.01.031:

| Item | Run 1 | Run 2 |
|---|---|---|
| `smoke.quick` | passed: 1249 samples, 0 missing; stop returned READY | passed |
| `stream.rest` | passed: 5089 samples, 0 missing, longest silence 58 ms | passed: 5093 samples, 0 missing, longest silence 107 ms |
| `stream.in_stream` | passed: 2532 samples, 0 missing | passed: 2532 samples, 0 missing |
| `link.data_rate` | passed: 31.36 KiB/s, 32119 packets, 0 missing | passed: 31.23 KiB/s, 32060 packets, 0 missing |
| `link.reconnect_loop` | passed: 5 cycles, each 1249 or 1250 samples, 0 missing | passed: 5 cycles |

10 of 10, about 18 fresh links. Not covered by this runner: `link.start_on_connected` and
`stream.in_stream_overlap` (not yet in it), `config.sampling_rate` and `stream.rollover` (opt-in),
`classic.idle_start` (no Classic link). The same app was not run without the wait, so the
comparison is with the Swift and Python links on this unit and Mac earlier the same day, which
lost a stop on one link in four and one in two.

It showed one thing in the example app, fixed in this change: on a Mac the link the app is opened
with arrives after launch, and the app read only the link it was launched with, so it opened as
Capture. `App.tsx` now takes a test or HIL link that arrives later.

## Not run, and why

- **A Shimmer3 on hardware.** Shimmer3-BE69 was not found in three scans: it had stopped
  advertising, and its battery read 3.26 V in the run before. That a Shimmer3 is never held is
  covered by the core's test and its trace (`first_stream_quiet_shimmer3`), not on a unit.
- **The wait through Python's, Flutter's and the web page's links, on a unit.** They turn it on
  by the same rule as Swift's and React Native's, and their tests above cover the rule, not a
  unit.
- **The detection of a Mac in a browser, in a browser.** `onMac` is tested on the values Chrome
  gives, under Node.
- **React Native on an iPhone or iPad, and on Android.**
- **iOS and Android.** The wait is off there, and whether they need it has not been measured.
- **The Swift USB and Classic HIL runners on a unit**, and the iOS Simulator's tests.
- **Android's tests** (no emulator here), and anything on Windows or Linux.

## 2026-12-14: after the review's fixes

Four fixes from the review of the PR, on the same Mac and toolchains: the example app ignores a
test or HIL link once a run has started; `onMac` in a browser no longer takes an iPad's
`MacIntel` (with a touch screen) for a Mac; a command's pause no longer shortens a held start
(`held_until` takes the later of the two); and two formatting fixes in `src/protocol.rs`.

| What | Result |
|---|---|
| `cargo test --release` | passed, 1,996; no trace changed |
| `node conformance/run_traces.mjs` | 401 of 401 traces, 9 of 9 Verisense vector files |
| TypeScript: `npm test` and `npm run typecheck` | passed, 635 in two runs, typecheck clean. A run before them had one failure, which was not identified and did not come back |
| React Native: the package's `npm test`, and the example's `npm run typecheck` | passed, 71; typecheck clean |

Not run again: the other bindings (none of their code changed), and the React Native app on the
Mac or the Simulator.
