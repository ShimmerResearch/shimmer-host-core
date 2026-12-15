# The first command after a Shimmer3R's handshake held on a Mac: the bindings' tests, and the Python BLE HIL on a Shimmer3R

- **When:** 2026-12-14
- **Commit:** `9bb651c05899bfa3a35f6e89a9e5667c0607738b`
- **Where:** macmini-m4, macOS-26.6.2
- **Toolchains:** the library 0.1.0 (ABI 40); Rust 1.99.0, Xcode 26.6, OpenJDK 17.0.21, .NET
  10.0.403, Python 3.13.14 (bleak 3.1.0; the HIL run from Terminal.app), Node 26.13.0, Dart 3.13.7
- **Units:** s3r-eb67: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23

## What changed

`set_first_stream_quiet` (C ABI 40) held only a Shimmer3R's first stream or data-rate test. It now
holds the first command after the handshake, whichever it is, until the host has written nothing for
2.5 s. No call changed, so the ABI is still 40. Three new traces: an SD listing, a logging start and
a battery read, each held as a link's first command.

## No hardware

| What | Result |
|---|---|
| The core, the traces and the C ABI: `cargo test --release` | passed, 1,999; clippy clean (`--all-targets -D warnings`) |
| The WebAssembly build, and `node conformance/run_traces.mjs` | passed: 404 of 404 traces and 9 of 9 Verisense vector files, at ABI 40 |
| Swift: `swift test` in `bindings/swift`, on the XCFramework built here | passed, 85 |
| Python: `python -m pytest tests` in `bindings/python` | passed, 691; 7 skipped |
| The Python HIL with no rig file: `python -m pytest hil` | passed, 69; 9 skipped |
| Java: `./gradlew test checkJar captureTest` in `bindings/java` | passed, 543 |
| C#: `dotnet test tests/ShimmerResearch.HostCore.Tests` in `bindings/csharp` | passed, 519 |
| TypeScript: `npm test` in `bindings/typescript` | passed, 638 |
| Dart: `dart analyze --fatal-infos`, ffigen against the header, and `dart test` in `bindings/dart` | no issues; `native.dart` unchanged; passed, 534 |

## Python BLE HIL

| What | Result |
|---|---|
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: 109904 bytes in 5002 ms, 21.46 KiB/s: 21980 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: started on READY (31 channels, 51.2 Hz known); first sample 2702 ms after; 505 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 33 ms, accel 9.62 m/s^2 |
| `sd.abort` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: data/DefaultTrial_1796802653/Shimmer_EB67-000/000, 821806 bytes; 6 aborts: the closing frame first in 4, an ACK first in 2 |
| `smoke.quick` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 3.76 V; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 3.76 V; stream 1: 248 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 32 ms, accel 9.62 m/s^2; stop returned READY; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 3.76 V; stream 2: 248 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 33 ms, accel 9.62 m/s^2; stop returned READY |
| `stream.in_stream` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: 505 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 32 ms, accel 9.62 m/s^2; battery 3.73 V, 33 %; status: sensing, RTC set, streaming, SD card present, USB not plugged in |
| `stream.in_stream_overlap` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: 3 rounds of battery and status asked together; 1018 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 33 ms, accel 9.62 m/s^2 |
| `stream.rest` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: 1016 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 46 ms, accel 9.62 m/s^2 |

**Not run:** C# Capture's tests, Swift Capture's, Flutter's, React Native's and the TypeScript
typecheck: this changes the core and doc comments only, and the traces each replays are covered by
the binding's own run above. A Shimmer3: none charged on the bench; a Shimmer3 is never held by the wait; Bluetooth Classic: Shimmer SPP ports on macOS open but do not connect; USB: this checks the BLE wait, which is off on USB

## Findings

Nothing failed.

## Notes

- **The first-command wait (DEV-1622), on the unit and Mac where `sd.abort` had failed.** At the
  commit before it (`430af68`, the wait holding only a stream's start), `sd.abort` failed in all
  five runs on this unit and file
  ([2026-12-14-macmini-m4-hil-python-sd-abort.md](2026-12-14-macmini-m4-hil-python-sd-abort.md)),
  and at `python-v0.1.0` (`8695353`, no wait at all) `link.data_rate` failed twice too. Here both
  passed, as did the other six.
- **bluetoothd's log, for each of the run's 12 connections:** one GAP Device Name read, 1.96 to 2.00 s
  after the handshake's last write, and the link's first command 0.50 to 0.54 s after it, when the
  2.5 s wait ended. No connection had a second read.
- **A logging start straight after the handshake, by hand after the run (not a HIL item):** it was
  held 2.55 s and acknowledged. The name read came 2.0 s after the handshake, with the unit idle,
  and was the link's only one. Yet the stop, 10 s later, got no ACK, nor did the status read after
  it, and new links got no reply to the handshake for about 2.5 min. When the unit answered again
  it was still logging, with the status's SD error flag set. Stopped on a new link: the stop was
  acknowledged and the unit went silent again for about 1.5 min, then answered, not logging, with
  no SD error. So the wait does not cover this one: the name read was answered before the unit was
  busy. It looks like the same day's rate-write stall
  ([2026-12-14-macmini-m4-hil-python-config.md](2026-12-14-macmini-m4-hil-python-config.md)), a
  write that reaches the card or the stored configuration and then minutes of silence. Cause not
  known; not yet tried on Windows or on another Shimmer3R.

