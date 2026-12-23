# C ABI 50: the clock-drift monitor (DEV-1833)

- **When:** 2026-12-22
- **Commit:** this change: C ABI 50, on DEV-1801's branch (C ABI 49) with `main` at `94b844ac`
  merged in
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC), the core built with `cargo build --release` and for
  `wasm32-unknown-unknown`; Node 24.16.0; Python 3.10.5; Temurin JDK 21.0.4 for Android and
  Corretto 17 for Java; .NET SDK 10.0.301 (the tests on net8.0); the Android SDK and NDK, with
  cargo-ndk
- **Hardware:** none. The monitor takes readings from the host and reaches no device.

C ABI 50 adds one handle, `ShimmerClockDrift`: 15 calls (`clock_drift_*`) and three codes
(`SHIMMER_CLOCK_DRIFT_READING`, `_HOST_STEP`, `_DEVICE_STEP`). Every binding wraps it as
`ClockDriftMonitor`. No other call changed.

## What ran

| What | Result |
|---|---|
| `cargo test --release` | 2,394 passed in 10 binaries |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| The WebAssembly build: `node conformance/run_traces.mjs` | 413 of 413 traces, 16 of 16 staged traces and 9 of 9 Verisense vector files replayed identically, at ABI 50 |
| TypeScript: `npm run typecheck`, `npm run build`, `npm run example:build`, `npm test` | clean; 778 passed |
| React Native: `node scripts/generate-core.mjs --check`, `npm test`; the example's `npm run conformance` and `npm run typecheck` | the generated core is what the header makes, 728 functions; 79 passed; the example's conformance and typecheck passed |
| Python: `pytest` | 742 passed, 8 skipped (the Capture window's tests: no PySide6 in this environment) |
| C#: `dotnet test` | the binding's 570, Capture's 55 and its headless window's 7 passed |
| Java: `gradlew test checkJar captureTest` | `test` 589, `captureTest` 103, `checkJar` passed |
| Android: `gradlew :capture:testDebugUnitTest assembleRelease :capture:assembleDebug` | 137 run, 0 failed, 0 skipped; the AAR and the app's debug APK built |

Each binding's new tests give the monitor the same readings and expect the same results: a
49.4 ppm fit over 12 readings, a host clock set back 1.4 s, a device clock stepped 2.5 s, a new
baseline and a reset, thresholds of 0.25 s and 0.125 s, and the CSV rows to the character.

## Not run

- **Dart and Swift:** no toolchain here, so neither binding's new code has been compiled. Dart's
  `native.dart` declarations for the 15 calls were written by hand in the form ffigen writes. CI
  generates the file again, compares it, and builds and tests both bindings.
- **React Native's native core:** the 15 generated functions were checked against the header and
  called through WebAssembly in Node. No Android or iOS build of the module ran, and no phone.
- **The TypeScript Capture page in headless Chrome** (`examples/capture/verify.mjs`): not run. The
  page does not use the monitor.
- **A device:** none needed.
