# Main (C ABI 33) merged into the capture-parity branch as C ABI 34 (DEV-1542): recorded sensor, Node, Chrome and bindings, no hardware

- **When:** 2026-12-01
- **Commit:** `8d1a6f1` (`DEV-1542_capture_parity`, merged with `origin/main` at `2e8f62a`)
- **Where:** a Windows 11 laptop
- **Toolchains:**
  - Rust 1.100.0 (`wasm32-unknown-unknown` for WebAssembly)
  - Node v24.16.0, TypeScript 5.9.3 (installed; `package.json` updated to `~7.0.2` from `main`)
  - Python 3.11.9
  - OpenJDK 21.0.12.1 (Temurin), Gradle 9.9.2
  - .NET SDK 10.0.400, tests on .NET 8
- **Units:** none.

## What changed

Following the review on PR #169, `DEV-1542_capture_parity` was re-aligned onto `main` (`2e8f62a`, C ABI 33):

- **Dropped duplicate reconnect and stream timeline:** removed this branch's `reconnect_*` calls, `src/ffi/reconnect.rs`, `stream_timeline`, and each binding's `StreamTimeline` / old `ReconnectPolicy` wrappers.
- **Adopted `main`'s #167 and #168:** the Capture app now drives `main`'s `Reconnector` (`C ABI 33`) via `driveReconnect` and reads sensor time from the `RealTime` channel and `timeline` (`C ABI 32`, with `sensorClockTime: true`).
- **Renumbered unique DEV-1542 calls to C ABI 34:** `read_configuration`, `config_rewritten_range_*`, `config_sensor_unavailable`, `config_exg_mode*`, `config_rate_row*`, and `config_setting_gate` across the Rust core, C header, conformance traces/runner, and all 8 bindings.
- **Owed elsewhere (dropped rather than extending #167 / #168):**
  - The stream clock line no longer reports host-vs-sensor clock skew (`Timeline` in #167 does not expose skew).
  - The Capture plot's time axis stays on the host clock (`Timestamp_Unix_CAL` in CSV carries sensor time).
  - The Capture app's reconnect UI uses `driveReconnect` over `Reconnector` rather than `ReconnectingSession`.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release` | 116 suites, 1,938 passed, 0 failed |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, `node conformance/run_traces.mjs` | 373 of 373 traces and 9 of 9 Verisense vector files replayed identically (ABI 34) |
| TypeScript | `npm run typecheck`, `npm run build`, `npm test` (in `bindings/typescript`) | Typecheck and build clean; 590 of 590 passed |
| Shimmer Capture (Rust, web page) | `node examples/capture/verify.mjs` against `serve.mjs` in headless Chrome (`?mock=1`) | 49 of 49 checks passed |
| React Native (Node) | `node scripts/generate-core.mjs --check`, `npm test` (in `bindings/typescript/react-native`) | `cpp/NativeCoreFunctions.cpp` matches the header (514 functions); 40 of 40 passed |
| Python | `python -m pytest -q` (in `bindings/python`) | 616 passed on 3.11.9 |
| Java | `.\gradlew test checkJar captureTest hilTest --console=plain` (in `bindings/java`, JDK 21) | `test` 509 of 509, `checkJar` passed (ABI 34), `captureTest` 61 of 61, `hilTest` 28 of 28 |
| C# | `dotnet test --configuration Release` (in `bindings/csharp`) | `ShimmerResearch.LogAndStream.Tests` 486 of 486, `ShimmerCapture.Tests` 29 of 29, `ShimmerCapture.UiTests` 4 of 4 |

## Not run here, and why

| What | Why |
|---|---|
| Dart and Flutter | No Dart/Flutter SDK on this machine. `lib/src/native.dart` checked against `include/shimmer_logandstream.h` (ABI 34, 0 missing/extra functions); not compiled or run |
| Swift and SwiftUI Capture | No Mac. Binding checked against `include/shimmer_logandstream.h` (0 stale symbols); not compiled or run |
| Android AAR / instrumented | Not built or run here |
| Physical units | None in this run |

## The review's fixes (2026-12-01)

At `d7a85aa` (`DEV-1542_capture_parity`), after fixing the C ABI 34 core, binding, and Capture app findings from the branch review (including `GET_INFOMEM_COMMAND` NACK handling and unaligned pointer writes in `config_rate_row`, `readConfiguration()` on C#/Java/Python/Dart `Session`, `GattLink`/`DockSession` open/close hardening, `calibrationDumpProblem` `10..1024` bounds, `RealTime` excluded from plot traces via `isPlottedField`, per-attempt reconnect tracking and cleanup, and Capture UI state guards):

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release` | 116 suites, 1,939 passed, 0 failed |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, `node conformance/run_traces.mjs` | 373 of 373 traces and 9 of 9 Verisense vector files replayed identically (ABI 34) |
| TypeScript | `npm run typecheck`, `npm run build`, `npm test` (in `bindings/typescript`) | Typecheck and build clean; 593 of 593 passed |
| Shimmer Capture (Rust, web page) | `node examples/capture/verify.mjs` against `serve.mjs` in headless Chrome (`?mock=1`) | 49 of 49 checks passed |
| React Native (Node) | `node scripts/generate-core.mjs --check`, `npm test` (in `bindings/typescript/react-native`) | `cpp/NativeCoreFunctions.cpp` matches the header (514 functions); 40 of 40 passed |
| Python | `python -m pytest -q` (in `bindings/python`) and `python -m pytest hil/test_checks.py hil/test_base_offline.py -q` | 617 passed on 3.11.9; root offline HIL 20 passed |
| Java | `.\gradlew test checkJar captureTest hilTest --console=plain` (in `bindings/java`, JDK 21) | `test` 510 of 510, `checkJar` passed (ABI 34), `captureTest` 61 of 61, `hilTest` 28 of 28 |
| C# | `dotnet test --configuration Release` (in `bindings/csharp`) | `ShimmerResearch.LogAndStream.Tests` 487 of 487, `ShimmerCapture.Tests` 29 of 29, `ShimmerCapture.UiTests` 4 of 4 |
| Dart & Swift parity | Header symbol check against `include/shimmer_logandstream.h` | `dart`: 516 of 516 functions (0 missing/extra); `swift`: 513 non-WASM/non-`recorded_is_open` functions (0 extra); neither compiled here (no Dart SDK / Mac) |
