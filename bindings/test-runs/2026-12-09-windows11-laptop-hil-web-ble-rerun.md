# HIL, web, over BLE at `86953532`: the Shimmer3 rerun

- **When:** 2026-12-09
- **Commit:** `86953532a66e4aee7ee4183b9f8c8fc7d495225b`
- **Where:** windows11-laptop, Windows_NT 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 39); Chrome/158.0.8127.108
- **Units:** Shimmer3-3E36: Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.015, 102.4 Hz, packet size 7

| What | Result |
|---|---|
| `link.reconnect_loop` (web, BLE) | passed, 1 run(s): Shimmer3-3E36 ble: cycle 1: 510 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 299 ms; cycle 2: 510 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 244 ms; cycle 3: 510 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 361 ms; cycle 4: 493 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 297 ms; cycle 5: 493 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 358 ms |
| `smoke.quick` (web, BLE) | passed, 1 run(s): Shimmer3-3E36 ble: Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.015, 102.4 Hz, packet size 7; battery 3.81 V; stream 1: 510 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 357 ms; stream 2: 493 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 357 ms |
| `web.battery_status` (web, BLE) | passed, 1 run(s): Shimmer3-3E36 ble: 3.80 V, 52 %; status: SD card in, clock set |
| `web.connect` (web, BLE) | passed, 1 run(s): Shimmer3-3E36 ble: Shimmer3-3E36 chosen 1034 ms after the click, READY in 4.9 s: Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.015, 102.4 Hz |
| `web.data_rate` (web, BLE) | passed, 1 run(s): Shimmer3-3E36 ble: 8762 bytes in 5006 ms, 1.71 KiB/s: 1752 packets, 0 missing, 0 bytes dropped; steady 1.74 KiB/s from 1 s in; Chrome delivered 10401 bytes in 85 notifications (largest 157); a stream at 102.4 Hz of 9-byte packets needs 0.9 KiB/s |
| `web.reconnect` (web, BLE) | passed, 1 run(s): Shimmer3-3E36 ble: disconnected, rested 8 s, and READY again in 9.0 s after 1 failed attempt to open the link |
| `web.stop` (web, BLE) | passed, 1 run(s): Shimmer3-3E36 ble: READY 263 ms after Stop |
| `web.stream` (web, BLE) | passed, 1 run(s): Shimmer3-3E36 ble: 1020 samples, 101.9 Hz over 10 s (configured 102.4 Hz), 100.0 % received, 0 discarded; STREAMING 260 ms after Start. Chrome delivered 9180 bytes in 60 notifications (largest 155), 1020 samples of 9 bytes, residual 0: every byte Chrome delivered became samples, so the 0 missing never reached the page; 0 gaps by the device's timestamps (none), 0 right after a silence; Chrome silent over 100 ms 0 times, longest 0 ms (0 samples' worth) |

**Not run:** nothing named.

## Findings

Nothing failed.

## What it means

- **The Shimmer3 passed all 8.** `web.reconnect` needed one retry to open the link.
- **Not the gate**, for the reason in the first run's file.
