# HIL, web, over Bluetooth Classic (Web Serial): the quick group on a Shimmer3 and a Shimmer3R

- **When:** 2026-12-10
- **Commit:** `86953532a66e4aee7ee4183b9f8c8fc7d495225b`, with the TypeScript binding's serial port fix uncommitted in the working tree. The page and library ran as committed in the first commit after it on this branch (only a unit test was reordered afterwards, for the typecheck), so the run is reproducible from that commit.
- **Where:** windows11-laptop, Windows_NT 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 39); Chrome/158.0.8127.108
- **Units:** Shimmer3-3E36: Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.015, 102.4 Hz, packet size 7; Shimmer3R-2F31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 11

| What | Result |
|---|---|
| `link.reconnect_loop` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3-3E36 classic: link.reconnect_loop is a BLE check |
| `smoke.quick` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3-3E36 classic: smoke.quick is a BLE check |
| `web.battery_status` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3-3E36 classic: 3.81 V, 55 %, charging; status: docked, SD card in, clock set |
| `web.connect` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3-3E36 classic: the allowed serial port chosen 0 ms after the click, READY in 2.1 s: Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.015, 102.4 Hz |
| `web.data_rate` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3-3E36 classic: 160520 bytes in 5000 ms, 31.35 KiB/s: 32104 packets, 0 missing, 0 bytes dropped; steady 31.16 KiB/s from 1 s in; over Bluetooth Classic; a stream at 102.4 Hz of 9-byte packets needs 0.9 KiB/s |
| `web.reconnect` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3-3E36 classic: disconnected, rested 8 s, and READY again in 4.4 s |
| `web.stop` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3-3E36 classic: READY 268 ms after Stop |
| `web.stream` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3-3E36 classic: 1029 samples, 102.5 Hz over 10 s (configured 102.4 Hz), 100.0 % received, 0 discarded; STREAMING 261 ms after Start. 0 gaps by the device's timestamps (none) |
| `link.reconnect_loop` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: link.reconnect_loop is a BLE check |
| `smoke.quick` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: smoke.quick is a BLE check |
| `web.battery_status` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: 3.60 V, 0 %, charging; status: docked, SD card in, clock set |
| `web.connect` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: the allowed serial port chosen 0 ms after the click, READY in 1.8 s: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz |
| `web.data_rate` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: 235228 bytes in 5006 ms, 45.89 KiB/s: 47045 packets, 0 missing, 0 bytes dropped; steady 45.53 KiB/s from 1 s in; over Bluetooth Classic; a stream at 51.2 Hz of 13-byte packets needs 0.7 KiB/s |
| `web.reconnect` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: disconnected, rested 8 s, and READY again in 1.8 s |
| `web.stop` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: READY 270 ms after Stop |
| `web.stream` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: 509 samples, 50.8 Hz over 10 s (configured 51.2 Hz), 100.0 % received, 0 discarded; STREAMING 275 ms after Start. 0 gaps by the device's timestamps (none) |

**Not run:** not covered: `link.reconnect_loop` (web), `smoke.quick` (web), `link.reconnect_loop` (web), `smoke.quick` (web) (the reasons are in the table); BLE: smoke.quick and link.reconnect_loop are BLE checks; this sitting was Bluetooth Classic only, to prove this fix, and the web binding's BLE runs are repeated at the release commit

## Findings

Nothing failed. Both units passed every item that runs over Bluetooth Classic.

- **The fix, proven.** Before it, Chrome's port chooser said "No compatible devices found". Chrome on Windows lists each paired device's Bluetooth serial port, with the serial port profile in its Windows device ID, but gives the page no service class for it: `getInfo()` is `{}`. A chooser filtered on the serial port profile therefore matches none of them. With the fix the chooser lists every port; the sensor's was picked, and both units reached READY.
- **The first open on the Shimmer3 took three tries.** The port failed to open ("Failed to open serial port"), then did not open within 20 s, then opened and reached READY. Every open after that, in the run itself, was at the first try. The cause was not found: the computer makes the Bluetooth connection as the port opens, so a unit slow to answer a page looks like this.
- **The Shimmer3R's port** was allowed about two and a half minutes after its window opened. Whether any tries failed first was not recorded.
