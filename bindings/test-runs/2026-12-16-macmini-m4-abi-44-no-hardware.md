# Every binding's tests at C ABI 44 on a Mac, after the restructure by product family

- **When:** 2026-12-16
- **Commit:** `0a1cf43c` on `main` (the restructure, `e9eb4f6`, and the records and runner fix after
  it); the checkout clean, apart from the refreshed `Podfile.lock` line below
- **Where:** a Mac mini (Apple M4), macOS 26.6.2; the iPhone 17 Pro Simulator on iOS 26.5
- **Toolchains:** the library 0.1.0 (ABI 44); Rust 1.99.0; OpenJDK 17.0.21 (Homebrew); .NET SDK
  10.0.403 (the tests target net8.0); Python 3.13.14; Node 26.13.0; Xcode 26.6 (Swift 6.3.3);
  CocoaPods 1.17.0; the Android SDK with NDK 30.0.16248370
- **Units:** none

| What | Result |
|---|---|
| The core, the traces and the C ABI: `cargo test --release` | passed, 2,308 |
| Clippy: `cargo clippy --all-targets --release -- -D warnings` | clean |
| The WebAssembly build: `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 412 of 412 traces, 16 of 16 staged traces and 9 of 9 Verisense vector files replayed identically, at ABI 44 |
| Java: `./gradlew test checkJar captureTest hilTest` in `bindings/java` | passed: the binding 558, Swing Capture 101, the HIL runners 28; `checkJar` passed |
| C#: `dotnet test` in `bindings/csharp`, for `tests/ShimmerResearch.HostCore.Tests`, `examples/Capture/ShimmerCapture.Tests` and `examples/Capture/ShimmerCapture.UiTests` | passed: the binding 536, Capture 55, Capture's headless window 7 |
| Python: `python -m pytest tests` in `bindings/python` | passed, 713 |
| The Python HIL with no rig file: `python -m pytest hil` | passed, 70; 9 skipped |
| TypeScript: `npm test` and `npm run typecheck` in `bindings/typescript` | passed, 748; the typecheck clean |
| React Native, the package under Node: `npm test` in `bindings/typescript/react-native` | passed, 71 |
| Swift on the iOS Simulator: `xcodebuild test -scheme ShimmerHostCore-Package` in `bindings/swift`, on the XCFramework built here | passed: 93 tests in 18 suites (5 in 1, and 88 in 17), 0 failures |
| React Native on the iOS Simulator: `sh scripts/replay-ios.sh` in `bindings/typescript/react-native/example`, a release build | passed, 547 of 547 files replayed identically, the Capture check among them; 548 of 674 core functions called |
| Android: the AAR, `./gradlew assembleRelease` in `bindings/android` (cargo-ndk, NDK 30.0.16248370) | built |
| Android Capture's JVM tests, on the library built for macOS: `./gradlew :capture:testDebugUnitTest -PnativeDir=../../../target/release -x :cargoNdk` | passed: 137 run, 0 skipped, 0 failed |

**Not run:**

- **Swift, Dart and Flutter on macOS:** they ran at ABI 44 earlier today
  ([2026-12-16-macmini-m4-hil-swift-dart-after-restructure.md](2026-12-16-macmini-m4-hil-swift-dart-after-restructure.md)).
- **Android on the emulator** (`./gradlew :connectedDebugAndroidTest`): the emulator (an API 36
  arm64 image) refused to start because the disk was short of space. Its data partition is 10 GB,
  and the disk had 2.3 GB free.
- **Any unit:** this run is the tests without hardware.

## Findings

1. **The React Native example's `Podfile.lock` was stale.** `pod install` changed one line: the
   checksum of the `ShimmerHostCoreReactNative` pod. The podspec changed after the lock was last
   written (`d4d25d9`, #238): its licence (#243). The refreshed line is in this PR.

## Notes

- **The WebAssembly build comes first.** `npm test` in `bindings/typescript` loads
  `target/wasm32-unknown-unknown/release/shimmer_host_core.wasm`; in a fresh checkout without it,
  24 of 40 test files fail with `ENOENT`. With it built, all pass. The binding's README says so
  under "Build and test".
- **CocoaPods needs a UTF-8 locale.** In a shell whose locale isn't set, `pod install` fails with
  Ruby's `Encoding::CompatibilityError`; with `LANG=en_US.UTF-8` it runs.
- **The React Native package has no lockfile**, so it was installed with `npm install
  --no-package-lock`, which writes none.
