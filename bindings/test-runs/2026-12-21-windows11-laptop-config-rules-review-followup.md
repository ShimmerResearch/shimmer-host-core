# Three fixes to the Shimmer3/3R configuration rules after review (DEV-1798)

- **When:** 2026-12-21
- **Commit:** this change, from `main` at `12e528ae`, C ABI 46
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC), the core built with `cargo build --release` and for
  `wasm32-unknown-unknown`; Node 24.16.0; Python 3.14.5; Temurin JDK 21.0.4; .NET SDK 10.0.301 (the
  tests on net8.0); the Android SDK for the Android app's JVM tests
- **Hardware:** none

A review of the merged rules found three faults:

- On a device read in "As before", every later change of button mode rewrote the log triggers
  from Start Logging On Button Press as it then stood, not only the change that leaves "As
  before". Fixed: only that change carries the undock start. The new test failed before the fix
  (`Some(0)` where `Some(1)` was held).
- The docs said an LSM303AH's rate and power mode may be set in either order. They may not: the
  mode set last re-derives the rate, as the driver does for every part. No behaviour changed; the
  docs now say to set the mode first, and the test asserts both orders.
- A configuration made again from an edit's own bytes, as a host does to replace an ExG register
  bank, forgot what the device was read with, so triggers held in "As before" were rewritten.
  Fixed: triggers the byte holds in "As before" are kept. The new test failed before the fix.
  Still as before: a device read out of "As before" with "Host command only", set to "As before",
  made again and set back, has the undock start carried.

| What | Result |
|---|---|
| `cargo test --release` | 2,347 passed in 10 binaries, among them `a_later_button_mode_change_leaves_the_triggers_carried`, `triggers_held_in_as_before_survive_a_configuration_made_again_from_the_edit` and `an_lsm303ah_power_mode_is_set_before_its_rate` |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| The WebAssembly build: `node conformance/run_traces.mjs` | 412 of 412 traces, 16 of 16 staged traces and 9 of 9 Verisense vector files replayed identically, at ABI 46 |
| TypeScript: `npm run typecheck`, `npm test` | clean; 761 passed |
| React Native: `node scripts/generate-core.mjs --check` | the generated core is what the header makes |
| Python: `pytest` | 717 passed, 7 skipped |
| Java: `gradlew test captureTest` | `test` 568, `captureTest` 101 |
| C#: `dotnet test` | the binding's 546, Capture's 55 and its headless window's 7 passed |
| Android: `gradlew :capture:testDebugUnitTest -PnativeDir=…` | 137 passed, none skipped |
| Swift, Dart | not run: neither toolchain is here. No binding's code or test changed; CI runs them |

No hardware: nothing here reads a device.
