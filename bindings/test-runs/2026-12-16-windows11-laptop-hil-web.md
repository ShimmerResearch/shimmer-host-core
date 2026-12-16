# HIL, web: link.reconnect_loop, smoke.quick, web.battery_status, web.connect, web.data_rate, web.reconnect, web.stop, web.stream

- **When:** 2026-12-16
- **Commit:** `92e0a9843ef7786ba5b28b6761b91609bce10e1f`
- **Where:** windows11-laptop, Windows_NT 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 44); Chrome/158.0.8127.109; Node 24.16.0; headless Chrome, Web Bluetooth
- **Units:** Shimmer3R-9A3F: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23

| What | Result |
|---|---|
| `link.reconnect_loop` (web, BLE) | passed, 1 run(s): Shimmer3R-9A3F ble: cycle 1: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 111 ms, accel 9.80 m/s^2; cycle 2: 253 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 113 ms, accel 9.80 m/s^2; cycle 3: 255 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 118 ms, accel 9.80 m/s^2; cycle 4: 253 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 62 ms, accel 9.80 m/s^2; cycle 5: 254 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 62 ms, accel 9.80 m/s^2 |
| `smoke.quick` (web, BLE) | passed, 1 run(s): Shimmer3R-9A3F ble: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.17 V; stream 1: 247 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 118 ms, accel 9.80 m/s^2; stream 2: 256 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 61 ms, accel 9.80 m/s^2 |
| `web.battery_status` (web, BLE) | passed, 1 run(s): Shimmer3R-9A3F ble: 4.18 V, 100 %, charging; status: docked, SD card in, clock set |
| `web.connect` (web, BLE) | passed, 1 run(s): Shimmer3R-9A3F ble: Shimmer3R-9A3F-BLE chosen 250 ms after the click, READY in 3.6 s: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz |
| `web.data_rate` (web, BLE) | passed, 1 run(s): Shimmer3R-9A3F ble: 154807 bytes in 5001 ms, 30.23 KiB/s: 30961 packets, 0 missing, 0 bytes dropped; steady 30.77 KiB/s from 1 s in; Chrome delivered 157622 bytes in 318 notifications (largest 512); a stream at 51.2 Hz of 25-byte packets needs 1.3 KiB/s |
| `web.reconnect` (web, BLE) | passed, 1 run(s): Shimmer3R-9A3F ble: disconnected, rested 8 s, and READY again in 3.3 s |
| `web.stop` (web, BLE) | passed, 1 run(s): Shimmer3R-9A3F ble: READY 259 ms after Stop |
| `web.stream` (web, BLE) | passed, 1 run(s): Shimmer3R-9A3F ble: 505 samples, 50.5 Hz over 10 s (configured 51.2 Hz), 100.0 % received, 0 discarded; STREAMING 257 ms after Start. Chrome delivered 12625 bytes in 975 notifications (largest 122), 505 samples of 25 bytes, residual 0: every byte Chrome delivered became samples, so the 0 missing never reached the page; 0 gaps by the device's timestamps (none), 0 right after a silence; Chrome silent over 100 ms 0 times, longest 0 ms (0 samples' worth) |

**Not run:** Web Serial (Bluetooth Classic and USB) and a Shimmer3: not run in this sitting

## Findings

Nothing failed.
