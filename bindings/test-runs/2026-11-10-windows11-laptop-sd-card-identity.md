# The SD card's model and CID (#88): every binding's tests that run on Windows, no hardware

- **When:** 2026-11-10
- **Commit:** `fef6ff6`, #88's branch, with main through #97 merged in (C ABI 20)
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Business 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 (MSVC), linking with MSVC 14.51 from Visual Studio Build Tools 2026, in its x64
    developer environment (see finding 2)
  - Node 24.16.0 and npm 11.13.0
  - Python 3.14.5, in a venv with pytest 9.2.0; and Python 3.10.5
  - Java 11 (Amazon Corretto 11.0.23), Gradle 8.14.3
  - .NET SDK 10.0.301, the tests targeting net8.0
- **Units:** none. Everything here ran against the conformance traces, the vectors and the recorded sensor.

#88 adds three factory report traces (`factory_report_sd_card_identity`,
`factory_report_sd_card_cid_as_printed`, `factory_report_shimmer3_sd_card_identity`). The
WebAssembly, TypeScript, Java, C# and Python replays each count three more than C ABI 20's run on
this laptop ([run](2026-11-06-windows11-laptop-c-abi-20.md)), one for each trace. The core's count
also takes in #96 and #97, which came after that run.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core and the C ABI | `cargo test --release --no-fail-fast` | 1,448 passed, 0 failed, 0 ignored |
| The shared library | `cargo build --release` | built |
| Core, a debug build, which CI does not run | `cargo test --no-fail-fast` | **failed:** 1,447 of 1,448. See finding 1 |
| clippy | `cargo clippy --release --all-targets -- -D warnings -A clippy::collapsible_match` | nothing new: main's own `tests/names.rs:799` |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 272 of 272 traces and 8 of 8 Verisense vector files replayed identically (ABI 20) |
| TypeScript | `npm ci`, `npm run typecheck`, `npm run build`, `npm run example:build`, `npm test` | typecheck and builds clean; 367 passed, 0 failed |
| Java | `./gradlew test checkJar --rerun-tasks --console=plain` | 340 run, 0 failures, 0 skipped |
| C# | `dotnet test tests/ShimmerResearch.LogAndStream.Tests --configuration Release` | 333 passed |
| Shimmer Capture (Avalonia) | `dotnet test examples/Capture/ShimmerCapture.Tests --configuration Release` | 14 passed |
| Python, on 3.14 and on 3.10 | `python -m pytest -q` in `bindings/python` | 394 passed on each |
| HIL, the checks that need no hardware | `python -m pytest hil -q` | 64 passed, 8 skipped (they need a rig), 4 deselected |

## Not run here, and why

| What | Why |
|---|---|
| Python 3.9, the oldest supported | not installed on this machine; 3.10 ran instead |
| React Native, the package's tests | it has no lockfile, so `npm ci` cannot install it, and an install outside a lockfile was not done |
| Shimmer Capture (Avalonia)'s UI test | not one of CI's steps; not run in this sitting |
| Swift and its Capture | no Mac |
| Dart and Flutter | no Dart toolchain on this machine |
| The Android instrumented tests and the Android Capture | no emulator run in this sitting |
| The web page's check (`verify.mjs`) | not run in this sitting |
| Anything over BLE, Bluetooth Classic or USB | the report is read from text, and its tests give it the lines the firmware prints |

## Findings

1. **A debug build fails one test, on main too.**
   `config_settings_cases::a_range_change_writes_the_connected_device_s_own_calibration_for_the_new_range`
   panics with `attempt to subtract with overflow` in `tests/common/trace.rs`, `time()`, which takes
   `WALL_MINUS_MONOTONIC` from the wall time it is given: the test asks for a time before that
   origin. A release build wraps the subtraction and passes, and CI runs only release, so CI has
   never seen it. It failed the same way on main at `e775604` (with the GNU toolchain), so it is
   older than #88.
2. **On this machine, MSVC links only from a developer environment.** Started from a plain shell,
   rustc picked a Visual Studio install that has no x64 C runtime, and every link failed with
   `LNK1104: cannot open file 'libcmt.lib'`. The Build Tools install has it, and running from its
   `vcvars64.bat` environment linked everything. This is the machine's setup, not the repo's.
