# C ABI 46: calibrations apart from a device

- **When:** 2026-12-18
- **Commit:** this change, C ABI 46, from `main` at `c6025210`
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC), the core built with `cargo build --release` and for
  `wasm32-unknown-unknown`; Node 24.16.0; Python 3.14.5; Temurin JDK 21.0.4; .NET SDK 10.0.301 (the
  tests on net8.0)
- **Hardware:** none

A host that shows, edits and saves calibrations with no device connected now has the library's own
rules for them: a calibration dump read and built (`logandstream_calibration_codec_parse_dump`,
`_start_dump`, `_add_record`, `_dump`), an inertial sensor's 21-byte record read and written
(`_parse_record`, `_record`, as the Java driver's parseCalParamByteArray and
generateCalParamByteArray), and each sensor's defaults by IMU, sensor ID and range
(`logandstream_default_calibration_ranges`, `_range`, `logandstream_calibration_codec_default`,
`logandstream_calibration_sensitivity_scale`, `logandstream_calibration_unit`). The device's own
dump is read and written by the same code as these, and the record maths is the one a connected
device's calibrations use. Every binding carries them, and every binding's pin moved to 46.

| What | Result |
|---|---|
| `cargo test --release` | 2,336 passed in 10 binaries, among them `tests/logandstream/calibration_codecs.rs`'s 23 and, in `tests/ffi/abi.rs`, `a_host_builds_and_reads_a_calibration_dump_apart_from_a_device`, `a_host_reads_each_sensors_default_calibration_apart_from_a_device` and `the_header_gives_the_abi_46_codes_the_library_uses`; the device's dump tests pass on the shared reader and writer |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| The WebAssembly build: `node conformance/run_traces.mjs` | 412 of 412 traces, 16 of 16 staged traces and 9 of 9 Verisense vector files replayed identically, at ABI 46 |
| TypeScript: `npm run typecheck`, `npm test` | clean; 755 passed, the new conformance test among them |
| React Native: `node scripts/generate-core.mjs`, then `--check` | regenerated, 698 functions; the check passes |
| Python: `pytest tests` | 716 passed, 7 skipped, `test_calibration_codecs.py`'s 9 among them |
| Java: `gradlew test` | 568 passed, `CalibrationCodecsTest`'s 9 among them |
| C# | `dotnet test`: the binding's 546, Capture's 55 and its headless window's 7 passed |
| Swift | not run: no Swift toolchain here. Written to the header; CI compiles it and runs `CalibrationCodecTests` |
| Dart | not run: no Dart here. `lib/src/native.dart` was brought to the header by hand, in the form `tool/ffigen.dart` writes (the script that wrote it reproduces 699 of the file's 700 existing declarations exactly; the other is ffigen's own rename of a NeuroLynQ parameter), with its constants regenerated from the header as that tool does; CI compares it with a fresh generation and runs `abi_46_test.dart` |

No hardware: nothing here reads a device. The calls read and write bytes the tests give them.
