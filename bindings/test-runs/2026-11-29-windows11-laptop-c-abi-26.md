# C ABI 26: the calibration dump, the inquiry and the status bytes, and the TypeScript session's promises

- **When:** 2026-11-29
- **Commit:** the commit that records this run, on `cc3a17c` (main)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the GNU host (`x86_64-pc-windows-gnu`; this machine's Visual Studio has no C++ workload, so no MSVC linker) and WinLibs gcc; `wasm32-unknown-unknown` for the WebAssembly build
  - Node 24.16.0, TypeScript 5.9.3
  - .NET SDK 10.0.404, the tests on .NET 8
  - JDK 21 (Temurin), and Gradle 8.14.3, whose daemon this machine's user Gradle properties put on JDK 11 for the Java binding; on JDK 21 for Android (the Android Gradle plugin needs 17)
  - Python 3.10.11
- **Units:** none. No rig file and no `HIL_RIG`, so the offline HIL touched no hardware.

What changed: C ABI 26 adds `calibration_dump`, `write_calibration_dump`, `inquiry_response`,
`inquiry_channel_ids`, `status_bytes` and `status_pushed`, over what the core already held, in
every binding, with three new traces (`calibration_dump_written`, `calibration_dump_erased`,
`inquiry_and_status_bytes`). The TypeScript `ShimmerSession` gains `writeCalibrationDump`,
`calibrationDump`, `setCrcMode`, `startStreamingAndLogging`, `stopStreamingAndLogging`,
`readConfigurationMemory`, `readExpansionBoardMemory`, `writeExpansionBoardMemory` and
`writeExpansionBoard`, and its `step` now makes the call before arming the wait. Traces were
regenerated with `SHIMMER_UPDATE_TRACES=1` for the two test files that write the new ones; only the
three new files appeared, and no existing trace changed. The suites ran on the working tree before
the commit; after them only formatting (rustfmt on the new Rust lines) and one sentence of the
header's comments changed.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release` | 109 suites, 1,789 passed, 0 failed. The three new traces written with `SHIMMER_UPDATE_TRACES=1` before it; no other trace file changed |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 339 of 339 traces and 9 of 9 Verisense vector files replayed identically (ABI 26) |
| TypeScript | `npm run typecheck`, `npm test`, `npm run build` (in `bindings/typescript`) | typecheck clean, 480 of 480 (the 3 new traces and 6 new session tests among them), and `dist/` built |
| React Native, the package's tests | `node scripts/generate-core.mjs`, then `npm test` (in `bindings/typescript/react-native`) | `cpp/NativeCoreFunctions.cpp` regenerated (467 functions), 40 of 40 |
| Java | `gradlew test` | 452 of 452 (339 trace replays) |
| Java: the jar, Capture and the HIL runners | `gradlew checkJar captureTest hilTest` | checkJar passed; Java Shimmer Capture's tests 61 of 61, the HIL runners' tests 28 of 28 |
| Java Shimmer Capture's checks | `gradlew runCapture -PcaptureArgs="--check recorded"`, then `"--check recorded-usb"` | 46 of 46 steps, and 19 of 19 |
| C# | `dotnet test --configuration Release` (in `bindings/csharp`) | LogAndStream.Tests 429 of 429, ShimmerCapture.Tests 29 of 29, UiTests 4 of 4 |
| Python | `python -m pytest -q` (in `bindings/python`) | 550 passed, on 3.10 |
| Python's offline HIL | `python -m pytest hil -q`, from the repository root | 67 passed, 8 skipped (they need a rig), 4 deselected |
| Python Capture | `python examples/capture --check recorded` and `--check recorded-usb` (in `bindings/python`, the binding's `src` on `PYTHONPATH`) | both passed: 42 and 13 steps |
| Android Capture's JVM tests | `gradlew :capture:testDebugUnitTest -PnativeDir=<target/release> -x :cargoNdk`, with `ANDROID_HOME` set to the SDK and Gradle on JDK 21 (`-Dorg.gradle.java.home`) | 99 passed |

**Not run:**

| What | Why |
|---|---|
| Dart, and Flutter Capture | no Dart or Flutter on this laptop. `lib/src/native.dart` was written by hand, as `tool/ffigen.dart` would write it (its functions in name order, the ABI version 26), and the binding, its replay and `test/abi_26_test.dart` were not compiled or run |
| Swift, and SwiftUI Capture | no Mac. The binding calls the header through the XCFramework, so only its wrappers and its replay changed; not compiled or run |
| Android, instrumented | no emulator run; the AAR replays the traces through the Java binding's replay |
| The web Capture page in Chrome | not changed; `test/capture.test.ts`, the app's check in Node, passed among the 480 |
| Any unit | not in this run |

## The review's fixes, 2026-11-30

- **Commit:** the commit that records this section, on the commit above
- **Where:** another Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the MSVC host (Visual Studio Build Tools); `wasm32-unknown-unknown` for the WebAssembly build. A fresh target directory
  - Node 24.16.0, TypeScript 5.9.3
  - .NET SDK 10.0.301, the tests on .NET 8
  - Amazon Corretto JDK 11.0.23, Gradle 8.14.3
  - Python 3.10.5, in a new virtual environment with pytest, bleak and pyserial
- **Units:** none.

What changed, after a review:

- `write_calibration_dump` refuses unsent, with a CONFIGURATION_RESULT that is not complete, a dump
  the firmware would not take whole: one outside 10 to 1024 bytes, or whose first two bytes say
  another number follow them than do. It used to refuse only more than 4097 bytes, by failing the
  protocol. The firmware (log-and-stream-common `Calibration/shimmer_calibration.c`,
  ShimCalib_ramWrite) NACKs a start declaring more than its 1024-byte calibration memory or less
  than the 8-byte version header, and applies a dump as soon as it has as many bytes as declared:
  so a longer dump was NACKed and reported as refused while logging, one declaring fewer bytes than
  sent was applied part-way and then reported not complete, and one declaring more was never
  applied and reported complete. An empty dump still writes nothing. The header, `ffi.rs`,
  `protocol.rs`, README.md and each binding's documentation say so.
- `status_bytes` and `status_pushed` are documented as what they are: the latest status received
  as of the last call that gave the core input, not necessarily the STATUS event being handled
  (with two statuses in one receive, both give the second's while the first's event is handled).
  Carrying them on the STATUS event would add a value to every status line of every trace, so the
  documentation changed, not the ABI.
- The TypeScript session's `startStreamingAndLogging` rejects at once, with the library's words,
  when the core refuses the start unsent (a DISCARDED and nothing sent), as
  `stopStreamingAndLogging` already did, instead of waiting out its 10 s.
- `bindings/HOST.md`'s table names the calibration dump's write and the ABI 26 queries.

New tests: `a_dump_the_firmware_would_not_take_whole_is_refused_unsent_and_an_empty_one_writes_nothing`
(`tests/session_calibration_writes.rs`, in place of the test of the old 4097-byte limit) failed
before the fix and passes after it; `the_status_bytes_are_the_latest_received_not_the_status_event_being_handled`
(`tests/abi.rs`) pins the documented behaviour and passed before and after; and the TypeScript
session's "a start of the two together that the library refuses unsent rejects at once, in its
words", whose core refusal is stood in for (no release the library connects to lacks START_SDBT),
waited out its 10 s before the fix and passes after it. No trace changed.

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release --no-fail-fast` | 109 suites, 1,790 passed, 0 failed |
| Core, built | `cargo build --release`, and `--target wasm32-unknown-unknown` | both built |
| WebAssembly | `node conformance/run_traces.mjs` | 339 of 339 traces and 9 of 9 Verisense vector files replayed identically (ABI 26) |
| TypeScript | `npm ci`, `npm run typecheck`, `npm run build`, `npm test` (in `bindings/typescript`) | typecheck and build clean, 481 of 481 |
| React Native, the package's tests | `node scripts/generate-core.mjs`, then `npm test` (in `bindings/typescript/react-native`) | `cpp/NativeCoreFunctions.cpp` regenerated unchanged, 40 of 40. `npm ci` does not apply: the package has no lock file |
| Python | `python -m pytest -q -p no:cacheprovider` (in `bindings/python`) | 550 passed, on 3.10 |
| C# | `dotnet test` (in `bindings/csharp`) | LogAndStream.Tests 429 of 429, ShimmerCapture.Tests 29 of 29, UiTests 4 of 4 |
| Java | `gradlew test --rerun-tasks` | 452 of 452 |

**Not run:** Dart and Swift (no toolchain here; only their documentation changed), the Java jar,
Capture and HIL runners' tasks, the Capture checks, Python's offline HIL, Android, and any unit.

## Again with #152 merged, 2026-11-30

Main gained an SD download that tells its ACK from a 0xFF that is not one (#152). With it merged, the
MSVC toolchain, in this branch's own target directory:

| Suite | Result |
|---|---|
| Core (Rust) and the C ABI | 109 suites, 1,800 passed, 0 failed |
| WebAssembly | 345 of 345 traces and 9 of 9 Verisense vector files replayed identically (ABI 26) |
| TypeScript | typecheck and build clean; 487 passed |
