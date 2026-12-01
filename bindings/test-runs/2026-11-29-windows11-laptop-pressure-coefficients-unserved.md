# A firmware that will not serve the pressure sensor's coefficients (DEV-1614)

- **When:** 2026-11-29
- **Commit:** the commit that records this run, on main at `cc3a17c`
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the GNU host (`x86_64-pc-windows-gnu`) and WinLibs gcc; `wasm32-unknown-unknown` for the WebAssembly build
  - Node 24.16.0, TypeScript 5.9.3
  - .NET SDK 10.0.404, the tests on .NET 8
  - JDK 21 (Temurin), and Gradle 8.14.3
  - Python 3.10.11
- **Units:** none. No rig file and no `HIL_RIG`, so the offline HIL touched no hardware.

What changed: the handshake goes on when the firmware refuses GET_PRESSURE_CALIBRATION_COEFFICIENTS
(a NACK, taken at once) or does not answer it (after 2 s), the BMP180's and BMP280's commands on a
Shimmer3 before version code 9 included. A DISCARDED event says why, and pressure and temperature
decode raw only, their calibrated values NaN for a BMP180, BMP280 or BMP390. No C ABI change. Three
new traces (`pressure_raw_only_refused`, `pressure_raw_only_unanswered`,
`pressure_raw_only_refused_shimmer3r`) were written with `SHIMMER_UPDATE_TRACES=1` for
`tests/pressure_coefficients_unserved.rs` alone; no existing trace changed, and the full suite then
passed without it.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release` | 1,783 passed, 0 failed (the 6 new tests among them) |
| The same, on the C ABI 28 commit (`d700d5f`) with this change applied | the same, in a scratch worktree | 1,813 passed, 0 failed; the change applied there with no conflict |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 339 of 339 traces and 9 of 9 Verisense vector files replayed identically (ABI 25) |
| TypeScript | `npm run typecheck`, `npm run build`, `npm test` (in `bindings/typescript`) | typecheck and build clean, 474 of 474 |
| Java | `gradlew test checkJar captureTest hilTest` | 451 of 451, checkJar passed, Java Shimmer Capture's tests 61 of 61, the HIL runners' tests 28 of 28 |
| C# | `dotnet test --configuration Release` (in `bindings/csharp`) | LogAndStream.Tests 428 of 428, ShimmerCapture.Tests 29 of 29, UiTests 4 of 4 |
| Python | `python -m pytest -q` (in `bindings/python`) | 549 passed, on 3.10 |
| Python's offline HIL | `python -m pytest hil -q`, from the repository root | 67 passed, 8 skipped (they need a rig), 4 deselected |

The change was broken twice on purpose in the core, each time restored from a copy:

- The NaN rule switched off: 3 of the 6 new tests failed, both Shimmer3 traces among them.
- The NACK not taken as an answer: the 2 refusal tests failed, both traces among them.

**Not run:**

| What | Why |
|---|---|
| Dart, and Flutter Capture | no Dart or Flutter on this laptop; nothing in the binding changed, only the traces it replays |
| Swift, and SwiftUI Capture | no Mac; nothing in the binding changed, only the traces it replays |
| React Native, the package's tests | no function changed, so `NativeCoreFunctions.cpp` is as it was |
| Android, instrumented, and Android Capture's JVM tests | not run; the AAR replays the traces through the Java binding's replay, which passed |
| The Java and Python Capture checks against the recorded sensor | not run; the recorded sensor serves the coefficients |
| Any unit | none refuses the command on this bench |
