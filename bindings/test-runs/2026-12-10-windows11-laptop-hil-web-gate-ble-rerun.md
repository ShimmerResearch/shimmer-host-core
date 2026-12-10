# HIL, web, the wave 1 gate over BLE at `a185b8fb`: the rerun of the items still to pass

- **When:** 2026-12-10
- **Commit:** `a185b8fb8c3ecd1996318988897bad1c0cfe678c`
- **Where:** windows11-laptop, Windows_NT 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 39); Chrome/158.0.8127.108
- **Units:** Shimmer3R-2F31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 11; Shimmer3-3E36: no handshake finished

| What | Result |
|---|---|
| `web.battery_status` (web, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: 3.93 V, 76 %, charging; status: docked, SD card in, clock set |
| `web.connect` (web, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: Shimmer3R-2F31-BLE chosen 470 ms after the click, READY in 3.7 s: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz |
| `web.data_rate` (web, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: 73808 bytes in 5001 ms, 14.41 KiB/s: 14761 packets, 0 missing, 0 bytes dropped; steady 14.20 KiB/s from 1 s in; Chrome delivered 76728 bytes in 175 notifications (largest 486); a stream at 51.2 Hz of 13-byte packets needs 0.7 KiB/s |
| `web.reconnect` (web, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: disconnected, rested 8 s, and READY again in 3.6 s |
| `web.stop` (web, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: READY 257 ms after Stop |
| `web.stream` (web, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: 514 samples, 51.2 Hz over 10 s (configured 51.2 Hz), 100.0 % received, 0 discarded; STREAMING 263 ms after Start. Chrome delivered 6669 bytes in 758 notifications (largest 121), 513 samples of 13 bytes, residual 0: every byte Chrome delivered became samples, so the 0 missing never reached the page; 0 gaps by the device's timestamps (none), 0 right after a silence; Chrome silent over 100 ms 0 times, longest 0 ms (0 samples' worth) |
| `web.connect` (web, BLE) | failed, 1 run(s): Shimmer3-3E36 ble: timed out after 30 s waiting for Shimmer3-3E36 in the chooser (it listed []); the log: 2026-12-10 09:11:01: library loaded: shimmer-host-core 0.1.0, C ABI 39 |
| `web.stop` (web, BLE) | not covered, 1 run(s): Shimmer3-3E36 ble: needs web.stream, which did not pass |
| `web.stream` (web, BLE) | not covered, 1 run(s): Shimmer3-3E36 ble: needs web.connect, which did not pass |

**Not run:** not covered: `web.stop` (web), `web.stream` (web) (the reasons are in the table)

## Findings

- `web.connect` (web): Shimmer3-3E36 ble: timed out after 30 s waiting for Shimmer3-3E36 in the chooser (it listed []); the log: 2026-12-10 09:11:01: library loaded: shimmer-host-core 0.1.0, C ABI 39

## What it means

- **The Shimmer3R passed the 6 items** its first run could not reach. Its connection was READY in 3.7 s.
- **The Shimmer3's chooser listed no unit within 30 s.** It had been disconnected seconds before, and in the first run it took 12 s to appear. `web.stream` and `web.stop` need the connection, so they did not run. The [second rerun](2026-12-10-windows11-laptop-hil-web-gate-ble-rerun-2.md) waited 60 s.
