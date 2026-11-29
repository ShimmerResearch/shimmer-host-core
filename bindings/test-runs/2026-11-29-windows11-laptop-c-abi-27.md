# C ABI 27: the factory test's text as it comes, the clock set to a given time or left alone, and the inquiry and the calibration dump read again

- **When:** 2026-11-29
- **Commit:** the commit that records this run, on the C ABI 26 commit (`48f3f92`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the GNU host (`x86_64-pc-windows-gnu`; this machine's Visual Studio has no C++ workload, so no MSVC linker) and WinLibs gcc; `wasm32-unknown-unknown` for the WebAssembly build
  - Node 24.16.0, TypeScript 5.9.3
  - .NET SDK 10.0.404, the tests on .NET 8
  - JDK 21 (Temurin), and Gradle 8.14.3
  - Python 3.10.11
- **Units:** none. No rig file and no `HIL_RIG`, so the offline HIL touched no hardware.

What changed: C ABI 27 adds the factory test's report as it comes (FACTORY_TEST_REPORT_TEXT, event
42), `set_real_time_clock_at`, `set_auto_clock` and `auto_clock`, `inquire` and
`read_calibration_dump`, in every binding, with six new traces (`clock_set_to_a_given_time`,
`inquiry_asked_again`, `calibration_dump_read_again`, `calibration_dump_read_again_erased`,
`auto_clock_off`, `factory_test_report_text`). The TypeScript, Python, C#, Dart and Java sessions
have them; the TypeScript session's `factoryTest` also takes an `AbortSignal`, and it has
`whenFactoryTestIdle`.

Traces were regenerated with `SHIMMER_UPDATE_TRACES=1`. Besides the six new files, nine
`factory_test_*` traces changed, by 278 added `event factorytestreporttext` lines and nothing else:
no line was removed or changed. In each of the 19 Bluetooth factory test results the traces hold,
the parts before it, joined, are its report; the dock's three, which make no parts, did not change.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release` | 109 suites, 1,803 passed, 0 failed; again after the last formatting change, the same |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 345 of 345 traces and 9 of 9 Verisense vector files replayed identically (ABI 27) |
| TypeScript | `npm run typecheck`, `npm run build`, `npm test` (in `bindings/typescript`) | typecheck and build clean, 491 of 491 (the 6 new traces and 5 new session tests among them) |
| React Native, the package's tests | `node scripts/generate-core.mjs`, `--check`, then `npm test` (in `bindings/typescript/react-native`) | `cpp/NativeCoreFunctions.cpp` regenerated (472 functions), 40 of 40 |
| Java | `gradlew test` | 458 of 458 (345 trace replays) |
| Java: the jar, Capture and the HIL runners | `gradlew checkJar captureTest hilTest` | checkJar passed; Java Shimmer Capture's tests 61 of 61, the HIL runners' tests 28 of 28 |
| Java Shimmer Capture's checks | `gradlew runCapture -PcaptureArgs="--check recorded"`, then `"--check recorded-usb"` | 46 of 46 steps, and 19 of 19, the factory test's chips suite among them |
| C# | `dotnet test --configuration Release` (in `bindings/csharp`) | LogAndStream.Tests 435 of 435, ShimmerCapture.Tests 29 of 29, UiTests 4 of 4 |
| Python | `python -m pytest -q` (in `bindings/python`) | 556 passed, on 3.10; the 4 new session tests then run on their own, passed |
| Python's offline HIL | `python -m pytest hil -q`, from the repository root | 67 passed, 8 skipped (they need a rig), 4 deselected |
| Python Capture | `python examples/capture --check recorded` and `--check recorded-usb` (in `bindings/python`, the binding's `src` on `PYTHONPATH`) | both passed: 42 and 13 steps |
| Android Capture's JVM tests | `gradlew :capture:testDebugUnitTest -PnativeDir=<target/release> -x :cargoNdk`, with `ANDROID_HOME` set to the SDK and Gradle on JDK 21 (`-Dorg.gradle.java.home`) | 99 passed |

Each binding's new mapping was broken once on purpose, and its replay failed, then restored:

| Binding | Broken | Caught by |
|---|---|---|
| Python | `set_real_time_clock_at` sends one millisecond more | `clock_set_to_a_given_time` |
| C# | `Inquire` calls `read_calibration_dump` | `inquiry_asked_again` |
| Java | `setAutoClock` inverted | `auto_clock_off`, the call on line 72 |
| TypeScript | FACTORY_TEST_REPORT_TEXT's text left empty | every `factory_test_*` trace with a report, and `factory_test_report_text` |

**Not run:**

| What | Why |
|---|---|
| Dart, and Flutter Capture | no Dart or Flutter on this laptop. `lib/src/native.dart` was written by hand, as `tool/ffigen.dart` would write it (its functions in name order, its constants in the header's, the ABI version 27), and the binding, its replay and its tests were not compiled or run |
| Swift, and SwiftUI Capture | no Mac. The binding's wrappers, its replay and the SwiftUI app's event switch changed; not compiled or run |
| Android, instrumented | no emulator run; the AAR replays the traces through the Java binding's replay |
| The web Capture page in Chrome | not changed; `test/capture.test.ts`, the app's check in Node, passed among the 491 |
| Any unit | not in this run |
