# The clock read gated at v0.5.4 and an all-zero MAC: recorded traces, Node, cargo and every Windows binding, no hardware

- **When:** 2026-12-07
- **Commit:** this change, on C ABI 36 (`main` at `f4d84ac`). No C ABI change.
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (`x86_64-pc-windows-gnu`) and the `wasm32-unknown-unknown` target; Node 24.16.0,
  TypeScript 7.0.2; Python 3.10.11; JDK 21.0.13 (Gradle 9.9.3); .NET SDK 10.0.404

What changed:

- **The clock read on a Shimmer3 before LogAndStream v0.5.4** is refused unsent, with the reason, as the other rungs
  of the feature ladder are (`Feature::RealTimeClockRead`). The Java driver reads the clock only from version code 6
  (`ShimmerBluetooth.initialiseStreaming`). The clock set is unchanged.
- **An all-zero Bluetooth MAC** is no address, as all 0xFF already was (`UtilShimmer.isValidMac`).
- The trace `older_shimmer3_v0_5_3_commands_refused` gains the clock read and its refusal. No other trace changed,
  and there are still 378.

Tried and taken back out: refusing an SD header whose sampling divider is 0. The first run below failed on it, in four
existing tests that read such a file on purpose, as the Java's `ShimmerSDLog` does (an infinite rate, the records
still read, no reorder window). The library reads it as before.

## Tests

| Run | Result |
|---|---|
| `cargo test --release --no-fail-fast` | First run, with an SD header's divider of 0 refused: 1,967 passed, 4 failed. All four read a divider of 0 on purpose: `an_empty_file_a_zero_divider_and_no_channels_are_read_not_refused` (`sd_data_file_cases`), `records_never_stamped_do_not_lengthen_a_recording_read_from_its_sd_data_file` (`java_driver_timestamps`), and `every_vector_unwraps_as_specified_in_an_sd_data_file` and `with_the_rate_unknown_a_zero_close_to_the_origin_is_rejected_not_placed` (`timeline_unwrap_vectors`). With the refusal and its test taken out: 1,970 passed across 116 suites |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| `cargo build --release`, and `--target wasm32-unknown-unknown` | built |
| WebAssembly, `node conformance/run_traces.mjs` | 378 of 378 traces and 9 of 9 Verisense vector files replayed identically (ABI 36) |
| TypeScript, `npm ci`, `npm run typecheck`, `npm run build`, `npm test` | typecheck clean, built; 609 of 609 |
| React Native, `node scripts/generate-core.mjs --check` and `npm test` | the generated core is what the header makes; 70 of 70 |
| Python 3.10.11, `python -m pytest -q` | 663 passed, 7 skipped (the Capture window tests, which need PySide6) |
| Java, `gradlew --no-daemon test checkJar captureTest` (JDK 21 by `-Dorg.gradle.java.home`) | 517 passed; checkJar passed; Capture's tests 101 passed |
| Android Capture, JVM: `gradlew :capture:testDebugUnitTest -x cargoNdk -PnativeDir=<the library's folder>` | 137 of 137 (19 classes) |
| C#, `dotnet test` | library 493, Capture 55, Capture UI 7: all passed |

The first run was stopped after its TypeScript build, by which point everything but the Rust tests had passed. Every
run in the table after the Rust tests' first run is from the second run, on the final code.

## Not run

- Swift, Dart and the Android AAR: no Swift toolchain, Dart SDK or NDK here. None of their code changed. They replay
  the one changed trace with the `readclock` call their replays already have.
- Any unit: a Shimmer3 before v0.5.4 is not on the bench, and no unit reports an all-zero MAC.
