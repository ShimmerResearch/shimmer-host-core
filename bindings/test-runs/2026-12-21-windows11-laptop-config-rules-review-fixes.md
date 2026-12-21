# Shimmer3/3R configuration rules where the Java driver is wrong (DEV-1798), with four review fixes, merged with C ABI 46

- **When:** 2026-12-21
- **Commit:** this change: the branch's rules, four review fixes, and `main` at `2fa70537` (C ABI 46) merged in
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC), the core built with `cargo build --release` and for
  `wasm32-unknown-unknown`; Node 24.16.0; Python 3.14.5; Temurin JDK 21.0.4; .NET SDK 10.0.301 (the
  tests on net8.0); the Android SDK for the Android app's JVM tests
- **Hardware:** none

The four fixes, each shown failing on the branch before it was fixed:

- A button mode set to "As before" and back before a write keeps the log triggers the device
  holds: only a device read in "As before" carries undock-start into them.
- An LSM303AH rate code that only the other power mode has puts the part in that mode, as the
  firmware's `LSM303AHTR_accelInit` reads the two, so the rate and the mode may be set in either
  order. Codes 0 and 8 to 10 keep the mode.
- A Shimmer3R's low-noise accel turned off while the gyro is off powers the LSM6DSV down, as the
  gyro turned off last does. The driver leaves the rate.
- `log_triggers` is not listed among the settings while the button mode is "As before", so every
  Capture app shows it held, with why. `get`, `set` and `setting_gate` still take it by name. Every
  binding's tests that listed it on a recorded device in "As before" now expect it held.

| What | Result |
|---|---|
| `cargo test --release` | 2,345 passed in 10 binaries, among them `a_button_mode_set_to_as_before_and_back_leaves_the_triggers_read`, `an_lsm303ah_rate_and_power_mode_apply_in_either_order`, `an_lsm303ah_rate_of_the_other_power_mode_takes_that_mode` and `the_ln_accel_turned_off_with_the_gyro_off_powers_the_lsm6dsv_down` |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| The WebAssembly build: `node conformance/run_traces.mjs` | 412 of 412 traces, 16 of 16 staged traces and 9 of 9 Verisense vector files replayed identically, at ABI 46 |
| TypeScript: `npm run typecheck`, `npm test` | clean; 755 passed |
| React Native: `node scripts/generate-core.mjs --check` | the generated core is what the header makes |
| Python: `pytest` | 717 passed, 7 skipped |
| Java: `gradlew test captureTest` | `test` 568, `captureTest` 101 |
| C#: `dotnet test` | the binding's 546, Capture's 55 and its headless window's 7 passed |
| Android: `gradlew :capture:testDebugUnitTest -PnativeDir=…` | 137 passed, none skipped, `DeviceJvmTest` among them |
| Swift | not run: no Swift toolchain here. The tests replay the same trace as the Java tests that pass; CI compiles and runs them |
| Dart | not run: no Dart here. The calls the changed tests make (`settingGate`, `settings`) are the binding's own; CI runs them |
| The web page's check (`examples/capture/verify.mjs`) | not run: it needs Chrome against the recorded sensor; its new held-list check uses the page's `#cfgHeld [data-held]`, which the page has |

No hardware: nothing here reads a device. The rules work on configuration bytes the traces and tests
give them.
