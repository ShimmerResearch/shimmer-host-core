# HIL, web, the wave 1 gate over Bluetooth Classic at `a185b8fb`: the Shimmer3R rerun

- **When:** 2026-12-10
- **Commit:** `a185b8fb8c3ecd1996318988897bad1c0cfe678c`
- **Where:** windows11-laptop, Windows_NT 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 39); Chrome/158.0.8127.108
- **Units:** Shimmer3R-2F31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 11

| What | Result |
|---|---|
| `link.reconnect_loop` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: link.reconnect_loop is a BLE check |
| `smoke.quick` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: smoke.quick is a BLE check |
| `web.battery_status` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: 4.01 V, 87 %, charging; status: docked, SD card in, clock set |
| `web.connect` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: the allowed serial port chosen 0 ms after the click, READY in 2.1 s: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz |
| `web.data_rate` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: 233887 bytes in 5003 ms, 45.65 KiB/s: 46777 packets, 0 missing, 0 bytes dropped; steady 45.52 KiB/s from 1 s in; over Bluetooth Classic; a stream at 51.2 Hz of 13-byte packets needs 0.7 KiB/s |
| `web.reconnect` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: disconnected, rested 8 s, and READY again in 2.9 s |
| `web.stop` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: READY 281 ms after Stop |
| `web.stream` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: 510 samples, 50.9 Hz over 10 s (configured 51.2 Hz), 100.0 % received, 0 discarded; STREAMING 259 ms after Start. 0 gaps by the device's timestamps (none) |

**Not run:** not covered: `link.reconnect_loop` (web), `smoke.quick` (web) (the reasons are in the table)

## Findings

Nothing failed.

## What it means

- **The Shimmer3R passed all 6** Bluetooth Classic items, its port open at the first try.
- **Over Bluetooth Classic, every item has now passed on both units at this commit.**
