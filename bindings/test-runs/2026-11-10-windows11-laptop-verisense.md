# The Verisense part of every binding's tests that run on Windows, no hardware

The first run that counts the Verisense tests on their own, for the Verisense section of
[TESTED.md](../TESTED.md). It was made after the second generation's default alignment tests were
added (`tests/verisense_default_alignment.rs`).

- **When:** 2026-11-10
- **Commit:** `9511c67`, C ABI 21
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 (MSVC)
  - Node 24.16.0 and npm 11.13.0
  - Python 3.14.5, pytest 9.1.1
  - Java 11 (Amazon Corretto 11.0.23), Gradle 8.14.3
  - .NET SDK 10.0.301, the tests targeting net8.0
- **Units:** none. Everything here ran against the conformance traces, the Verisense vectors and the
  Java driver's recorded output.

The conformance set at this commit holds 289 traces, 21 of them a Verisense's: 10 sessions
(`verisense_session_*`), 7 firmware updates (`verisense_dfu_*`) and 4 factory reports
(`factory_report_verisense_*`). `conformance/verisense/` holds 8 vector files: requests, received,
payloads, operational configuration, data blocks, data files, calibration and firmware update.

## The tests

| Suite | Command | Verisense | The whole suite |
|---|---|---|---|
| Core and the C ABI | `cargo test --release --no-fail-fast` | the 17 `verisense_*` test targets: 434 passed, 0 failed, 0 ignored. `verisense_default_alignment` 6 of them | 1,473 passed, 0 failed, 0 ignored |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs <wasm>` | 8 of 8 Verisense vector files and 21 of 21 Verisense traces replayed identically | 289 of 289 traces (ABI 21) |
| Java | `./gradlew test --rerun-tasks -PnativeDir=<the release build>` | `VerisenseTest` 5, `VerisenseVectorsTest` 8 (a vector file each), `VerisenseSessionTest` 11: 24 run, 0 failures; and the 21 Verisense traces in `TraceReplayTest` | 359 run, 0 failures, 0 skipped |
| Python | `python -X utf8 -m pytest -q tests -k verisense` in `bindings/python`, with `SHIMMER_LOGANDSTREAM_LIBRARY` set | 42 passed: `test_verisense.py` 5, `test_verisense_vectors.py` 9, `test_verisense_session.py` 7, and the 21 Verisense traces in `test_traces.py` | 414 passed |
| TypeScript | `npm test` in `bindings/typescript`, with `SHIMMER_LOGANDSTREAM_WASM` set | the two Verisense test files, `verisense` 5 and `verisenseVectors` 9, and the 21 Verisense traces: 35 passed | 385 passed, 0 failed |
| C# | `dotnet test` in `bindings/csharp/tests/ShimmerResearch.LogAndStream.Tests`, then again with `--filter "DisplayName~erisense"` | 25 passed: 4 API tests (a session out of place, a firmware update's refusals, the calibration blob, the factory report) and the 21 Verisense traces. The binding has no Verisense vector replay | 352 passed |

## Not run here, and why

| What | Why |
|---|---|
| Swift | no Mac |
| Dart | no Dart toolchain on this machine |
| The Android instrumented tests, `AndroidVerisenseVectorsTest` among them | no emulator run in this sitting |
| React Native on a device or simulator | not in this sitting |
| Anything over a link | no binding has a Verisense link, and no HIL runner covers a Verisense |
