# One name for the library, shimmer-host-core: every binding run again

**When:** 2026-12-02. **Commit:** the `DEV-1134_host_core_names` branch on `main` at `a3ef221`
(C ABI 36), with the rename and the fixes below. **Machine:** a Windows 11 laptop. **Hardware:**
none; the recorded sensor only.

## What changed

The crate, the C ABI, every binding and the apps' package names became shimmer-host-core
(`shimmer_host_core`, `SHIMMER_HOST_CORE_*`, `@shimmerresearch/host-core`,
`com.shimmerresearch.hostcore`, `ShimmerResearch.HostCore`, `ShimmerHostCore`). The protocol's and
the firmware's names stayed.

The first run found two names the rename had missed, both regular expressions that spell the
slashes as `\/`: the React Native example's launch-link check (`hostcore://hil`) and the TypeScript
Capture server's `/vendor/host-core/` route. Both were fixed, and the suites that cover them were run
again.

## Toolchains

Rust as `rust-toolchain.toml` pins it, through the Visual Studio 18 Build Tools; Node 24; Python
3.10; JDK 17 for the Java binding, JDK 21 for Android (Gradle 9.9.3, NDK 27); .NET 8; Chrome,
headless.

## Results

| Suite | Command | Result |
|---|---|---|
| Core and the C ABI | `cargo test --release` | 1,964 passed, 0 failed |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | built; every trace and Verisense vector file replayed |
| TypeScript | `npm ci`, `npm run typecheck`, `npm run build`, `npm run example:build`, `npm test` | typecheck clean; 597 of 598. The one failure, `moduleUpdate.test.ts`'s "is dropped and reconnected through the channel", waited for "the device disconnected" and saw nothing under the full suite's load; run alone three times, it passed each time |
| Shimmer Capture (Rust), the page | `node examples/capture/serve.mjs`, headless Chrome, `node examples/capture/verify.mjs 9333` | 49 of 49, after the server's route fix |
| React Native | `npm test` in `bindings/typescript/react-native` | 40 of 40 after the launch-link fix (36 of 40 before it); the example's `npm run conformance` and `npm run typecheck` clean |
| Python | `python -m pytest -q` in `bindings/python` | 625 passed |
| Java | `gradlew test checkJar captureTest` in `bindings/java` | 517 passed, checkJar, captureTest 61 passed |
| C# | `dotnet test` of `ShimmerResearch.HostCore.Tests`, `ShimmerCapture.Tests`, `ShimmerCapture.UiTests` | 493, 29 and 4 passed |
| Android | `gradlew assembleRelease :capture:assembleDebug` in `bindings/android` | built: the AAR with `libshimmer_host_core.so` for arm64-v8a, armeabi-v7a and x86_64, and the Capture APK |

## Not run

- Swift and the iOS builds, and Dart and Flutter: no Xcode or Dart toolchain on this machine.
- Android's JVM and instrumented tests, and the React Native app's native builds.
- Any unit over a link.

## The Python and Android apps named Shimmer Capture

Then the Python and Android apps, "LogAndStream Capture" until now, took the name every other
binding's app has, Shimmer Capture (the window title, the Android label, the TESTED.md rows and the
HIL report's subject). Run again: `python -m pytest -q tests/test_capture.py` in `bindings/python`,
60 passed; `python -m pytest -q hil/test_record.py`, 37 passed. The Android app was not built again.
