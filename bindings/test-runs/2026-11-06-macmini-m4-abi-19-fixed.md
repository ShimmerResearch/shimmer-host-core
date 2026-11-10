# C ABI 19 on macOS, fixed: Swift and Flutter pass

The fixes for what [the ABI 19 run](2026-11-06-macmini-m4-abi-19.md) found, and the suites that
failed there, run again.

- **When:** 2026-11-06
- **Commit:** the change that adds this file, on `cf8bdff` (main)
- **Where:** a Mac mini (Apple M4), macOS 26.6.2; the iPhone 17 Pro Simulator on iOS 26.5
- **Toolchains:** as in that run: Xcode 26.6 (Swift 6.3.3), Flutter 3.47.9
- **Units:** none

## The fixes

| Finding | Fix |
|---|---|
| The Swift binding's tests did not compile: `FactoryTestReport.FailedTest` had no public initializer | `public init(number:test:)` |
| The same: `TraceReplayTests.swift:498` typed `[Any]` | `let values: [Double]`, as the line above it has |
| Once they compiled, `aFactoryTestEndsWithItsReport` failed: it still expected `start_factory_test` to write the test (`A8 02`) at once | it expects the status read (`72`) first, then the test once an idle status comes back, as #87 made the protocol do and as Dart's test already had it |
| `hil/swift-ble` did not compile: `?? item.id != …` parsed as `(… ?? item.id) != …` | `?? (item.id != "config.sampling_rate")` |
| Swift Capture's and Flutter Capture's copies of `factory_test_leds`, `factory_test_chips_pass` and `factory_test_everything_fail` were stale | taken again from `conformance/traces`. Every copy in both apps now equals its original |
| Flutter Capture's `lib/hil.dart:64` failed `flutter analyze`: an unnecessary `!` | removed (the local is promoted already) |

## The suites, run again

| What | Command | Result |
|---|---|---|
| Swift: the binding's tests, on macOS | `swift test` | 37 passed |
| Swift: the binding's tests, on the iOS Simulator | `xcodebuild test -scheme ShimmerLogAndStream-Package` | 32 passed |
| Swift Capture's check | `swift test` in `examples/Capture` | 16 passed |
| Swift HIL, BLE | `swift build -c release` in `hil/swift-ble` | builds |
| Flutter Capture | `flutter analyze --fatal-infos`, `flutter test` | no issues; 3 passed |

**Not taken up here:**
- **The Dart binding's `native.dart` is still at ABI 16.** Bringing it to 19 is the dock, the multi-slot base and ABI 19's calls in Dart. It is work of its own.
- **`dart analyze` from `bindings/dart` still walks into the Flutter packages.**
- **`lib/hil.dart` is not as `dart format` would write it** (an `addAll` call near line 98). That predates this change, and CI does not check it.
