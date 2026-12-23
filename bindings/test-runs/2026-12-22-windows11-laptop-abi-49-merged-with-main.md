# C ABI 49: the calibrations a host gives, after `main`'s C ABI 48 was merged in (DEV-1801)

- **When:** 2026-12-22
- **Commit:** this change: DEV-1801's branch with `main` at `fe17aa6c` (C ABI 48) merged in, C ABI 49
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC), the core built with `cargo build --release` and for
  `wasm32-unknown-unknown`; Node 24.16.0; Python 3.10.5; Temurin JDK 21.0.4 for Android and
  Corretto 17 for Java; .NET SDK 10.0.301 (the tests on net8.0); the Android SDK and NDK, with
  cargo-ndk
- **Hardware:** none

`main` took C ABI 48 for the Bluetooth module's label and an Infineon test build's image
(DEV-1812). This branch's three calls had been numbered 48 until then, so they are now C ABI 49:
`logandstream_config_apply_calibration_dump`, `logandstream_config_set_calibration_for_range` and
`logandstream_config_calibration_dump`. No call changed. The run before the renumbering is
[the 21 December record](2026-12-21-windows11-laptop-abi-49-calibrations-from-host.md).

## What changed with the merge

- The version is 49 in the core, the header and every binding, and each binding's version checks
  say so.
- Each binding's ABI 48 test file is `main`'s (the module's label). This branch's became the
  ABI 49 file.
- React Native's generated core has 713 functions: `main`'s 710 and this branch's three.
- Dart's `native.dart` holds both sets of declarations as git merged them. Dart is not installed
  here, so CI's ffigen check is its first.

## What ran

| What | Result |
|---|---|
| `cargo test --release` | 2,375 passed in 10 binaries |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| The WebAssembly build: `node conformance/run_traces.mjs` | 413 of 413 traces, 16 of 16 staged traces and 9 of 9 Verisense vector files replayed identically, at ABI 49 |
| TypeScript: `npm run typecheck`, `npm run build`, `npm run example:build`, `npm test` | clean; 769 passed |
| React Native: `node scripts/generate-core.mjs --check`, `npm test`; the example's `npm run conformance` and `npm run typecheck` | the generated core is what the header makes, 713 functions; 71 passed; the example's conformance and typecheck passed |
| Python: `pytest` | 734 passed, 8 skipped (the Capture window's tests: no PySide6 in this environment) |
| C#: `dotnet test` | the binding's 562, Capture's 55 and its headless window's 7 passed |
| Java: `gradlew test checkJar captureTest` | `test` 581, `captureTest` 103, `checkJar` passed |
| Android: `gradlew :capture:testDebugUnitTest assembleRelease :capture:assembleDebug` | 137 run, 0 failed, 0 skipped; the AAR and the app's debug APK built |

The first run of the C# and Java tests failed on one version check each, which still said 48.
Both were corrected and the two suites run again: the numbers above are the second run's.

## Not run

- **Dart and Swift:** no toolchain here. CI builds and runs both.
- **The TypeScript Capture page in headless Chrome** (`examples/capture/verify.mjs`): not run
  again. The 21 December record has it, 50 of 50, and the merge changed nothing in the page.
- **A device.** The docked run on a Shimmer3 and a Shimmer3R is still to do.
