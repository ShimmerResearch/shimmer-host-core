# The reconnect policy in the C ABI 26, and Shimmer Capture's automatic reconnect (DEV-1542): no hardware

> **Renumbered.** Main took C ABI 26 to 29 for other changes on 29 to 30 November; the reconnect policy and every other call this branch added are C ABI 30 now, after the merge (`2026-11-30-windows11-laptop-main-merged-abi-30.md`). This record is of the run as it was made, at the number it had then.

- **When:** 2026-11-26
- **Commit:** `cc3a17c` (main after #143) with the DEV-1542 reconnect change applied, not yet committed
  (`DEV-1542_auto_reconnect`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 (MSVC), the `rust-toolchain.toml` channel, and the `wasm32-unknown-unknown` target
  - Node 24.16.0, TypeScript 5.9
  - Python 3.11.9
  - JDK 1.8.0 (Gradle), .NET SDK 10.0.400
  - Chrome 158 (headless), for the Capture page's check
- **Units:** none. No link was opened: no Bluetooth, no COM port. The page ran against the recorded
  sensor (`?mock=1`), whose link a test drops and whose next tries it refuses.

What changed: the reconnect policy of `src/reconnect.rs` (merged in #118) behind the C ABI
(`src/ffi/reconnect.rs`, `include/shimmer_logandstream.h`, version 26: 14 functions, `reconnect_*`);
twelve conformance traces, `reconnect_*`, in a new trace kind (`conformance/README.md`, Reconnect
traces); a `Reconnector` and `plan_stream_resume` in every binding (TypeScript also `autoReconnect`,
which runs one over timers); and Shimmer Capture (Rust), the web page: the **Reconnect automatically**
setting, the banner with Cancel, the retries, and the stream and the recording put back.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release --no-fail-fast` | CORE_COUNT; `tests/reconnect.rs` 39 of 39 (12 of them write the traces), `tests/abi.rs` replays the 12 traces through the C ABI and checks the header's defaults, a null handle and the plan's arguments |
| WebAssembly | `node conformance/run_traces.mjs` | 348 of 348 traces and 9 of 9 Verisense vector files replayed identically (ABI 26); 336 of 348 before the replay learned the new trace kind |
| TypeScript | `npm run typecheck`, `npm test` in `bindings/typescript` | typecheck clean; 495 passed, 0 failed (471 before: 12 traces and 12 tests in `test/reconnect.test.ts`) |
| Python | `python -m pytest`, the library built for Windows | 569 passed, 0 failed (546 before: 12 traces and 11 tests) |
| Java | `./gradlew test checkJar` | 466 passed, 0 failed (448 before: 12 traces and 6 tests) |
| C# | `dotnet test` | 441 passed, Capture 29, UI 4 (425 before: 12 traces and 4 tests) |
| React Native, the package's tests | `npm test`, and `node scripts/generate-core.mjs --check` | 40 passed; the generated native core holds all 475 functions of the header and `Core` |
| Shimmer Capture (Rust), the page | `examples/capture/verify.mjs`, the checks on this change, in headless Chrome against `?mock=1&reconnectMs=50` | passed: a drop mid-stream and mid-recording, with two tries refused, brought the stream back and the recording on in a new file; a drop with nothing running started nothing; Cancel on the banner ended a reconnect for good; with the setting off a drop was only reported; nothing went wrong on the page |

**Not run:**

| What | Why |
|---|---|
| The whole of `verify.mjs` | its calibration check ("the gyro at the range in use") fails at `cc3a17c` with and without this change, and each check starts where the last left the page, so the checks after it did not run; the checks above ran in a copy with the unrelated ones left out, from the connect check to the disconnect and then the three on this change. The first nine (through the configuration write) passed in the full run |
| Android (the AAR, `connectedDebugAndroidTest`) | no Android SDK or emulator here; the app shares the Java binding's sources, which passed |
| Swift, Dart and Flutter | not available on this machine: the Swift package and the Dart package were written without their toolchains, `native.dart` by hand as `tool/ffigen.dart` would write it, so CI may still show a difference there |
| React Native on a device or emulator | the 14 new functions of the native core are checked against the header and `Core`, not called on one |
| Any unit over BLE or Bluetooth Classic | none used: the drop and return were the recorded sensor's. The firmware's lost-link behaviour that `plan_stream_resume` assumes (stream stopped, SD log left running) is read from `log-and-stream-common`'s source, not observed on a unit |
| The page reconnecting by itself on BLE and Classic | needs a unit; the page's `abandon` for BLE (`gatt.disconnect()`) and its reopening of a `BluetoothDevice` and a serial port are not exercised by the recorded sensor |
