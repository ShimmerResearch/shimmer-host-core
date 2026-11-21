# The recorded sensor in the core, at C ABI 25: every binding, no hardware

- **When:** 2026-11-21.
- **Commit:** branch `DEV-1537_recorded_sensor_in_core`, on `DEV-1535_recorded_verisense` at `0f78d4d`
  (#123). The runs below were at commits `6f43862` to `c0ba365`; each says which.
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200.
- **Toolchains:**
  - Rust 1.99.0 from `rust-toolchain.toml`, on the GNU host (`+1.99.0-x86_64-pc-windows-gnu`), and
    the `wasm32-unknown-unknown` target;
  - Node 24.16.0 and TypeScript 5.9.3;
  - Python 3.10.5;
  - .NET 8;
  - Gradle and JDK 21 for Java and Android, with the Android SDK for the JVM tests.
- **Units:** none.

## What changed

- **The recorded sensor is the core's.** `src/recorded.rs` sits behind C ABI 25 (`recorded_*`,
  `src/ffi/recorded.rs`). Every binding's recorded sensor is now a wrapper over it that keeps time
  and moves bytes.
- **It keeps the state a replay cannot give:**
  - the link's checksum mode;
  - the four memories, read back as written;
  - a running clock;
  - the red LED;
  - the module's version after an update.
- **It has the hooks:** hold, fail next, push and drop.
- **Its update channel has options:** stall, slow, late restart, and refuse VERIFY.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release` | 105 suites, 1,708 passed, 0 failed, no warnings, at `c0ba365`. Among them:<br>• `recorded::tests`: every one of the 2,776 exchanges recorded with a link checksum splits into frames whose checksums check out, apart from 12 traces recorded damaged, or with placeholder checksums, on purpose;<br>• `recorded_sensor`: 13;<br>• `abi_recorded`: 4 |
| Every trace and Verisense vector file, through the WebAssembly | `node conformance/run_traces.mjs` | 330 of 330 traces and 9 of 9 vector files replayed identically (ABI 25) |
| TypeScript | `npm run typecheck`, `npm test` | Typecheck clean, and 464 of 464 passed, at `c0ba365`. `traceSensor` 8 of 8, including:<br>• state across links;<br>• a pushed status;<br>• an update through a stall, then the new version |
| React Native | `npm test` in `bindings/typescript/react-native`, and `node scripts/generate-core.mjs --check` | 39 of 39 passed; `NativeCoreFunctions.cpp` is what the header makes |
| Python | `python -m pytest` in `bindings/python` | 537 passed, at `53423f1` |
| Python's offline HIL | `python -m pytest hil` | 65 passed, 8 skipped (they need hardware) |
| Python Capture | `python examples/capture --check recorded` and `--check recorded-usb` | Both passed: 42 and 13 steps |
| C# and Capture | `dotnet test` in `bindings/csharp` | Passed at `865b2a9`: LogAndStream.Tests 417, ShimmerCapture.Tests 28, UiTests 4 |
| Java | `gradlew test checkJar captureTest hilTest -PnativeDir=…` | Passed at `ba098d5`: 439, 60 and 28, and checkJar. `RecordedDeviceTest` ran again after `c0ba365`'s fix, and passed |
| Java Capture | `gradlew runCapture -PcaptureArgs="--check recorded recorded-usb"` | 46 of 46 steps, and 19 of 19 |
| Android Capture's JVM tests | `gradlew :capture:testDebugUnitTest -PnativeDir=… -x :cargoNdk` | 98 passed, at `ba098d5` |

## Not run here, and why

| What | Why |
|---|---|
| Dart, and Flutter Capture | No Dart or Flutter on this laptop. `native.dart`'s ABI 25 entries were written by hand as `tool/ffigen.dart` writes them, and nothing was compiled or run |
| Swift, and SwiftUI Capture | No Mac. The package's `RecordedSensor` and its tests, and CaptureKit's wrapper, were written on Windows and not compiled |
| Android on a device or an emulator, and the NDK build | Neither is on this laptop. Only the JVM tests ran |
| The web Capture page in Chrome | Its own check (`examples/capture/verify.mjs`) was not run. `test/capture.test.ts`, the app's check in Node, passed among the 464 |
| A unit | None is needed: nothing here talks to hardware |
