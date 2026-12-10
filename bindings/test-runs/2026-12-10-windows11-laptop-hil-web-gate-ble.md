# HIL, web, the wave 1 gate over BLE at `a185b8fb`: the first run, a Shimmer3R and a Shimmer3

- **When:** 2026-12-10
- **Commit:** `a185b8fb8c3ecd1996318988897bad1c0cfe678c`
- **Where:** windows11-laptop, Windows_NT 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 39); Chrome/158.0.8127.108
- **Units:** Shimmer3R-2F31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 11; Shimmer3-3E36: Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.015, 102.4 Hz, packet size 7

| What | Result |
|---|---|
| `link.reconnect_loop` (web, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: cycle 1: 257 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 43 ms, accel 9.75 m/s^2; cycle 2: 256 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 45 ms, accel 9.76 m/s^2; cycle 3: 256 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 52 ms, accel 9.76 m/s^2; cycle 4: 256 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 40 ms, accel 9.76 m/s^2; cycle 5: 257 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 52 ms, accel 9.76 m/s^2 |
| `smoke.quick` (web, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 11; battery 3.88 V; stream 1: 257 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 38 ms, accel 9.75 m/s^2; stream 2: 257 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 45 ms, accel 9.76 m/s^2 |
| `web.battery_status` (web, BLE) | not covered, 1 run(s): Shimmer3R-2F31 ble: needs web.connect, which did not pass |
| `web.connect` (web, BLE) | failed, 1 run(s): Shimmer3R-2F31 ble: the page did not connect: 2026-12-10 09:05:46: attempt 2 to open the link failed (the link did not open within 20 s); again in 3 s / 2026-12-10 09:05:50: attempt 3 to open the link failed (GATT Server is disconnected. Cannot retrieve services. (Re)connect first with `device.gatt.connect`.); again in 3 s / 2026-12-10 09:05:54: could not connect: the link did not open: GATT Server is disconnected. Cannot retrieve services. (Re)connect first with `device.gatt.connect`. |
| `web.data_rate` (web, BLE) | not covered, 1 run(s): Shimmer3R-2F31 ble: needs web.connect, which did not pass |
| `web.reconnect` (web, BLE) | not covered, 1 run(s): Shimmer3R-2F31 ble: needs web.connect, which did not pass |
| `web.stop` (web, BLE) | not covered, 1 run(s): Shimmer3R-2F31 ble: needs web.stream, which did not pass |
| `web.stream` (web, BLE) | not covered, 1 run(s): Shimmer3R-2F31 ble: needs web.connect, which did not pass |
| `link.reconnect_loop` (web, BLE) | passed, 1 run(s): Shimmer3-3E36 ble: cycle 1: 527 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 417 ms; cycle 2: 493 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 477 ms; cycle 3: 493 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 419 ms; cycle 4: 493 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 237 ms; cycle 5: 493 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 299 ms |
| `smoke.quick` (web, BLE) | passed, 1 run(s): Shimmer3-3E36 ble: Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.015, 102.4 Hz, packet size 7; battery 3.85 V; stream 1: 493 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 420 ms; stream 2: 510 samples, 0 missing (0.00 %), 102.400 Hz measured against 102.400, longest silence 357 ms |
| `web.battery_status` (web, BLE) | passed, 1 run(s): Shimmer3-3E36 ble: 3.85 V, 63 %, charging; status: docked, SD card in, clock set |
| `web.connect` (web, BLE) | passed, 1 run(s): Shimmer3-3E36 ble: Shimmer3-3E36 chosen 12136 ms after the click, READY in 16.0 s: Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.015, 102.4 Hz |
| `web.data_rate` (web, BLE) | passed, 1 run(s): Shimmer3-3E36 ble: 7046 bytes in 5000 ms, 1.38 KiB/s: 1409 packets, 0 missing, 0 bytes dropped; steady 1.09 KiB/s from 1 s in; Chrome delivered 8873 bytes in 72 notifications (largest 157); a stream at 102.4 Hz of 9-byte packets needs 0.9 KiB/s |
| `web.reconnect` (web, BLE) | passed, 1 run(s): Shimmer3-3E36 ble: disconnected, rested 8 s, and READY again in 22.0 s after 2 failed attempts to open the link |
| `web.stop` (web, BLE) | not covered, 1 run(s): Shimmer3-3E36 ble: needs web.stream, which did not pass |
| `web.stream` (web, BLE) | failed, 1 run(s): Shimmer3-3E36 ble: rate 100.1 Hz \| 1003 samples, 100.1 Hz over 10 s (configured 102.4 Hz), 100.0 % received, 0 discarded; STREAMING 265 ms after Start; the samples arrive in order but slower than the unit makes them, so the stream fell behind (a stream at 102.4 Hz of 9-byte packets needs 0.9 KiB/s). Chrome delivered 9027 bytes in 59 notifications (largest 153), 1003 samples of 9 bytes, residual 0: every byte Chrome delivered became samples, so the 0 missing never reached the page; 0 gaps by the device's timestamps (none), 0 right after a silence; Chrome silent over 100 ms 0 times, longest 0 ms (0 samples' worth) |

**Not run:** not covered: `web.battery_status` (web), `web.data_rate` (web), `web.reconnect` (web), `web.stop` (web), `web.stream` (web), `web.stop` (web) (the reasons are in the table)

## Findings

- `web.connect` (web): Shimmer3R-2F31 ble: the page did not connect: 2026-12-10 09:05:46: attempt 2 to open the link failed (the link did not open within 20 s); again in 3 s / 2026-12-10 09:05:50: attempt 3 to open the link failed (GATT Server is disconnected. Cannot retrieve services. (Re)connect first with `device.gatt.connect`.); again in 3 s / 2026-12-10 09:05:54: could not connect: the link did not open: GATT Server is disconnected. Cannot retrieve services. (Re)connect first with `device.gatt.connect`.
- `web.stream` (web): Shimmer3-3E36 ble: rate 100.1 Hz \| 1003 samples, 100.1 Hz over 10 s (configured 102.4 Hz), 100.0 % received, 0 discarded; STREAMING 265 ms after Start; the samples arrive in order but slower than the unit makes them, so the stream fell behind (a stream at 102.4 Hz of 9-byte packets needs 0.9 KiB/s). Chrome delivered 9027 bytes in 59 notifications (largest 153), 1003 samples of 9 bytes, residual 0: every byte Chrome delivered became samples, so the 0 missing never reached the page; 0 gaps by the device's timestamps (none), 0 right after a silence; Chrome silent over 100 ms 0 times, longest 0 ms (0 samples' worth)

