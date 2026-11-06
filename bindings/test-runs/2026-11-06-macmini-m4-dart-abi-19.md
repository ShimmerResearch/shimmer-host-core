# The Dart binding at C ABI 19: every trace, and CI's Dart and Flutter jobs

The Dart binding was at C ABI 16 ([the ABI 19 run](2026-11-06-macmini-m4-abi-19.md)). This
brings it to 19:
- `native.dart` regenerated from the header, and an ABI check;
- `DockProtocol` (17), `SmartDockProtocol` (18), `SdSession` and `FactoryTestReport` (19);
- `startStreamingAndLogging` and `stopStreamingAndLogging` (19);
- the six new event kinds;
- the replay of the 57 traces it used to leave out.

- **When:** 2026-11-06
- **Commit:** the change that adds this file, on `DEV-1134_abi19_macos` (`6eb9ce7`, on `cf8bdff`, main)
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:**
  - Dart 3.13.7, Flutter 3.47.9, Rust 1.99.0, Xcode 26.6 (ffigen's libclang)
  - `code_assets` 2.2.0, as a fresh `pub get` resolves it: `pubspec.lock` is not committed
- **Units:** none

| What | Command | Result |
|---|---|---|
| Dart: analyze, as CI runs it | `dart analyze --fatal-infos` in `bindings/dart` | no issues. The nested Flutter packages are now excluded, and the build hook no longer uses `targetVersion`, which `code_assets` 2.2.0 deprecates |
| Dart: ffigen | `dart run tool/ffigen.dart`, then compare `lib/src/native.dart` | the same as committed, at ABI 19 |
| Dart: the tests | `dart test` | **301 passed:** every one of the 248 traces replayed identically, the 57 it used to leave out among them (24 dock, 21 base, 3 SD session, 7 factory report, 2 streaming and logging), plus 9 new API tests (`test/abi_17_to_19_test.dart`) |
| Flutter: the BLE link | `flutter analyze --fatal-infos` in `bindings/dart/ble` | no issues |
| Flutter: Shimmer Capture | `flutter analyze --fatal-infos`, `flutter test` in `bindings/dart/capture` | no issues; 3 passed |

**Not here:**
- **A USB link and a dock session for Dart.** The binding has the protocols; a host drives `DockProtocol` over a serial port of its own.
- **Anything against a unit.**
- **Dart on Windows, Linux, iOS or Android.**
