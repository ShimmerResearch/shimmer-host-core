# The Dart binding brought up to C ABI 21, on macOS, no hardware

At C ABI 20 and 21 (#91, #99), the Dart binding's `native.dart` had its version constant set to 21
by hand, but bound only C ABI 19's calls: 94 functions short of the header, so CI's ffigen check
would fail, and nine kinds of trace and two Verisense vector files were left out of its replay.
This change binds them all.

- **When:** 2026-11-11
- **Commit:** `ea5f36b` (main), with the change that adds this file
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** Rust 1.99.0; Dart 3.13.7; Flutter 3.47.9; ffigen with Xcode 26.6's libclang
- **Units:** none. Everything ran against the conformance traces, the Verisense vectors and the
  recorded sensor.

| What | Command | Result |
|---|---|---|
| The bindings are the header's | `dart run tool/ffigen.dart`, then compare `lib/src/native.dart` | identical (574 lines more than before: the 94 functions of C ABI 20 and 21) |
| Format | `dart format --set-exit-if-changed lib test tool` | no changes |
| Analyze | `dart analyze --fatal-infos` in `bindings/dart` | no issues |
| The tests | `dart test` in `bindings/dart` | **362 passed**, 0 failed. Every one of the 289 traces replayed identically (290 with the count check), the C ABI 20 and 21 kinds among them: `verisense_session_*` (10), `verisense_dfu_*` (7), `factory_report_verisense_*` (4), `crc_mode_*` (3), `calibration_dump_applied_again*` (2), `memory_*` (6), `older_configuration_*` (4), `dock_clock_set_time_*` and `dock_bootloader_*` (2). All 8 Verisense vector files (9 with the count check), `firmware_update` and `calibration` among them. 18 new API tests (`abi_20_and_21_test.dart`) |
| Flutter: the BLE link | `flutter analyze --fatal-infos` in `bindings/dart/ble` | no issues |
| Flutter Capture | `flutter analyze --fatal-infos`, `flutter test` in `bindings/dart/capture` | no issues; 3 passed |

Before the change, at `ea5f36b`, `dart test` passed 304 tests and ffigen differed by 574 lines
([run](2026-11-11-macmini-m4-abi-21.md), on another branch when this was written).

**Not run:**
- **The Dart and Flutter jobs on Windows and Linux:** CI is off, and this Mac is the only machine
  with the change.
- **Anything against a unit,** a Verisense included: no Dart link drives a `VerisenseSession` or a
  `VerisenseDfu` yet.
- **The core's own tests:** the core did not change.

## Findings

1. **`VerisenseRequest.writeDfuMode` was missing** from the Dart binding (C ABI 20's request code
   26), so the `firmware_update` vectors could not be replayed. Added.