## What it means

- **The Shimmer3R** passed `smoke.quick` and `link.reconnect_loop`, then `web.connect` could not open the link in 3 tries: a 20 s timeout, then "GATT Server is disconnected" twice. The 5 items that need a connection did not run.
- **The Shimmer3** passed 6. `web.stream` fell behind: 100.1 Hz against 102.4 configured, with nothing lost. Every byte Chrome delivered became a sample, in order, but Chrome delivered them slower than the unit made them. `web.stop` needs a passed stream, so it did not run. Its connection took 16 s and its reconnect 3 tries: the unit's BLE link was slow throughout this run.
- **Nothing here is in the library:** the two merges since the previous web run changed only the Bluetooth Classic port chooser and run records. The items still to pass were rerun, in the next two files.

## The gate

The release commit for the web binding, `a185b8fb`, passed on 2026-12-10 under `docs/RELEASING.md`'s rule: every item passed at this commit at least once, over each link, on each unit it covers. The runs, failures included:

| Link | Shimmer3R 2F31 | Shimmer3 3E36 |
|---|---|---|
| BLE | 8 of 8 over this run and [its rerun](2026-12-10-windows11-laptop-hil-web-gate-ble-rerun.md) | 8 of 8 over this run, [a rerun](2026-12-10-windows11-laptop-hil-web-gate-ble-rerun.md) that found no unit in the chooser, and [a second rerun](2026-12-10-windows11-laptop-hil-web-gate-ble-rerun-2.md) |
| Bluetooth Classic | 6 of 6 over [a run](2026-12-10-windows11-laptop-hil-web-gate-classic.md) whose port did not open and [its rerun](2026-12-10-windows11-laptop-hil-web-gate-classic-rerun.md) | 6 of 6 in [one run](2026-12-10-windows11-laptop-hil-web-gate-classic.md) |
| USB | 3 of 3 in [one run](2026-12-10-windows11-laptop-hil-web-gate-usb.md), over its USB-C port | 3 of 3 in [one run](2026-12-10-windows11-laptop-hil-web-gate-usb.md), over its dock |

Over Bluetooth Classic, `smoke.quick` and `link.reconnect_loop` are BLE checks. Over USB the dock protocol cannot stream, and the configuration write is opt-in and was not run: the routine HIL writes nothing to a unit.

**The gate: passed.** The commit status `hostcore-hil (web)` is posted on `a185b8fb`.
