# Main merged into the capture-parity branch: this branch's calls are C ABI 30 (DEV-1542): recorded sensor, Node and cargo only, no hardware

- **When:** 2026-11-30
- **Commit:** `c4b0cbe` (main, C ABI 29) merged into `DEV-1542_capture_parity`
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC) and the `wasm32-unknown-unknown` target; Node 24.16.0, TypeScript 5.9;
  Python 3.11.9; JDK 21 (Gradle); .NET SDK 10.0.400

What changed:

- Main took C ABI 26 to 29 for other changes (the calibration dump as bytes, the inquiry and status bytes, the
  clock set to a given time, the checksum mode the handshake turns on, the Verisense algorithm hub). This
  branch had used the same numbers for different calls, so everything it adds is one step, C ABI 30: the
  reconnect policy (`reconnect_*`), the configuration bytes the firmware rewrites (`config_rewritten_range_*`),
  the stream's time anchor (`stream_timeline`), the host views of a configuration (`config_sensor_unavailable`,
  the ExG modes, rate rows, `config_setting_gate`) and `read_configuration`.
- The calibration dump as bytes and the calibration dump read again are main's: `calibration_dump` (null until
  a whole dump is held), `write_calibration_dump` and `read_calibration_dump`. This branch's own versions of
  them, the trace `calibration_dump_read_and_written` and the tests of them are dropped; the Capture page, the
  TypeScript session and the tests take main's forms (`calibrationDump` is null before the dump is read, and
  `ShimmerSession.readCalibrationDump()` resolves with the dump and rejects if none was read).
- The Capture page's Read from sensor uses `readCalibrationDump()` as main has it; Read from device uses
  `read_configuration`.

## Tests

| Run | Result |
|---|---|
| `cargo test --release` | 1,898 passed, 0 failed (every trace replays through the C ABI) |
| TypeScript, `node --test test/*.test.ts`, `tsc` of the source, tests and examples | 570 passed, 0 failed; typecheck clean; the Capture page's serial and plot tests 11 of 11 |
| WebAssembly, `node conformance/run_traces.mjs` | 373 of 373 traces and 9 of 9 Verisense vector files replayed identically (ABI 30) |
| Python, `pytest` | 606 passed |
| Java, `gradlew test` | 496 passed, 0 failed |
| C#, `dotnet test` | library 469, Capture 29, Capture UI 4: all passed |

## Not run

- Dart, Swift, Android and React Native: not built. Their sources were merged by hand (the React Native native
  core was regenerated with `scripts/generate-core.mjs`; Dart's `native.dart` is still hand-edited).
- The Capture page's `verify.mjs` in headless Chrome, and any hardware: the units were not used for this merge.
