# HIL, csharp, python: classic.idle_start, config.sampling_rate, link.data_rate, link.reconnect_loop, link.start_on_connected, sd.abort, smoke.quick, soak.config_sessions, stream.in_stream, stream.in_stream_overlap, stream.rest, stream.rollover

- **When:** 2026-12-17
- **Commit:** `ac166da26bfed0f732848619975f5ba2fcadab55`
- **Where:** windows11-laptop, Windows-10, Microsoft Windows 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 44); Python 3.10.5 (bleak), .NET SDK 10.0.301
- **Units:** s3-be69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; D8478F04BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23

| What | Result |
|---|---|
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3-be69 ble: 47255 bytes in 5000 ms, 9.23 KiB/s: 9451 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (python, BLE) | passed, 1 run(s): s3-be69 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (python, BLE) | passed, 1 run(s): s3-be69 ble: started on READY (31 channels, 51.2 Hz known); first sample 359 ms after; 505 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 141 ms, accel 9.92 m/s^2 |
| `sd.abort` (python, BLE) | not covered, 1 run(s): s3-be69 ble: the card cannot be read: SD listing of data: not sent; a Shimmer3 has no SD file transfer: its firmware ignores the commands. The item needs a Shimmer3R, undocked, neither logging nor sensing |
| `smoke.quick` (python, BLE) | passed, 1 run(s): s3-be69 ble: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 4.14 V; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 4.14 V; stream 1: 250 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 141 ms, accel 9.92 m/s^2; stop returned READY; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 4.14 V; stream 2: 250 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 141 ms, accel 9.92 m/s^2; stop returned READY |
| `stream.in_stream` (python, BLE) | passed, 1 run(s): s3-be69 ble: 507 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 141 ms, accel 9.92 m/s^2; battery 4.14 V, 97 %; status: sensing, RTC set, streaming, SD card present |
| `stream.in_stream_overlap` (python, BLE) | passed, 1 run(s): s3-be69 ble: 3 rounds of battery and status asked together; 1019 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 171 ms, accel 9.92 m/s^2 |
| `stream.rest` (python, BLE) | passed, 1 run(s): s3-be69 ble: 1018 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 157 ms, accel 9.93 m/s^2 |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3-be69 ble: 62327 bytes in 5000 ms, 12.17 KiB/s: 12465 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3-be69 ble: 60757 bytes in 5000 ms, 11.87 KiB/s: 12151 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3-be69 ble: 51180 bytes in 5000 ms, 10.00 KiB/s: 10236 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3-be69 ble: 61228 bytes in 5000 ms, 11.96 KiB/s: 12245 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3-be69 ble: 61542 bytes in 5000 ms, 12.02 KiB/s: 12308 packets, 0 missing, 0 bytes dropped |
| `classic.idle_start` (csharp, BLE) | not covered, 1 run(s): D8478F04BE69 ble: a classic item; this run is over ble |
| `config.sampling_rate` (csharp, BLE) | not covered, 1 run(s): D8478F04BE69 ble: it writes the unit's configuration: opt in with --write |
| `link.data_rate` (csharp, BLE) | failed, 1 run(s): D8478F04BE69 ble: 63583 bytes in 5001 ms, 12.42 KiB/s: 12716 packets, 32 missing, 3 bytes dropped; 63583 bytes in 5001 ms, 12.42 KiB/s: 12716 packets, 32 missing, 3 bytes dropped |
| `link.reconnect_loop` (csharp, BLE) | passed, 1 run(s): D8478F04BE69 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (csharp, BLE) | not covered, 1 run(s): D8478F04BE69 ble: not in the C# runner yet: the session completes its open after READY, not on the READY event itself |
| `smoke.quick` (csharp, BLE) | passed, 1 run(s): D8478F04BE69 ble: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 4.14 V; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 4.14 V; stream 1: 248 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 147 ms, accel 9.92 m/s^2; stop returned READY; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 4.14 V; stream 2: 248 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 121 ms, accel 9.92 m/s^2; stop returned READY |
| `soak.config_sessions` (csharp, BLE) | not covered, 1 run(s): D8478F04BE69 ble: not in the C# runner yet: the Python HIL's opt-in soak (-m soak) |
| `stream.in_stream` (csharp, BLE) | passed, 1 run(s): D8478F04BE69 ble: 506 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 158 ms, accel 9.93 m/s^2; battery 4.13 V, 97 %; status: DeviceStatus { Docked = False, Sensing = True, RtcSet = True, SdLogging = False, Streaming = True, SdPresent = True, SdError = False, RedLedOn = False, UsbPluggedIn = , AudioRecording = , AudioFault = } |
| `stream.in_stream_overlap` (csharp, BLE) | not covered, 1 run(s): D8478F04BE69 ble: not in the C# runner yet: it needs each round's writes counted, below the session |
| `stream.rest` (csharp, BLE) | passed, 1 run(s): D8478F04BE69 ble: 1016 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 135 ms, accel 9.93 m/s^2 |
| `stream.rollover` (csharp, BLE) | not covered, 1 run(s): D8478F04BE69 ble: it streams for minutes: opt in with --long |
| `link.data_rate` (csharp, BLE) | failed, 1 run(s): D8478F04BE69 ble: 31555 bytes in 5001 ms, 6.16 KiB/s: 6309 packets, 33 missing, 8 bytes dropped; 31555 bytes in 5001 ms, 6.16 KiB/s: 6309 packets, 33 missing, 8 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): D8478F04BE69 ble: 48982 bytes in 5000 ms, 9.57 KiB/s: 9796 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): D8478F04BE69 ble: 61856 bytes in 5000 ms, 12.08 KiB/s: 12371 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): D8478F04BE69 ble: 59815 bytes in 5000 ms, 11.68 KiB/s: 11963 packets, 0 missing, 0 bytes dropped |

