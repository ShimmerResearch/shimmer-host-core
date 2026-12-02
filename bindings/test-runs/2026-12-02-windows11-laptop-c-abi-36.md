# The dock's calibrations, warnings and rewritten ranges on C ABI 36: recorded traces, Node, cargo and every Windows binding, no hardware

- **When:** 2026-12-02
- **Commit:** this change on C ABI 35 (`1cccb5f`, the same code as main at `30de17e`, which differs only in a run record)
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Business 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC, from the Visual Studio Build Tools environment) and the `wasm32-unknown-unknown`
  target; Node 24.16.0, TypeScript 7.0.2; Python 3.10.5; JDK 21.0.4 (Gradle 9.9.3); .NET SDK 10.0.301

What changed:

- The dock handle gives what a connection gives of the same model (C ABI 36): the docked device's calibrations
  (`dock_calibration_count`, `_sensor_id`, `_range`, `_sensor_key`, `_range_label`, `_values`), what to tell a person
  about them (`dock_calibration_warning_count`, `_key` and the message) and the bytes its firmware rewrites
  (`dock_config_rewritten_range_count`, `_start`, `_length`, `_mask`). The dock reads no calibration dump, so its
  calibrations are the configuration's blocks for the ranges in use over each sensor's defaults; a dock never inquires,
  so they wait on the configuration rather than the channels.
- Every binding wraps them on its `DockProtocol` (TypeScript's `DockSession` too), and every dock replay answers the
  three new dock trace queries (`calibrations`, `calibrationwarnings`, `rewrittenbytes`).
- Two new dock traces: `dock_calibrations_shimmer3r` (none before the connection, then the recorded Shimmer3R's, no
  warning, two rewritten ranges) and `dock_calibration_warning_stale_ln_accel_default` (the recorded Shimmer3, whose
  configuration's low-noise accel block holds the pre-2025 default, as its calibration dump does). No existing trace
  changed.

## Tests

| Run | Result |
|---|---|
| `cargo test --release --no-fail-fast` | 1,964 passed, 0 failed, across 116 suites (every trace replays through the C ABI) |
| `cargo build --release`, and `--target wasm32-unknown-unknown` | built |
| WebAssembly, `node conformance/run_traces.mjs` | 378 of 378 traces and 9 of 9 Verisense vector files replayed identically (ABI 36) |
| TypeScript, `npm ci`, `npm run typecheck`, `npm test` | typecheck clean; 554 passed, 0 failed |
| React Native, `node scripts/generate-core.mjs --check` and `npm test` | the generated core is what the header makes (528 functions); 40 of 40 passed. `npm ci` cannot run there: the package has no lockfile, and its tests ran on the TypeScript binding's install |
| Python 3.10.5, `pip install pytest -e .[capture]`, `python -m pytest -q` | 625 passed |
| Java, `gradlew --no-daemon test checkJar captureTest` | 517 passed, 0 failed; checkJar passed; Capture's tests 61 passed |
| C#, `dotnet test` | library 493, Capture 29, Capture UI 4: all passed |

## Not run

- Swift, Dart and Android: no Swift toolchain, Dart SDK or Android build here. Their wrappers, Dart's `native.dart`
  (by hand, as `tool/ffigen.dart` would write it), its `test/abi_36_test.dart`, and the Swift and Dart trace replays'
  dock queries follow the pattern of the other calls and have not been compiled.
- Any hardware: the calls read what the dock already reads, and have not run against a docked unit.
