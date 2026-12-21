# HIL, web: link.reconnect_loop, smoke.quick, web.battery_status, web.connect, web.data_rate, web.reconnect, web.stop, web.stream

- **When:** 2026-12-17
- **Commit:** `ac166da26bfed0f732848619975f5ba2fcadab55`
- **Where:** windows11-laptop, Windows_NT 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 44); Chrome/158.0.8127.109; Chrome 158, a bench window with the unit's serial port allowed by hand
- **Units:** Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; Shimmer3R-9A3F: no handshake finished

| What | Result |
|---|---|
| `link.reconnect_loop` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3-BE69 classic: link.reconnect_loop is a BLE check |
| `smoke.quick` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3-BE69 classic: smoke.quick is a BLE check |
| `web.battery_status` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3-BE69 classic: 4.08 V, 92 %; status: SD card in, clock set |
| `web.connect` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3-BE69 classic: the allowed serial port chosen 0 ms after the click, READY in 2.6 s: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz |
| `web.data_rate` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3-BE69 classic: 264633 bytes in 5002 ms, 51.67 KiB/s: 52926 packets, 0 missing, 0 bytes dropped; steady 52.83 KiB/s from 1 s in; over Bluetooth Classic; a stream at 51.2 Hz of 25-byte packets needs 1.3 KiB/s |
| `web.reconnect` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3-BE69 classic: disconnected, rested 8 s, and READY again in 1.8 s |
| `web.stop` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3-BE69 classic: READY 259 ms after Stop |
| `web.stream` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3-BE69 classic: 507 samples, 50.7 Hz over 10 s (configured 51.2 Hz), 100.0 % received, 0 discarded; STREAMING 260 ms after Start. 0 gaps by the device's timestamps (none) |
| `link.reconnect_loop` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: link.reconnect_loop is a BLE check |
| `smoke.quick` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: smoke.quick is a BLE check |
| `web.battery_status` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: needs web.connect, which did not pass |
| `web.connect` (web, Bluetooth Classic) | failed, 1 run(s): Shimmer3R-9A3F classic: the page did not connect: 2026-12-17 09:28:19: the serial port allowed before; the computer makes the Bluetooth connection as it opens / 2026-12-17 09:28:19: Bluetooth Classic: Bluetooth Classic serial port; opening the link, then the handshake / 2026-12-17 09:28:24: could not connect: the link did not open: Failed to execute 'open' on 'SerialPort': Failed to open serial port. |
| `web.data_rate` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: needs web.connect, which did not pass |
| `web.reconnect` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: needs web.connect, which did not pass |
| `web.stop` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: needs web.stream, which did not pass |
| `web.stream` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: needs web.connect, which did not pass |
| `link.reconnect_loop` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: link.reconnect_loop is a BLE check |
| `smoke.quick` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: smoke.quick is a BLE check |
| `web.battery_status` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: needs web.connect, which did not pass |
| `web.connect` (web, Bluetooth Classic) | failed, 1 run(s): Shimmer3R-9A3F classic: the page did not connect: 2026-12-17 09:28:52: the serial port allowed before; the computer makes the Bluetooth connection as it opens / 2026-12-17 09:28:52: Bluetooth Classic: Bluetooth Classic serial port; opening the link, then the handshake / 2026-12-17 09:28:58: could not connect: the link did not open: Failed to execute 'open' on 'SerialPort': Failed to open serial port. |
| `web.data_rate` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: needs web.connect, which did not pass |
| `web.reconnect` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: needs web.connect, which did not pass |
| `web.stop` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: needs web.stream, which did not pass |
| `web.stream` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: needs web.connect, which did not pass |
| `link.reconnect_loop` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: link.reconnect_loop is a BLE check |
| `smoke.quick` (web, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: smoke.quick is a BLE check |
| `web.battery_status` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-9A3F classic: 4.06 V, 91 %; status: SD card in, clock set |
| `web.connect` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-9A3F classic: the allowed serial port chosen 0 ms after the click, READY in 2.3 s: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz |
| `web.data_rate` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-9A3F classic: 406912 bytes in 5001 ms, 79.46 KiB/s: 81382 packets, 0 missing, 0 bytes dropped; steady 79.65 KiB/s from 1 s in; over Bluetooth Classic; a stream at 51.2 Hz of 25-byte packets needs 1.3 KiB/s |
| `web.reconnect` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-9A3F classic: disconnected, rested 8 s, and READY again in 2.5 s |
| `web.stop` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-9A3F classic: READY 256 ms after Stop |
| `web.stream` (web, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-9A3F classic: 510 samples, 51.0 Hz over 10 s (configured 51.2 Hz), 100.0 % received, 0 discarded; STREAMING 255 ms after Start. 0 gaps by the device's timestamps (none) |

**Not run:** not covered: `link.reconnect_loop` (web), `smoke.quick` (web), `link.reconnect_loop` (web), `smoke.quick` (web), `web.battery_status` (web), `web.data_rate` (web), `web.reconnect` (web), `web.stop` (web), `web.stream` (web), `link.reconnect_loop` (web), `smoke.quick` (web), `web.battery_status` (web), `web.data_rate` (web), `web.reconnect` (web), `web.stop` (web), `web.stream` (web), `link.reconnect_loop` (web), `smoke.quick` (web) (the reasons are in the table)

## Findings

- **Bluetooth Classic passed on both units**, 6 of 6 covered on each: Shimmer3-BE69 at 09:35 and
  Shimmer3R-9A3F at 11:00, `web.data_rate` at 52 and 79 KiB/s with nothing missing.
- **`web.connect` failed twice on Shimmer3R-9A3F before that**: `SerialPort.open` failed after
  5 s each time, at 09:28:19 and 09:28:52. The same port had opened in this bench Chrome at
  09:13, when it was allowed. By 09:28 the unit had stopped answering Bluetooth Classic from this
  machine: the C# runner's port did not open either ([its run](2026-12-17-windows11-laptop-hil-csharp-java-python.md)), after a phone's links to
  the unit ([the phone's run](2026-12-17-redmi9at-android10-hil-android-react-native.md)). The unit was power cycled at about 09:40, and the run at
  11:00 changed nothing else. So the two failures point at the unit and not at the page.
- **Two bench Chromes were kept, one for each unit,** each with its own profile and DevTools port,
  since a profile is allowed one port.
- **Nothing was written to a unit.**
