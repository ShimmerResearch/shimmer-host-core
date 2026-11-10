# C ABI 21 (the last small commands, the dock's last properties, an older Shimmer3's configuration): every binding's tests that run on Windows, no hardware

- **When:** 2026-11-10
- **Commit:** `fd261da`, the C ABI 21 branch with main through #88 merged in
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 (MSVC)
  - Node 24.16.0 and npm 11.13.0
  - Python 3.14.5
  - Java 11 (Amazon Corretto 11.0.23), Gradle 8.14.3
  - .NET SDK 10.0.301, the tests targeting net8.0
- **Units:** none. Everything here ran against the conformance traces, the vectors and the recorded sensor.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core and the C ABI | `cargo test --release --no-fail-fast` | 1,451 passed, 0 failed, 0 ignored |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs <wasm>` | 289 of 289 traces and 8 of 8 Verisense vector files replayed identically (ABI 21) |
| Java | `./gradlew test checkJar --rerun-tasks -PnativeDir=<the release build>` | 359 run, 0 failures, 0 skipped |
| Python, LogAndStream Capture's tests among them | `python -m pytest -q tests`, with `SHIMMER_LOGANDSTREAM_LIBRARY` set; Capture's tests again in the Capture environment | 414 passed; Capture's 30 passed (run before the merge) |
| TypeScript | `npm run typecheck`, `npm run build`, `npm test`, with `SHIMMER_LOGANDSTREAM_WASM` set | typecheck and build clean; 385 passed, 0 failed |
| React Native, the package | `npm test`, with `SHIMMER_LOGANDSTREAM_WASM` set | 33 of 33 (the regenerated `NativeCoreFunctions.cpp` written with LF line endings, which the generated-file check compares against) |
| C# and Shimmer Capture (Avalonia) | `dotnet test` in `bindings/csharp` | binding 352 passed; Capture 14 passed; Capture's UI test 1 passed |

## Not run here, and why

| What | Why |
|---|---|
| Swift and its Capture | no Mac |
| Dart and Flutter | no Dart toolchain on this machine |
| The Android instrumented tests and the Android Capture | no emulator run in this sitting |
| React Native on a device or simulator | the package's tests only |
| Anything over BLE, Bluetooth Classic or USB | no hardware in this sitting |
