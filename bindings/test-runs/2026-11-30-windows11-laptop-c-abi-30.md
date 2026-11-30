# C ABI 30: what to tell a person about the device's calibrations

- **When:** 2026-11-30
- **Commit:** the commit that records this run, on main at `c4b0cbe` (C ABI 29)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the GNU host (`x86_64-pc-windows-gnu`) and
    WinLibs gcc; `wasm32-unknown-unknown` for the WebAssembly build
  - Node 24.16.0, TypeScript 5.9.3
  - .NET SDK 10.0.404, the tests on .NET 8
  - JDK 21, and Gradle 8.14.3
  - Python 3.10.11
- **Units:** none.

## What changed

C ABI 30 adds what to tell a person about the device's calibrations. For a connection there is
`calibration_warning_count`, `calibration_warning_key` and `calibration_warning`, and an SD data
file's header has the same three as `sd_data_file_` calls.

Today there is one warning, `stale_ln_accel_default`.
- **When:** a Shimmer3 whose own low-noise accel calibration is the pre-2025 default record: offset
  2253 and sensitivity 92 on every axis, with the Kionix alignment.
- **Why it matters:** LogAndStream wrote that record before February 2025, and it reads about 17 %
  high on every Shimmer3.
- **The rule** is the Java driver's (SensorKionixAccel):
  - values alone decide it;
  - only a record read from the device counts;
  - the record stays in force, so decoded values are unchanged.

The recorded Shimmer3 (3E36, LogAndStream v1.01.005) holds the record in its calibration dump, and its
SD recording holds it in its header. Both are warned of as they are.

Each binding has it:

| Binding | Where |
|---|---|
| TypeScript | the `calibrationWarnings` getter on the protocol, the session and the SD data file |
| Java and Android | `getCalibrationWarnings()` on the protocol, the session and the SD data file |
| Python | the `calibration_warnings` property on the protocol, the session and the SD data file |
| C# | the `CalibrationWarnings` property on the protocol, the session and the SD data file |
| Swift | `calibrationWarnings` on the protocol and the SD data file |
| Dart | `calibrationWarnings` on the protocol, the session and the SD data file |

An SD session does not carry the calls yet, and no Capture app shows the warning yet.

Three new traces (`calibration_warning_stale_ln_accel_default`, `calibration_warning_none`,
`sd_calibration_warning_stale_ln_accel_default`) were written with `SHIMMER_UPDATE_TRACES=1` for
`tests/calibration_warnings.rs` alone. No existing trace changed.

The trace ops:
- **Protocol traces:** `calibrationwarnings` is a query.
- **SD traces:** `call  calibrationwarnings` answers with its warning lines alone.

The Java, Python, C# and TypeScript SD replays now refuse a call they do not know. Before, they took
any call other than `receive` for `finish`.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release --no-fail-fast` | 113 suites, 1,858 passed, 0 failed (5 new in `tests/calibration_warnings.rs`); `--test calibration_warnings --test abi` again after a line-width tidy, 5 and 46 |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 359 of 359 traces and 9 of 9 Verisense vector files replayed identically (ABI 30), before and after the tidy |
| TypeScript | `npm run typecheck`, `npm run build`, `npm test` (in `bindings/typescript`) | Typecheck and build clean, 508 of 508 on four full runs; one other run gave 507 and 1 failure whose output was not kept, which did not come back |
| React Native, the package's tests | `node scripts/generate-core.mjs`, `--check`, then `npm test` (in `bindings/typescript/react-native`) | `cpp/NativeCoreFunctions.cpp` regenerated (484 functions), 40 of 40 |
| Java | `gradlew test checkJar captureTest` | 474 of 474 (359 trace replays), checkJar passed (ABI 30), Java Shimmer Capture's tests 61 of 61 |
| C# | `dotnet test --configuration Release` (in `bindings/csharp`) | LogAndStream.Tests 451 of 451, ShimmerCapture.Tests 29 of 29, UiTests 4 of 4 |
| Python | `python -m pytest -q` (in `bindings/python`) | 577 passed, on 3.10 (360 trace replays) |

The Java, C#, Python and TypeScript runs came before the tidy. The tidy rewrapped a string's source
lines, doc comments and one signature: the warning's text is unchanged, and the Rust test holds it to
the Java driver's words.

**Each binding's new mapping was broken once on purpose.** Key and message were swapped in Java,
Python, C# and TypeScript, and in the WebAssembly replay. Both stale traces failed their replay in
each, protocol and SD alike; restored, every one passed.

## Not run here, and why

| What | Why |
|---|---|
| Dart, and Flutter Capture | No Dart or Flutter on this laptop. `lib/src/native.dart` was edited by hand, as `tool/ffigen.dart` would write it (the six functions in name order, the ABI version 30); the binding, its replay and its tests were not compiled or run |
| Swift, and SwiftUI Capture | No Mac. The binding's properties and its replay were written, not compiled or run |
| Android, instrumented, and Android Capture's JVM tests | Not run this time. The AAR replays the traces through the Java binding's replay, which passed |
| Java's HIL runners' tests and Python's offline HIL | Not run this time. Neither touches these calls |
| Any unit | Not in this run. The recorded Shimmer3 above is the device evidence |
