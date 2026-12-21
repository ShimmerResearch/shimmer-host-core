# C ABI 47: an ExG register bank set in the edit, and three things a host reads (DEV-1134)

- **When:** 2026-12-21
- **Commit:** this change, from `main` at `7610d774`, C ABI 47
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC), the core built with `cargo build --release` and for
  `wasm32-unknown-unknown`; Node 24.16.0; Python 3.10.5; Temurin JDK 21.0.4; .NET SDK 10.0.301 (the
  tests on net8.0); the Android SDK and NDK, with cargo-ndk
- **Hardware:** none

Five calls are new, and no existing call changed:

- `logandstream_config_set_exg_registers` replaces one ExG chip's ten register bytes in the
  configuration under edit.
- `if820_crc32` is the CRC-32 the module update's VERIFY carries.
- `if820_unsupported_reason` gives why a module may not be updated, as a code.
- `logandstream_names_platform` and `logandstream_dock_names_platform` give the platform that
  wrote the name record last read.

Each Capture app set a bank by making a new configuration from the edit's bytes. Each now sets it
in the edit, and its helper is renamed for it.

## The fault the bank call is for

Shown first on unchanged code, with a configuration made again from the edit's bytes:

- **On the recorded Shimmer3** (hardware 3, LogAndStream v1.01.003), a bank was replaced and the
  wide-range accelerometer's range then changed to each of its three other ranges. Each time, 10 of
  the calibration block's bytes (configuration bytes 103-113, within 97-117) differed from what the
  edit read from the device writes: the default for the new range, not the unit's own. With the
  bank set in place, the bytes outside the bank are the same as with no bank edit, for every range.
- **On the recorded Shimmer3R** (LogAndStream v1.01.016), no range of any sensor differed. Whether
  that unit's dump holds anything but defaults for its other ranges was not checked, so this does
  not clear the Shimmer3R.
- **The button mode.** Bytes that hold "As before" with Start Logging On Button Press off, made
  again, have the undock start carried into the log triggers at the next change of mode, where
  the edit keeps the triggers it held. The firmware turns that setting on unless undock already
  starts logging, so this shows only on bytes it has not corrected: a loaded image, or an edit
  not yet written. It was not seen on a device.

`tests/logandstream/exg_registers.rs` holds all three, and asserts that the rebuilt configuration
loses the calibration for each of the three ranges.

## What ran

| What | Result |
|---|---|
| `cargo test --release` | 2,355 passed in 10 binaries, among them `a_range_change_after_a_bank_replaced_in_place_writes_the_units_own_calibration`, `a_bank_replaced_in_place_keeps_the_button_mode_the_device_was_read_in`, `a_bank_is_ten_bytes_for_one_of_two_chips`, `each_refusal_has_a_reason_a_host_can_act_on` and four of the C ABI's own for the new calls |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| The WebAssembly build: `node conformance/run_traces.mjs` | 412 of 412 traces, 16 of 16 staged traces and 9 of 9 Verisense vector files replayed identically, at ABI 47 |
| TypeScript: `npm run typecheck`, `npm run build`, the Capture page's build, `npm test` | clean; 765 passed |
| React Native: `node scripts/generate-core.mjs --check`, `npm test`; the example's `npm run conformance` and `npm run typecheck` | the generated core is what the header makes, 703 functions; 71 passed; 412 traces and 9 vector files bundled; clean |
| Python: `pytest` | 725 passed, 7 skipped (PySide6 is not installed here) |
| C#: `dotnet test` | the binding's 554, Capture's 55 and its headless window's 7 passed |
| Java: `gradlew test checkJar captureTest` | `test` 573, `captureTest` 101. The first run failed one new test, `Abi47Test.theBindingIsAtAbi47AndItsCodesAreTheHeaders`: it looked for each `#define` at the end of its line, and the header's have comments after them. The test was corrected and the whole run repeated |
| Android: `gradlew :capture:testDebugUnitTest assembleRelease :capture:assembleDebug -PnativeDir=…` | 137 passed, none skipped; the AAR and the Capture APK built, the library for arm64-v8a, armeabi-v7a and x86_64. The first run stopped before building: it was not given the SDK's location |
| Dart | not run: no Dart here. `lib/src/native.dart` is made by `dart run tool/ffigen.dart`, and its five new declarations and its constants were written by a script instead. The script's rendering of the committed header gives the committed file's 700 declarations, their order and its constants exactly. CI regenerates the file and fails on any difference, and is the first run of the binding's tests |
| Swift | not run: no Swift here. CI is the first compile and the first run of its tests |

No hardware: nothing here reads a device. No trace was added: the 412 replay as before, and each
binding's own tests call the new functions.
