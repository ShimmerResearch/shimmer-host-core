# Settings on the running device, C ABI 30: every binding that builds here, and the demo pages against three units

> Renumbered since: this run was at the interim C ABI 30 of the capture-parity branch. On `main`'s numbering the call is C ABI 35; see `2026-12-01-windows11-laptop-running-settings-abi-35.md` for the same code on it.

- **When:** 2026-11-27
- **Commit:** `296e58f` (branch `DEV-1541_live_set_sensors`, on the C ABI 29 capture-parity branch at `63a1faf`),
  with the documentation corrections of the day after it
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 (MSVC) and the `wasm32-unknown-unknown` target
  - Node 24.16.0, TypeScript 5.9
  - Python 3.11.9
  - JDK 21 (Gradle), .NET SDK 10.0.400
  - Chrome 158, driven over its debugging port, for the demo pages
- **Units:** three, over Bluetooth Low Energy from Chrome (and one read-back over the Python binding's
  BLE link):
  - 5A9A, a Shimmer3R ECG/EMG/Resp (SR47-8-1) on LogAndStream v1.01.027
  - B220, a Shimmer3R IMU
  - 813F, a Shimmer3 with the GSR board

What changed:

- `write_running_settings` (C ABI 30): from READY only, the sampling rate, the enabled sensors' three bytes
  (configuration bytes 3 to 5), the GSR range and the internal expansion power go to the unit by the setting
  commands the Java driver sends to a running device (SET_SAMPLING_RATE, SET_SENSORS, SET_GSR_RANGE,
  SET_INTERNAL_EXP_POWER_ENABLE), each only if it differs from what the unit runs, then the channels are asked
  for again (INQUIRY): one CONFIGURATION_RESULT. No SET_INFOMEM chunk is written. The library keeps what the unit
  runs (`DeviceModel::running_config`) apart from the configuration it holds. In the header (version 30), every
  binding, two traces (`running_settings_written`, `running_settings_refused`) and every replay (op `runsettings`).
- The recorded sensor acknowledges those four commands and changes nothing it answers (the inquiry stays as
  recorded), so a page on `?mock=1` can run them.

## Tests

| Run | Result |
|---|---|
| `cargo test --release` | 1,831 passed, 0 failed (the new tests are in `tests/config_write.rs` and `tests/recorded_sensor.rs`; every trace replays through the C ABI) |
| TypeScript, `node --test test/*.test.ts` | 544 passed, 0 failed |
| WebAssembly, `node conformance/run_traces.mjs` | 357 of 357 traces and 9 of 9 Verisense vector files replayed identically (ABI 30) |
| Python, `pytest` | 585 passed |
| Java, `gradlew test` | 481 passed, 0 failed |
| C#, `dotnet test` | library 452, Capture 29, Capture UI 4: all passed |

## Units

The pages are the webBLEDemos' ported demos (local branch), run on the Shimmer3R and Shimmer3 above through
Chrome's own chooser; the evidence is the page's log and the count of Bluetooth notifications.

| Item | Unit | Result |
|---|---|---|
| A configuration write (`SET_INFOMEM`) over BLE, Capture page and Python binding | 5A9A | not acknowledged: no ACK within 2 s, the link drops, the unit returns about 3 s later with its configuration unchanged (before the change, as found) |
| Gyro demo: rate 51.2 Hz, gyro only, by `write_running_settings` | 5A9A | taken; streamed 8 s, 4,402 B in 429 notifications |
| EMG demo: 256 Hz, gyro and ExG chip 1, 16-bit, ExG registers then settings | 5A9A | taken; streamed 8 s, 17,052 B in 1,733 notifications, EMG values in the log |
| Rhythm game (gyro and EMG, 256 Hz) | 5A9A | taken; streamed 8 s, 27,016 B in 2,893 notifications |
| Gyro and spell demos | B220, 813F | taken; streamed 8 s each (about 4.3 kB) |
| High-g demo (51.2 Hz, the ADXL371) | B220 | taken; streamed 8 s, 4,314 B |
| GSR and PPG demo (128 Hz, GSR range auto, expansion power on) | 813F | taken; streamed 8 s, 8,876 B |
| Two sessions at once (128 Hz gyro each) | 5A9A and 813F | both taken, both streamed 10 s (13.9 kB and 21.9 kB) |
| What a new connection sees after the EMG demo | 5A9A | the handshake reads 256 Hz and packet size 8, and the configuration bytes it reads hold the EMG set-up: the firmware copies each value into its configuration image, as a `SET_INFOMEM` write does |

## Not run

- Whether the unit keeps the settings across a power cycle: no unit was power-cycled.
- Dart, Swift, Android and React Native: not built here; their sources were edited by hand to the C ABI 29 pattern.
- Movement: the units were held still, so no gesture, punch or EMG contraction was checked against the games.
- The Shimmer Companion extension on a unit: it starts only inside the loaded extension.
- A unit logging to its SD card, which refuses the commands: covered by the scripted device in the Rust tests only.
