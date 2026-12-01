# The configuration and the calibration dump read again, C ABI 29, and three Capture fixes (DEV-1542): recorded sensor, Node and cargo only, no hardware

> **Renumbered, and in part superseded.** The configuration read again is C ABI 34 now; the calibration dump read again is main's `read_calibration_dump` (ABI 27) (`2026-12-01-windows11-laptop-main-merged-abi-34.md`). This record is of the run as it was made, at the number it had then.

- **When:** 2026-11-27
- **Commit:** `f94f834` (the capture-parity branch, C ABI 28) with the DEV-1542 ABI 29 change applied
  (`DEV-1542_abi29`, `5196e40` the ABI and every binding, `beb2fce` the Capture page)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 (MSVC) and the `wasm32-unknown-unknown` target
  - Node 24.16.0, TypeScript 5.9
  - Python 3.11.9
  - JDK 21 (Gradle), .NET SDK 10.0.400
  - Chrome 158 (headless), for the Capture page's check
- **Units:** none. No link was opened: no Bluetooth, no COM port. The page ran against the recorded
  sensor (`?mock=1`).

What changed:

- `read_configuration` and `read_calibration_dump` (C ABI 29): from READY only, each re-reads from the unit
  (the configuration memory in chunks of 128 and then the inquiry; the calibration dump from address 0) and
  replaces the copy the library holds, with nothing written. Each ends with one COMMAND_RESULT (0x8E, how many
  bytes differ from what was held; 0x9A, not complete if the unit holds no dump the library reads). Refused
  unsent, with its result, on a Shimmer3 before LogAndStream v0.5.4 and v0.6.7. In the header (version 29), every
  binding, two traces (`configuration_read_again`, `calibration_dump_read_again`) and every replay (ops
  `readconfig`, `readcalibdump`).
- Capture, a failed first connect: the automatic reconnect no longer starts from a session whose connect has not
  completed, and the link to reconnect is cleared when an attempt begins. Before, a USB connect that failed after a
  Bluetooth session ended by reopening the Bluetooth session's device.
- Capture, a silent dock port: a USB connect that fails with no reply to the dock's first read logs one warning that a
  Shimmer3's dock lists two USB serial ports with the same name and the unit is on the other.
- Capture, Read from device and Read from sensor: Read from device now replaces the page's copy (over USB through the
  dock session's read), marks the bytes that differ from what the page held, takes the edit again and asks first if
  there are unsaved edits; Read from sensor on the Calibration tab asks for the dump again and refreshes the table.
  Both are held while the sensor streams or logs, with the reason; Read from sensor is held over USB.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release --no-fail-fast` | 1825 passed, 0 failed in 110 test binaries (1819 recorded at C ABI 28); `tests/session_calibration_writes.rs` holds the reads on the wire and writes the two traces, `tests/abi.rs` replays them through the C ABI |
| WebAssembly | `node conformance/run_traces.mjs` | 355 of 355 traces and 9 of 9 Verisense vector files replayed identically (ABI 29) |
| TypeScript | `npm run typecheck`, `npm test` in `bindings/typescript` | typecheck clean; 553 passed, 0 failed |
| React Native (Node only) | `npm test` in `bindings/typescript/react-native`, `node scripts/generate-core.mjs --check` | 40 passed, 0 failed; the generated functions are what the header makes (493) |
| Python | `python -m pytest`, the library built for Windows | 582 passed, 0 failed (580 before) |
| Java | `./gradlew cleanTest test checkJar` | 478 passed, 0 failed, 0 skipped (476 before); `checkJar` reports ABI 29 |
| C# | `dotnet test` | 450 passed, Capture 29, UI 4 (448 before) |
| Shimmer Capture (TypeScript), the page | `examples/capture/verify.mjs`, headless Chrome against `?mock=1&sdFolder=private&factory=1&stopLimitMs=3000&reconnectMs=50`, on ports of its own | all 49 checks passed, among them: a USB connect to a port that opens and never answers, after a Bluetooth session, does not reconnect and logs the hint once (with the two fixes taken out, that check fails: "a reconnect began"); Read from device replacing the held copy with a changed byte, marking it and taking the edit again; the question about unsaved edits answered Cancel and OK; Read from sensor replacing the held dump and refreshing the table; Read from device over USB through the dock session |

The recorded dock answers its next configuration read from a later part of its recording, so the page's Read from
device over USB reports a few bytes differing there: that is the recording, not a unit.

**Not run:**

| What | Why |
|---|---|
| Android (the AAR, `connectedDebugAndroidTest`) | no Android SDK or emulator here; it wraps the Java binding, which passed |
| Swift and Dart | no toolchain here: written by hand, `native.dart` as `tool/ffigen.dart` would write it, so CI may still show a difference |
| React Native on a device, and the C++ module | the generated functions were not compiled; the package's Node tests were run, and the generator's `--check` |
| Any unit over BLE, Bluetooth Classic or USB | none used. The re-reads are checked against the recorded Shimmer3R session and the library's scripted device, not a live unit; a real dock's two ports were not seen here |
