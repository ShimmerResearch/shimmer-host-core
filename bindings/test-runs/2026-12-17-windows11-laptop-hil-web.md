# HIL, web: link.reconnect_loop, smoke.quick, web.battery_status, web.connect, web.data_rate, web.reconnect, web.stop, web.stream

- **When:** 2026-12-17
- **Commit:** `ac166da26bfed0f732848619975f5ba2fcadab55`
- **Where:** windows11-laptop, Windows_NT 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 44); Chrome/158.0.8127.109; Chrome 158 headless
- **Units:** S3BLE-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23

| What | Result |
|---|---|
| `link.reconnect_loop` (web, BLE) | passed, 1 run(s): S3BLE-BE69 ble: cycle 1: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 180 ms, accel 9.93 m/s^2; cycle 2: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 178 ms, accel 9.93 m/s^2; cycle 3: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 181 ms, accel 9.93 m/s^2; cycle 4: 240 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 181 ms, accel 9.93 m/s^2; cycle 5: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 236 ms, accel 9.93 m/s^2 |
| `smoke.quick` (web, BLE) | passed, 1 run(s): S3BLE-BE69 ble: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 4.13 V; stream 1: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 297 ms, accel 9.93 m/s^2; stream 2: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 237 ms, accel 9.93 m/s^2 |
| `web.battery_status` (web, BLE) | passed, 1 run(s): S3BLE-BE69 ble: 4.13 V, 97 %; status: SD card in, clock set |
| `web.connect` (web, BLE) | passed, 1 run(s): S3BLE-BE69 ble: S3BLE-BE69 chosen 1043 ms after the click, READY in 5.3 s: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz |
| `web.data_rate` (web, BLE) | passed, 1 run(s): S3BLE-BE69 ble: 21507 bytes in 5001 ms, 4.20 KiB/s: 4301 packets, 0 missing, 0 bytes dropped; steady 3.95 KiB/s from 1 s in; Chrome delivered 22988 bytes in 147 notifications (largest 157); a stream at 51.2 Hz of 25-byte packets needs 1.3 KiB/s |
| `web.reconnect` (web, BLE) | passed, 1 run(s): S3BLE-BE69 ble: disconnected, rested 8 s, and READY again in 3.8 s |
| `web.stop` (web, BLE) | passed, 1 run(s): S3BLE-BE69 ble: READY 258 ms after Stop |
| `web.stream` (web, BLE) | passed, 1 run(s): S3BLE-BE69 ble: 504 samples, 50.3 Hz over 10 s (configured 51.2 Hz), 100.0 % received, 0 discarded; STREAMING 255 ms after Start. Chrome delivered 12600 bytes in 84 notifications (largest 157), 504 samples of 25 bytes, residual 0: every byte Chrome delivered became samples, so the 0 missing never reached the page; 0 gaps by the device's timestamps (none), 0 right after a silence; Chrome silent over 100 ms 0 times, longest 0 ms (0 samples' worth) |

**Not run:** nothing named.

## Findings

Nothing failed, and nothing was written to the unit.

- **Chrome on Windows lists a Shimmer3 by the name it advertises, `S3BLE-BE69`.** A first attempt
  gave the runner `--unit Shimmer3-BE69`, the name a Mac's chooser shows for this unit. The
  runner waited 30 s for that name and never connected, so that attempt is not in the table: it
  reached no unit. The run above gave it `S3BLE-BE69`.
- **The unit** was out of its dock, at 4.13 V.
