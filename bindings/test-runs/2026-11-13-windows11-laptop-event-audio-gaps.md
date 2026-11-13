# The event channel and logging gaps (#111): every test that runs on Windows, no hardware

- **When:** 2026-11-13
- **Commit:** `53cf139`, the branch with main (C ABI 22, #110, and #112) merged in
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 (MSVC)
  - Node 24.16.0
  - Python 3.14.5 and 3.10.5
  - Java 11 (Amazon Corretto 11.0.23) and, for Android, 17 (Corretto 17.0.21), Gradle 8.14.3
  - .NET SDK 10.0.301, the tests targeting net8.0
- **Units:** none. Everything here ran against the conformance traces, the vectors and the recorded sensor.

What changed for the bindings: `start_logging` and `stop_logging`, and the event channel's probe and
opt-in, are taken while streaming as well as from READY. The C ABI is unchanged (still 22); one
trace changes, `event_channel_call_out_of_place`, whose call refused while streaming is now the
event channel's status read. Python's wrong-state test calls that read for the same reason.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core and the C ABI | `cargo test --release --no-fail-fast` | 1,662 passed, 0 failed |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 319 of 319 traces and 8 of 8 Verisense vector files replayed identically (ABI 22) |
| Java | `./gradlew test checkJar captureTest hilTest --rerun-tasks -PnativeDir=<the release build>` | 411 passed; the HIL runners' 28 passed; Java Shimmer Capture's 48 passed; the jar loads ABI 22 |
| Android, LogAndStream Capture | `./gradlew :capture:testDebugUnitTest --rerun-tasks -PnativeDir=<the release build>` | 84 passed, 0 failed, the check against the recorded sensor among them |
| Python, LogAndStream Capture's tests among them | `python -m pytest -q`, with `SHIMMER_LOGANDSTREAM_LIBRARY` set | 481 passed on 3.14.5, and 481 on 3.10.5 |
| C# | `dotnet test` of the binding's tests, Shimmer Capture's tests and its UI tests (headless) | 394, 18 and 3 passed |
| TypeScript | `npm ci`, `npm run typecheck`, `npm run build`, `npm test` | typecheck and build clean; 431 passed, 0 failed |
| React Native, the package | `npm test` | **32 of 33**: the generated-file check fails on the checkout's CRLF line endings. Read with both files as LF, the generated file is what the header makes |

## Not run here, and why

| What | Why |
|---|---|
| Swift and its Capture | no Mac |
| Dart and Flutter | no Dart toolchain on this machine |
| The Capture apps' `--check` runs and the web page's check | their tests above drive the same check against the recorded sensor; the command-line checks were not run again |
| The Android APK and the instrumented tests | not built in this sitting |
| Anything over BLE, Bluetooth Classic or USB | no hardware in this sitting. SD logging and the event opt-in while streaming have not yet run on a unit |
