# The calibration dump as bytes and the bytes the firmware rewrites, C ABI 27 (DEV-1542): recorded sensor, Node and cargo only, no hardware

> **Renumbered, and in part superseded.** Main took C ABI 26 to 29 for other changes. Its `calibration_dump` and `write_calibration_dump` (ABI 26) and `read_calibration_dump` (ABI 27) are the calibration dump's calls now, and the bytes the firmware rewrites on a write are C ABI 30 (`2026-11-30-windows11-laptop-main-merged-abi-30.md`). This record is of the run as it was made, at the number it had then.

- **When:** 2026-11-27
- **Commit:** `b487b29` (the capture-parity branch, C ABI 26) with the DEV-1542 ABI 27 change applied
  (`DEV-1542_abi27`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 (MSVC) and the `wasm32-unknown-unknown` target
  - Node 24.16.0, TypeScript 5.9
  - Python 3.11.9
  - JDK 21 (Gradle), .NET SDK 10.0.400
  - Chrome 158 (headless), for the Capture page's check
- **Units:** none. No link was opened: no Bluetooth, no COM port. The page ran against the recorded
  sensor (`?mock=1`).

What changed: `calibration_dump` and `write_calibration_dump` (the dump's bytes as the device holds
them, and a whole dump written with `write_calibration`'s safety), and `config_rewritten_range_count`,
`_start`, `_length` and `_mask` (the MAC and the configuration-file flag's bit, which a read-back must
not hold against the firmware), in the header (version 27), every binding, the traces
(`calibration_dump_read_and_written`, `config_rewritten_by_the_firmware`) and every replay; and in the
TypeScript Capture app, Save and Load of the raw dump as a `.bin` behind the same question as a write,
and the read-back check by the library's ranges.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release` | 1796 passed, 0 failed (1791 recorded at C ABI 26); `tests/config_write.rs` and `tests/session_calibration_writes.rs` write the two traces, `tests/abi.rs` replays them through the C ABI |
| WebAssembly | `node conformance/run_traces.mjs` | 350 of 350 traces and 9 of 9 Verisense vector files replayed identically (ABI 27) |
| TypeScript | `npm run typecheck`, `npm test` in `bindings/typescript` | typecheck clean; 538 passed, 0 failed |
| Python | `python -m pytest`, the library built for Windows | 574 passed, 0 failed (569 before) |
| Java | `./gradlew test checkJar` | 470 passed, 0 failed (466 before) |
| C# | `dotnet test` | 444 passed, Capture 29, UI 4 (441 before) |
| Shimmer Capture (TypeScript), the page | `examples/capture/verify.mjs`, headless Chrome against `?mock=1&sdFolder=private&factory=1&stopLimitMs=3000&reconnectMs=50` | all 44 checks passed, among them the new one: the dump saved raw as a `.bin`, a bad file refused, a good one held and nothing written, the question declined then answered, the dump written and read back |

**Not run:**

| What | Why |
|---|---|
| Android (the AAR, `connectedDebugAndroidTest`) | no Android SDK or emulator here; it shares the Java binding's sources, which passed |
| Swift and Dart | no toolchain here: written by hand, `native.dart` as `tool/ffigen.dart` would write it, so CI may still show a difference |
| React Native | `generate-core.mjs` was rerun for the new functions; the package's own tests and a device were not run |
| Any unit over BLE, Bluetooth Classic or USB | none used. The dump write is checked against the recorded sensor and the scripted device of the Rust tests, not a unit; over the dock the app keeps its own list of the rewritten bytes |
