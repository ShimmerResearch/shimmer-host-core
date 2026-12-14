# HIL, python: link.data_rate, link.reconnect_loop, link.start_on_connected, sd.abort, smoke.quick, stream.in_stream, stream.in_stream_overlap, stream.rest

- **When:** 2026-12-14
- **Commit:** `d4efad089fadf049a806b33af89d1ead4837d6e9`
- **Where:** macmini-m4, macOS-26.6.2
- **Toolchains:** the library 0.1.0 (ABI 40); Python 3.13.14, bleak 3.1.0, Rust 1.99.0; run from Terminal.app, as macOS lets only an app with the Bluetooth permission start a Bluetooth process; the first stream's wait on (macOS)
- **Units:** s3r-eb67: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23

| What | Result |
|---|---|
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: 99129 bytes in 5000 ms, 19.36 KiB/s: 19825 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: started on READY (31 channels, 51.2 Hz known); first sample 2762 ms after; 502 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 33 ms, accel 9.61 m/s^2 |
| `sd.abort` (python, BLE) | not covered, 1 run(s): s3r-eb67 ble: the card cannot be read: SD listing of data: refused; the card is unavailable: the device is docked or on USB, or has no usable card. The item needs a Shimmer3R, undocked, neither logging nor sensing |
| `smoke.quick` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 3.86 V; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 3.86 V; stream 1: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 32 ms, accel 9.61 m/s^2; stop returned READY; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 3.86 V; stream 2: 245 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 37 ms, accel 9.61 m/s^2; stop returned READY |
| `stream.in_stream` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: 502 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 39 ms, accel 9.61 m/s^2; battery 3.85 V, 62 %; status: sensing, RTC set, streaming, SD card present, USB plugged in |
| `stream.in_stream_overlap` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: 3 rounds of battery and status asked together; 1015 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 36 ms, accel 9.61 m/s^2 |
| `stream.rest` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: 1014 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 36 ms, accel 9.61 m/s^2 |

**Not run:** not covered: `sd.abort` (python) (the reasons are in the table); classic.idle_start: the rig names no Classic link (Classic on macOS is unreliable); A Shimmer3: BE69 was flat

## Findings

Nothing failed.

## Notes

- **`sd.abort` was not covered because the unit reported USB plugged in** (its status during
  `stream.in_stream`), although it was off the dock: the item needs a Shimmer3R on battery alone.
- **The unit streamed at its own rate, 51.2 Hz.** The fault the first stream's wait works round
  (DEV-1622) shows at 256 Hz, so this run shows the wait does no harm through Python's BLE link on
  macOS, not that it prevents the fault there. The Swift runner's 18 of 18 at 256 Hz
  (`2026-12-10-macmini-m4-first-stream-quiet.md`) is the run that does.
- On this Mac the same suite on a Shimmer3R last missed STOP_STREAMING's ACK (2F31, 2026-11-05).

