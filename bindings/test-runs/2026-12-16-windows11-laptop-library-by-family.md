# The library by product family, the ten restructure branches together (DEV-1737)

- **When:** 2026-12-16
- **Commit:** this change at `c8c14201`, on C ABI 44, merged with `main` at `57de9bbf`
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC), the core built with `cargo build --release`; Node 24.16.0; Python 3.10.5;
  Corretto JDK 17.0.21 with the Gradle wrapper, and JDK 21 for Android; .NET SDK 10.0.301; Dart 3.14.2 with its
  Flutter
- **Hardware:** none

DEV-1737's ten branches merged in their order, each brought up to `main`: the Rust modules by family, the C names
by family (C ABI 44), a namespace per family in each binding, the conformance traces in a folder per family, and
the integration tests in one test binary per family. **Every suite that runs here passed.**

## What ran

| What | Result |
|---|---|
| `cargo test --release --no-fail-fast` | 2,308 passed, 0 failed, in 10 test binaries |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| `cargo build --release`, and for `wasm32-unknown-unknown` | built |
| `node conformance/run_traces.mjs` | 412 of 412 traces identical at C ABI 44; 16 of 16 staged; 9 of 9 Verisense vector files |
| TypeScript: `npm run typecheck`, `build`, `example:build`, `npm test` | 748 of 748 |
| React Native: `npm test`; the example's `conformance` and `typecheck` | 71 of 71; 412 traces and 9 vector files bundled |
| Python: `pytest` | 713 passed |
| Java: `gradlew test checkJar captureTest` | 558 and 101 passed; the jar check passed |
| Android: `gradlew :capture:testDebugUnitTest` | 137 run, 0 failed, 49 skipped |
| C#: the binding's tests, Shimmer Capture's, its headless window's | 536, 55 and 7 passed |
| Dart: `dart analyze --fatal-infos`, `dart test` | no issues; 551 passed |
| Flutter Capture: `flutter test` | 27 passed |

## Two faults the first pass found

Both were in how the branches met, and both are fixed in this change:

- **Java did not compile its tests.** The traces' branch added `TraceReplayTest.trace` for its own package, and
  the namespaces' branch moved four tests that call it into `logandstream`. It is public now.
- **`flutter analyze` reported three unused imports** in the Flutter Capture app: files that imported the common
  library and used only names that had moved to `logandstream.dart`.

The Java, Android, Dart and Flutter rows above are from the run after those fixes. The other rows are from the
pass just before it, which the fixes do not reach: they change one Java test file and three Dart files of the app.

## What this does not show

- **Swift.** The Swift binding and its Capture app were not compiled: that needs a Mac.
- **Linux and macOS.** Nothing ran on either.
- **`flutter analyze --fatal-infos` exits 1 here** on 12 notes that `package:flutter/material.dart` is deprecated,
  as it does on `main` with this Flutter. It reports nothing else.
- **Android's instrumented tests** and the AAR (no NDK here).
- **Hardware.** No unit was connected.
