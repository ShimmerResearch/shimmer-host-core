# The stream's time anchor and the configuration views, C ABI 28 (DEV-1542): recorded sensor, Node and cargo only, no hardware

> **Renumbered.** The stream's time anchor and the configuration views are C ABI 30 now, after main took 26 to 29 (`2026-11-30-windows11-laptop-main-merged-abi-30.md`). This record is of the run as it was made, at the number it had then.

- **When:** 2026-11-27
- **Commit:** `e117c33` (the capture-parity branch, C ABI 27) with the DEV-1542 ABI 28 change applied
  (`DEV-1542_abi28`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 (MSVC) and the `wasm32-unknown-unknown` target
  - Node 24.16.0, TypeScript 5.9
  - Python 3.11.9
  - JDK 21 (Gradle), .NET SDK 10.0.400
  - Chrome 158 (headless), for the Capture page's check
- **Units:** none. No link was opened: no Bluetooth, no COM port. The page ran against the recorded
  sensor (`?mock=1`).

What changed: `stream_timeline` (what places a stream on the time axis: the host's clock at the first
packet, or the device's real-time clock once a read of it was made before the stream, exact to the tick on
a Shimmer3R, with the clock's skew and the uncertainty), `config_sensor_unavailable` (why a sensor cannot be
turned on), `config_exg_mode_count`, `_label`, `_sensor`, `config_exg_mode` and `config_set_exg_mode` (the ExG
modes as a picker's choices), `config_rate_row_count` and `config_rate_row` (each enabled sensor's rate
against the sampling rate) and `config_setting_gate` (why the event-channel, audio and TCXO settings are
held), in the header (version 28), every binding, three traces (`stream_timeline`,
`config_host_views_gsr`, `config_host_views_exg`) and every replay. A stream with no clock read is
unchanged: every earlier trace replays as before. In the TypeScript Capture app the sensor's clock, read
before the stream, now places the stream in the library, so the plot's time axis and the recording's
`Timestamp_Unix_CAL` are the library's `System_Timestamp_Plot`; `UnixClock`, the ExG mode helpers and the
rate coverage helpers are gone, replaced by the library's calls; and sensors and settings the library holds
back show with its reason.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release` | 1819 passed, 0 failed (1796 recorded at C ABI 27); `tests/stream_timeline.rs` and `tests/config_host_views.rs` write the three traces, `tests/abi.rs` replays them through the C ABI |
| WebAssembly | `node conformance/run_traces.mjs` | 353 of 353 traces and 9 of 9 Verisense vector files replayed identically (ABI 28) |
| TypeScript | `npm run typecheck`, `npm test` in `bindings/typescript` | typecheck clean; 539 passed, 0 failed |
| React Native (Node only) | `npm test` in `bindings/typescript/react-native`, `node scripts/generate-core.mjs --check` | 40 passed, 0 failed; the generated functions are what the header makes (491) |
| Python | `python -m pytest`, the library built for Windows | 580 passed, 0 failed (574 before) |
| Java | `./gradlew test checkJar` | 476 passed, 0 failed, 0 skipped (470 before); `checkJar` reports ABI 28 |
| C# | `dotnet test` | 448 passed, Capture 29, UI 4 (444 before) |
| Shimmer Capture (TypeScript), the page | `examples/capture/verify.mjs`, headless Chrome against `?mock=1&sdFolder=private&factory=1&stopLimitMs=3000&reconnectMs=50`, on ports of its own | all 44 checks passed, among them the stream clock line (the sensor's clock, read before the stream, places it, aligned to the packet counter), `Timestamp_Unix_CAL` moving with the device's time, the ExG picker, the rate rows, the held ExG sensors with the boards named and the held TCXO setting |

**Not run:**

| What | Why |
|---|---|
| Android (the AAR, `connectedDebugAndroidTest`) | no Android SDK or emulator here; it wraps the Java binding, which passed |
| Swift and Dart | no toolchain here: written by hand, `native.dart` as `tool/ffigen.dart` would write it, so CI may still show a difference |
| React Native on a device, and the C++ module | the generated functions and the two helpers for out-parameters (`outputs`) were not compiled; the package's Node tests were run |
| Any unit over BLE, Bluetooth Classic or USB | none used. The clock placement is checked against the recorded Shimmer3R session and a real recording's rows, not a live unit: the Shimmer3's placement (the clock taken forward, no counter alignment) and the effect of a host clock more than 256 s from the device's were not seen on hardware |
