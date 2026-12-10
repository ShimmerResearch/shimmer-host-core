# HIL, web, over BLE at `86953532`: the first run, a Shimmer3R and a Shimmer3

- **When:** 2026-12-09
- **Commit:** `86953532a66e4aee7ee4183b9f8c8fc7d495225b`
- **Where:** windows11-laptop, Windows_NT 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 39); Chrome/158.0.8127.108
- **Units:** Shimmer3R-2F31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 11; Shimmer3-3E36: Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.015, 102.4 Hz, packet size 7

| What | Result |
|---|---|
| `link.reconnect_loop` (web, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: cycle 1: 257 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 39 ms, accel 9.60 m/s^2; cycle 2: 256 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 46 ms, accel 9.60 m/s^2; cycle 3: 257 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 45 ms, accel 9.60 m/s^2; cycle 4: 257 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 39 ms, accel 9.60 m/s^2; cycle 5: 257 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 31 ms, accel 9.60 m/s^2 |
| `smoke.quick` (web, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 11; battery 3.74 V; stream 1: 256 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 34 ms, accel 9.60 m/s^2; stream 2: 257 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 38 ms, accel 9.60 m/s^2 |
| `web.battery_status` (web, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: 3.74 V, 35 %; status: SD card in, clock set |
| `web.connect` (web, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: Shimmer3R-2F31-BLE chosen 1033 ms after the click, READY in 3.1 s: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz |
| `web.data_rate` (web, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: 90466 bytes in 5002 ms, 17.66 KiB/s: 18093 packets, 0 missing, 0 bytes dropped; steady 17.65 KiB/s from 1 s in; Chrome delivered 93351 bytes in 216 notifications (largest 490); a stream at 51.2 Hz of 13-byte packets needs 0.7 KiB/s |
| `web.reconnect` (web, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: disconnected, rested 8 s, and READY again in 4.4 s |
| `web.stop` (web, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: READY 260 ms after Stop |
| `web.stream` (web, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: 514 samples, 51.2 Hz over 10 s (configured 51.2 Hz), 100.0 % received, 0 discarded; STREAMING 253 ms after Start. Chrome delivered 6656 bytes in 570 notifications (largest 121), 512 samples of 13 bytes, residual 0: every byte Chrome delivered became samples, so the 0 missing never reached the page; 0 gaps by the device's timestamps (none), 0 right after a silence; Chrome silent over 100 ms 0 times, longest 0 ms (0 samples' worth) |
| `link.reconnect_loop` (web, BLE) | failed, 1 run(s): Shimmer3-3E36 ble: cycle 4: stop did not return READY: timed out after 10 s waiting for READY after Stop; the log: 2026-12-09 23:35:01: could not connect: the link did not open: GATT Server is disconnected. Cannot retrieve services. (Re)connect first with `device.gatt.connect`. / 2026-12-09 23:35:01: reconnect try 1 failed: the sensor did not come back; next in 2 s / 2026-12-09 23:35:03: BLE: Shimmer3-3E36; opening the link, then the handshake \| cycle 1: 527 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 240 ms; cycle 2: 510 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 299 ms; cycle 3: 510 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 183 ms; cycle 4: 425 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 476 ms |
| `smoke.quick` (web, BLE) | passed, 1 run(s): Shimmer3-3E36 ble: Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.015, 102.4 Hz, packet size 7; battery 3.81 V; stream 1: 493 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 299 ms; stream 2: 510 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 357 ms |
| `web.battery_status` (web, BLE) | not covered, 1 run(s): Shimmer3-3E36 ble: needs web.connect, which did not pass |
| `web.connect` (web, BLE) | failed, 1 run(s): Shimmer3-3E36 ble: Error: btnBle is disabled at <anonymous>:2:27 at <anonymous>:2:86 |
| `web.data_rate` (web, BLE) | not covered, 1 run(s): Shimmer3-3E36 ble: needs web.connect, which did not pass |
| `web.reconnect` (web, BLE) | not covered, 1 run(s): Shimmer3-3E36 ble: needs web.connect, which did not pass |
| `web.stop` (web, BLE) | not covered, 1 run(s): Shimmer3-3E36 ble: needs web.stream, which did not pass |
| `web.stream` (web, BLE) | not covered, 1 run(s): Shimmer3-3E36 ble: needs web.connect, which did not pass |

**Not run:** not covered: `web.battery_status` (web), `web.data_rate` (web), `web.reconnect` (web), `web.stop` (web), `web.stream` (web) (the reasons are in the table)

## Findings

- `link.reconnect_loop` (web): Shimmer3-3E36 ble: cycle 4: stop did not return READY: timed out after 10 s waiting for READY after Stop; the log: 2026-12-09 23:35:01: could not connect: the link did not open: GATT Server is disconnected. Cannot retrieve services. (Re)connect first with `device.gatt.connect`. / 2026-12-09 23:35:01: reconnect try 1 failed: the sensor did not come back; next in 2 s / 2026-12-09 23:35:03: BLE: Shimmer3-3E36; opening the link, then the handshake \| cycle 1: 527 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 240 ms; cycle 2: 510 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 299 ms; cycle 3: 510 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 183 ms; cycle 4: 425 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 476 ms
- `web.connect` (web): Shimmer3-3E36 ble: Error: btnBle is disabled at <anonymous>:2:27 at <anonymous>:2:86

## What it means

- **The Shimmer3R passed all 8.**
- **The Shimmer3 lost its BLE link in `link.reconnect_loop`'s fourth cycle.** Chrome reported the GATT server disconnected, and the stop then timed out. `web.connect` failed next because the page was still busy with that link (its BLE button disabled), so the 5 items after it did not run. Its rerun is a separate run.
- **Not the gate.** The web binding's release commit moved to `a185b8fb` when the Bluetooth Classic serial port fix merged, so these runs are earlier results.
