# The LSL stream at C ABI 40 on macOS, after the fixes (DEV-1685)

The run before this one ([run](2026-12-10-macmini-m2-lsl-abi-40.md)) found the outlet not linking
on macOS or iOS, the Swift tests not compiling, Dart's tests not loading, and Dart's `native.dart`
not as ffigen writes it. This run is the same checks after the fixes.

- **When:** 2026-12-10
- **Commit:** the change that adds this file, on the `DEV-1685_lsl_core_rules` branch after
  `c90ada57` (`native.dart` regenerated)
- **Where:** a Mac mini (Apple M2, `Mac14,3`), macOS 26.5.2 (25F84); the iPhone 17 Pro Simulator on
  iOS 26.5
- **Toolchains:** as the run before: Rust 1.99.0 with clippy and rustfmt, CMake 4.5.1, Xcode 26.6
  (17F113), Swift 6.3.3, Dart 3.14.3, Node 26.14.0
- **Units:** none. Nothing ran against Shimmer hardware.

## The fixes

1. **`lsl-outlet/build.rs` on Apple platforms** (`apple()`): CMake is given `-DLSL_FRAMEWORK=OFF`,
   so liblsl builds `liblsl.a` and not `lsl.framework`; `CMAKE_OSX_ARCHITECTURES` from the target;
   for iOS, `CMAKE_SYSTEM_NAME=iOS` and the `iphoneos` or `iphonesimulator` SDK; and
   `CMAKE_OSX_DEPLOYMENT_TARGET` as `rustc --print deployment-target` gives it for the target, so
   liblsl is built for the OS the library is linked for. A first try defaulted it to iOS 13.0, the
   Swift package's: `aarch64-apple-ios` then failed to link, `Undefined symbols for architecture
   arm64: "___chkstk_darwin"`, liblsl built for 13.0 linked for rustc's 10.0. Both an
   `IPHONEOS_DEPLOYMENT_TARGET=13.0` build and a 10.0 build then linked. Android is unchanged.
2. **`VerisenseVectorTests.swift` lines 204 and 208:** the literal tab characters in string
   literals written as `\t`; the strings are the same.
3. **`bindings/dart/lib/src/session.dart:105`:** `(l as KeepAliveLink).keepAlive`. `KeepAliveLink`
   is an interface that does not extend `Link`, so `l is KeepAliveLink` does not promote `l`.

## Results

| What | Command | Result |
|---|---|---|
| Core | `cargo test --release` | passed: 1,998 in 117 suites, 0 failed |
| Core with the outlet | `cargo test --release --workspace --features lsl-outlet` | **passed:** 2,001 in 120 suites, 0 failed, among them `a_host_opens_an_lsl_outlet_for_a_described_stream_where_the_build_has_one` and the outlet crate's own tests |
| Clippy | `cargo clippy --release --workspace --features lsl-outlet --all-targets -- -D warnings` | clean |
| The outlet for each Apple target | `cargo build --release --features lsl-outlet --target <t>`, each from a clean outlet build, no deployment target set | **all five build**, with no "built for newer version" linker warning: `aarch64-apple-darwin` (liblsl macOS 11.0, arm64), `x86_64-apple-darwin` (macOS 10.12, x86_64), `aarch64-apple-ios` (iOS 10.0, arm64), `aarch64-apple-ios-sim` (Simulator 14.0, arm64), `x86_64-apple-ios` (iOS 10.0, x86_64) |
| Swift on macOS | `swift test` in `bindings/swift`, against the XCFramework built at `a58abf16` (the core unchanged since) | **passed:** 85 tests in 17 suites, the ABI test (`libraryAbiVersion() == 40`) among them; no warnings |
| Swift on the iOS Simulator | `xcodebuild test -scheme ShimmerHostCore-Package -destination 'platform=iOS Simulator,name=iPhone 17 Pro,OS=26.5'` | **failed, three times:** `ShimmerHostCoreBLETests` ran (5 of 5 passed), then `xctest encountered an error (The test runner timed out while preparing to run tests.)` for `ShimmerHostCoreTests`. The same with `-only-testing:ShimmerHostCoreTests -parallel-testing-enabled NO`. No crash report. Not investigated further |
| Dart: analyze | `dart analyze --fatal-infos` | no issues |
| Dart: ffigen | `dart run tool/ffigen.dart && git diff --exit-code lib/src/native.dart` | no difference |
| Dart: the tests | `dart test` | **passed:** 510 of 510 |

The TypeScript and WebAssembly results of the run before stand: nothing they build changed.

## Not run

- **`dart format --set-exit-if-changed`:** not one of CI's checks. It would change 17 of the
  package's 38 Dart files at `c90ada57`, before these fixes, `session.dart` among them; nothing
  here was reformatted.
- **`cargo fmt --check`:** the crate is not rustfmt-clean at `a58abf16` (`src/audio.rs` among
  others); only `lsl-outlet/build.rs` was formatted with rustfmt.
- **The outlet on an iPhone or in the Simulator,** and in the XCFramework: `build-xcframework.sh`
  builds without `--features lsl-outlet`, and the Swift binding does not wrap the LSL calls.
- **The outlet for Android:** no NDK on this Mac; `build.rs` still builds liblsl for the host there.
- **Anything against a unit:** not asked for.