**Not run:** not covered: `sd.abort` (python), `classic.idle_start` (csharp), `config.sampling_rate` (csharp), `link.start_on_connected` (csharp), `soak.config_sessions` (csharp), `stream.in_stream_overlap` (csharp), `stream.rollover` (csharp) (the reasons are in the table); Bluetooth Classic on Shimmer3-BE69: its pairing with this machine was stale

## Findings

- `link.data_rate` (csharp): D8478F04BE69 ble: 63583 bytes in 5001 ms, 12.42 KiB/s: 12716 packets, 32 missing, 3 bytes dropped; 63583 bytes in 5001 ms, 12.42 KiB/s: 12716 packets, 32 missing, 3 bytes dropped
- `link.data_rate` (csharp): D8478F04BE69 ble: 31555 bytes in 5001 ms, 6.16 KiB/s: 6309 packets, 33 missing, 8 bytes dropped; 31555 bytes in 5001 ms, 6.16 KiB/s: 6309 packets, 33 missing, 8 bytes dropped

What the logs show, and what was not established:

- **`link.data_rate` (csharp) lost about one BLE notification in 2 of its 5 runs.** The first lost
  32 packets and 3 bytes, the second 33 packets and 8 bytes, each in one gap. The other three had
  0 missing. Each run was on a link of its own, 8 s or more after the one before.
- **The same item from Python, on the same unit and adapter in the same sitting, had 0 missing in
  6 of 6.** The rates overlap: C# lost at 12.42 and 6.16 KiB/s and was whole at 9.57 to 12.08;
  Python was whole at 9.23 to 12.17.
- **With 2026-12-16's runs on Shimmer3-BE92 that is 3 of 9 for C# and 0 of 8 for Python**, on a
  Shimmer3 over BLE from this machine. BE92's one loss was the same 32 packets and 3 bytes
  ([its run](2026-12-16-windows11-laptop-hil-csharp-python-be92.md)).
- **The cause was not established, and nothing was changed.** The counts point at the C# side of
  the link more than at the unit, and they are small. Where in the five seconds the gap falls was
  not looked at.
- **The other four C# items passed on their first run**, and every Python item that ran.
- **Nothing was written to the unit.** It was out of its dock, at 4.13 V.
