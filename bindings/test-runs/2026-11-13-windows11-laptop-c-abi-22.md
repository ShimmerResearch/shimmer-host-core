# C ABI 22 (the event markers and audio recording) and the Capture apps' event markers and audio view: every test that runs on Windows, no hardware

- **When:** 2026-11-13
- **Commit:** `fb2d4f6`, the C ABI 22 branch on main
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 (MSVC)
  - Node 24.16.0
  - Python 3.14.5 and 3.10.5
  - Java 11 (Amazon Corretto 11.0.23) and, for Android, 17 (Corretto 17.0.21), Gradle 8.14.3
  - .NET SDK 10.0.301, the tests targeting net8.0
- **Units:** none. Everything here ran against the conformance traces, the vectors and the recorded sensor.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core and the C ABI | `cargo test --release` | 1,626 passed, 0 failed |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 319 of 319 traces and 8 of 8 Verisense vector files replayed identically (ABI 22) |
| Java | `./gradlew test hilTest captureTest checkJar -PnativeDir=<the release build>` | 411 passed; the HIL runners' 28 passed; Java Shimmer Capture's 48 passed; the jar loads ABI 22 |
| Java Shimmer Capture's check | `ShimmerCapture --check recorded recorded-usb`, the home folder a scratch one | 62 steps, none failed, the event markers and audio view among them |
| Android, LogAndStream Capture | `./gradlew :capture:testDebugUnitTest :capture:compileDebugAndroidTestJavaWithJavac -PnativeDir=<the release build> -x :cargoNdk` | 84 passed, 0 failed, the check against the recorded sensor among them; the instrumented tests compile |
| Python, LogAndStream Capture's tests among them | `python -m pytest -q tests`, with `SHIMMER_LOGANDSTREAM_LIBRARY` set | 481 passed on 3.14.5, and 481 on 3.10.5 |
| LogAndStream Capture's check | `python -m capture --check recorded recorded-usb` | 52 steps, none failed |
| C# | `dotnet test` of the binding's tests, Shimmer Capture's tests and its UI tests (headless) | 394, 18 and 3 passed; `hil/csharp` builds |
| C# Shimmer Capture's check | `ShimmerCapture --check recorded` | 44 steps, none failed |
| TypeScript | `npm run typecheck`, `npm test`, `npm run build` | typecheck and build clean; 431 passed, 0 failed |
| Shimmer Capture (Rust), the web page | `examples/capture/verify.mjs` in headless Chrome against the recorded sensor | 28 of 28 |
| React Native, the package | `npm test` | 33 of 33 |

## Not run here, and why

| What | Why |
|---|---|
| Swift and its Capture | no Mac. Written on Windows; their authors checked the values and the steps against this library from Python |
| Dart and Flutter | no Dart toolchain on this machine. Written on Windows, `native.dart` from an emulation of `tool/ffigen.dart` that reproduces ABI 21's byte for byte |
| Python's Capture window | PySide6 not installed: the window's logic ran against stand-ins for Qt, which say nothing about drawing |
| The React Native example's Capture | no `node_modules` for the example: its Capture code typechecked against the binding with the platform modules stubbed, not run |
| The Android AAR, the APK, the instrumented tests on a device or emulator | not built in this sitting |
| Anything over BLE, Bluetooth Classic or USB, and a Shimmer3R on LogAndStream v1.01.026 | no hardware in this sitting |
