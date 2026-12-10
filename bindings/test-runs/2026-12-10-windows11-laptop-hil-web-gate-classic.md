# HIL, web, the wave 1 gate over Bluetooth Classic at `a185b8fb`: a Shimmer3 and a Shimmer3R

- **When:** 2026-12-10
- **Commit:** `a185b8fb8c3ecd1996318988897bad1c0cfe678c`
- **Where:** windows11-laptop, Windows_NT 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 39); Chrome/158.0.8127.108
- **Units:** Shimmer3-3E36: Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.015, 102.4 Hz, packet size 7; Shimmer3R-2F31: no handshake finished

| What | Result |
|---|---|
| `link.reconnect_loop` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3-3E36 classic: link.reconnect_loop is a BLE check |
| `smoke.quick` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3-3E36 classic: smoke.quick is a BLE check |
| `web.battery_status` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3-3E36 classic: 3.88 V, 69 %, charging; status: docked, SD card in, clock set |
| `web.connect` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3-3E36 classic: the allowed serial port chosen 0 ms after the click, READY in 2.6 s: Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.015, 102.4 Hz |
| `web.data_rate` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3-3E36 classic: 134343 bytes in 5006 ms, 26.21 KiB/s: 26868 packets, 0 missing, 0 bytes dropped; steady 26.34 KiB/s from 1 s in; over Bluetooth Classic; a stream at 102.4 Hz of 9-byte packets needs 0.9 KiB/s |
| `web.reconnect` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3-3E36 classic: disconnected, rested 8 s, and READY again in 2.1 s |
| `web.stop` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3-3E36 classic: READY 260 ms after Stop |
| `web.stream` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3-3E36 classic: 1032 samples, 102.8 Hz over 10 s (configured 102.4 Hz), 100.0 % received, 0 discarded; STREAMING 264 ms after Start. 0 gaps by the device's timestamps (none) |
| `link.reconnect_loop` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: link.reconnect_loop is a BLE check |
| `smoke.quick` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: smoke.quick is a BLE check |
| `web.battery_status` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: needs web.connect, which did not pass |
| `web.connect` (web, Bluetooth Classic) | failed, 1 run(s): Shimmer3R-2F31 classic: the page did not connect: 2026-12-10 09:41:38: the serial port allowed before; the computer makes the Bluetooth connection as it opens / 2026-12-10 09:41:38: Bluetooth Classic: Bluetooth Classic serial port; opening the link, then the handshake / 2026-12-10 09:41:43: could not connect: the link did not open: Failed to execute 'open' on 'SerialPort': Failed to open serial port. |
| `web.data_rate` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: needs web.connect, which did not pass |
| `web.reconnect` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: needs web.connect, which did not pass |
| `web.stop` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: needs web.stream, which did not pass |
| `web.stream` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: needs web.connect, which did not pass |

**Not run:** not covered: `link.reconnect_loop` (web), `smoke.quick` (web), `link.reconnect_loop` (web), `smoke.quick` (web), `web.battery_status` (web), `web.data_rate` (web), `web.reconnect` (web), `web.stop` (web), `web.stream` (web) (the reasons are in the table)

## Findings

- `web.connect` (web): Shimmer3R-2F31 classic: the page did not connect: 2026-12-10 09:41:38: the serial port allowed before; the computer makes the Bluetooth connection as it opens / 2026-12-10 09:41:38: Bluetooth Classic: Bluetooth Classic serial port; opening the link, then the handshake / 2026-12-10 09:41:43: could not connect: the link did not open: Failed to execute 'open' on 'SerialPort': Failed to open serial port.

## What it means

- **The Shimmer3 passed all 6** Bluetooth Classic items, through the serial port the bench Chrome allows.
- **The Shimmer3R's port did not open:** "Failed to open serial port", 5 s after the Shimmer3's run let go of the Bluetooth adapter. The same error came at the Shimmer3's first open on the day the fix was proven. Its rerun is a separate run.
- `smoke.quick` and `link.reconnect_loop` are BLE checks.
