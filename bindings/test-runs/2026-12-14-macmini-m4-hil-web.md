# HIL, web: link.reconnect_loop, smoke.quick, web.battery_status, web.connect, web.data_rate, web.reconnect, web.stop, web.stream

- **When:** 2026-12-14
- **Commit:** `a185b8fb8c3ecd1996318988897bad1c0cfe678c`
- **Where:** macmini-m4, Darwin 25.6.0
- **Toolchains:** the library 0.1.0 (ABI 39); Chrome/158.0.8127.109
- **Units:** Shimmer3R-EB67: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23

| What | Result |
|---|---|
| `link.reconnect_loop` (web, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: cycle 1: 253 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 48 ms, accel 9.62 m/s^2; cycle 2: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 48 ms, accel 9.62 m/s^2; cycle 3: 253 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 42 ms, accel 9.62 m/s^2; cycle 4: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 46 ms, accel 9.62 m/s^2; cycle 5: 253 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 45 ms, accel 9.62 m/s^2 |
| `smoke.quick` (web, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 3.75 V; stream 1: 251 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 46 ms, accel 9.62 m/s^2; stream 2: 256 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 48 ms, accel 9.62 m/s^2 |
| `web.battery_status` (web, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: 3.75 V, 39 %; status: SD card in, clock set |
| `web.connect` (web, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: Shimmer3R-EB67-BLE chosen 349 ms after the click, READY in 3.4 s: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz |
| `web.data_rate` (web, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: 158784 bytes in 5000 ms, 31.01 KiB/s: 31756 packets, 0 missing, 0 bytes dropped; steady 31.11 KiB/s from 1 s in; Chrome delivered 160997 bytes in 330 notifications (largest 512); a stream at 51.2 Hz of 25-byte packets needs 1.3 KiB/s |
| `web.reconnect` (web, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: disconnected, rested 8 s, and READY again in 3.3 s |
| `web.stop` (web, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: READY 258 ms after Stop |
| `web.stream` (web, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: 509 samples, 50.9 Hz over 10 s (configured 51.2 Hz), 100.0 % received, 0 discarded; STREAMING 258 ms after Start. Chrome delivered 12725 bytes in 992 notifications (largest 121), 509 samples of 25 bytes, residual 0: every byte Chrome delivered became samples, so the 0 missing never reached the page; 0 gaps by the device's timestamps (none), 0 right after a silence; Chrome silent over 100 ms 0 times, longest 0 ms (0 samples' worth) |

**Not run:** Bluetooth Classic: Shimmer serial ports on macOS open but do not connect; Classic is tested on Windows; USB (Web Serial): not run in this sitting; A Shimmer3: only the Shimmer3R was run in this sitting

## Findings

Nothing failed.

## What it means

- **Recorded a day late.** The run was made on 2026-12-14 at the `web-v0.1.0` tag's commit, in
  headless Chrome over Web Bluetooth from Terminal, and its report was kept. This file was written
  from that report on 2026-12-15.
- **The Shimmer3R passed 8 of 8 at the release commit.** That commit does not hold the first
  command's wait after a Shimmer3R's handshake (DEV-1622); this unit at 51.2 Hz did not need it in
  this run.
- **Not run in this sitting:** a Shimmer3, Bluetooth Classic and USB, so this run alone does not
  pass the gate on macOS.
