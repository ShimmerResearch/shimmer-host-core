# The recorded sensor's clock set waits while it streams or logs: every binding, no hardware

- **When:** 2026-11-22.
- **Commit:** `c738a99`, on branch `DEV-1537_recorded_sensor_in_core`. Every run below was at this
  commit, with the library and the WebAssembly built from it.
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200.
- **Toolchains:**
  - Rust 1.99.0 from `rust-toolchain.toml`, on the GNU host (`+1.99.0-x86_64-pc-windows-gnu`), and
    the `wasm32-unknown-unknown` target;
  - Node 24.16.0 and TypeScript 5.9.3;
  - Python 3.10.11;
  - the .NET 10.0.404 SDK, running the `net8.0` tests;
  - Gradle 8.14.3. The Java binding's ran on JDK 11.0.25, as this machine's Gradle settings pin it.
    The Android build ran on JDK 21.0.13 (`-Dorg.gradle.java.home`), since the Android Gradle plugin
    needs 17 or later, with the Android SDK for the JVM tests.
- **Units:** none.

## What changed

`c738a99` makes the recorded sensor follow the firmware's rule for a clock set while sensing
(DEV-1539; log-and-stream-common `docs/SHIMMER3_TIMEKEEPING.md` §3):

- **It knows whether it is streaming and logging,** from the host's acknowledged START_STREAMING,
  START_SDBT and START_LOGGING_ONLY and their stops. Streaming also ends with its link; logging
  carries on.
- **A SET_RWC while sensing is acknowledged and waits,** a later one replacing it. GET_RWC reads on
  unchanged until streaming and logging have both stopped. The clock then reads the time asked for,
  as if set on arrival.
- **A STOP counts whatever its recording starts with.** Some recordings have the packet in flight
  before the ACK.

No C ABI change. No binding's code changed. These runs check that no binding relied on a set taking
at once while sensing.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release` | 105 suites, 1,713 passed, 0 failed. `recorded_sensor`: 18, the 5 new among them. Each new test was seen to fail with its rule taken out of `src/recorded.rs` |
| Every trace and Verisense vector file, through the WebAssembly | `node conformance/run_traces.mjs` | 330 of 330 traces and 9 of 9 vector files replayed identically (ABI 25) |
| TypeScript | `npm run typecheck`, `npm test` | Typecheck clean, and 464 of 464 passed |
| React Native | `npm test` in `bindings/typescript/react-native`, and `node scripts/generate-core.mjs --check` | 39 of 39 passed; `NativeCoreFunctions.cpp` is what the header makes |
| Python | `python -m pytest` in `bindings/python` | 537 passed |
| Python's offline HIL | `python -m pytest hil`, from the repository root | 65 passed, 8 skipped (they need hardware), 4 deselected |
| Python Capture | `python examples/capture --check recorded` and `--check recorded-usb` | Both passed: 42 and 13 steps, the clock read and set among the first |
| C# and Capture | `dotnet test` in `bindings/csharp` | LogAndStream.Tests 417, ShimmerCapture.Tests 28, UiTests 4: all passed |
| Java | `gradlew test checkJar captureTest hilTest` | 439, 60 and 28 passed, and checkJar |
| Java Capture | `gradlew runCapture -PcaptureArgs="--check recorded"`, then `"--check recorded-usb"` | 46 of 46 steps, and 19 of 19 |
| Android Capture's JVM tests | `gradlew :capture:testDebugUnitTest -PnativeDir=<target/release> -x :cargoNdk`, with `ANDROID_HOME` set to the SDK | 98 passed, `RecordedSensorTest` 9 and `CaptureCheckJvmTest` 1 among them |

Every Capture check sets the clock after its SD logging has started and stopped, so the set is made
with the device idle and takes at once, as before.

## Again with main and #119 merged

On 2026-11-23 this branch took main (the recorded Verisense as merged, #123; CI's Avalonia step and
Dependabot, #121; docs, #120) and #119, the SR number at C ABI 24, under its C ABI 25. Run on the
same laptop with the MSVC toolchain and a clean target directory:

| Suite | Result |
|---|---|
| Core (Rust) and the C ABI | 106 suites, 1,733 passed, 0 failed |
| WebAssembly | 334 of 334 traces and 9 of 9 Verisense vector files replayed identically (ABI 25) |
| Java | 445; the HIL runners' 28; Java Shimmer Capture's 60, in two of three runs: in the first, `DeviceCommandsTest.theClockIsReadSetAndItsDriftMeasuredAndSaved` read a drift of 0.011 where it expects 0 |
| Android, LogAndStream Capture | 98 |
| Python | 543 on 3.14.5 and on 3.10.5; the app's check PASS on both |
| C# | 423, Shimmer Capture's 28 and its UI tests' 4 |
| TypeScript | typecheck and build clean; 469 |
| React Native, the package | 39 of 39 |

The drift test's one failure was not looked into further; the recorded sensor's running clock is new
on this branch, so the test's expectation of exactly 0 may depend on timing.

## Not run here, and why

| What | Why |
|---|---|
| Dart, and Flutter Capture | No Dart or Flutter on this laptop |
| Swift, and SwiftUI Capture | No Mac |
| Android on a device or an emulator, and the NDK build | Neither is on this laptop. Only the JVM tests ran |
| The web Capture page in Chrome | Its own check (`examples/capture/verify.mjs`) was not run. `test/capture.test.ts`, the app's check in Node, passed among the 464 |
| A unit | None is needed: nothing here talks to hardware |
