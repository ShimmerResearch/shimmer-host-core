# HIL, csharp, python: classic.idle_start, config.sampling_rate, link.data_rate, link.reconnect_loop, link.start_on_connected, sd.abort, smoke.quick, soak.config_sessions, stream.in_stream, stream.in_stream_overlap, stream.rest, stream.rollover

- **When:** 2026-12-16
- **Commit:** `d3e386678e3230006288ec0d6201b837345ab5d6`
- **Where:** windows11-laptop, Windows-10, Microsoft Windows 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 44); Python 3.10.5, bleak; .NET SDK 10.0.301
- **Units:** s3r-9a3f: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; C41C09399A3F: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23

| What | Result |
|---|---|
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 607160 bytes in 5000 ms, 118.59 KiB/s: 121432 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: started on READY (31 channels, 51.2 Hz known); first sample 250 ms after; 502 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 62 ms, accel 9.70 m/s^2 |
| `sd.abort` (python, BLE) | not covered, 1 run(s): s3r-9a3f ble: no file of 65536 to 1048576 bytes in a session under data/ |
| `smoke.quick` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.13 V; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.13 V; stream 1: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 47 ms, accel 9.70 m/s^2; stop returned READY; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.13 V; stream 2: 247 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 47 ms, accel 9.70 m/s^2; stop returned READY |
| `stream.in_stream` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 502 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 47 ms, accel 9.70 m/s^2; battery 4.13 V, 97 %; status: sensing, RTC set, streaming, SD card present, USB not plugged in |
| `stream.in_stream_overlap` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 3 rounds of battery and status asked together; 1015 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 47 ms, accel 9.70 m/s^2 |
| `stream.rest` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 1015 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 47 ms, accel 9.70 m/s^2 |
| `classic.idle_start` (csharp, BLE) | not covered, 1 run(s): C41C09399A3F ble: a classic item; this run is over ble |
| `config.sampling_rate` (csharp, BLE) | not covered, 1 run(s): C41C09399A3F ble: it writes the unit's configuration: opt in with --write |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): C41C09399A3F ble: 563222 bytes in 5000 ms, 110.00 KiB/s: 112644 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (csharp, BLE) | passed, 1 run(s): C41C09399A3F ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (csharp, BLE) | not covered, 1 run(s): C41C09399A3F ble: not in the C# runner yet: the session completes its open after READY, not on the READY event itself |
| `smoke.quick` (csharp, BLE) | passed, 1 run(s): C41C09399A3F ble: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.15 V; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.15 V; stream 1: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 45 ms, accel 9.70 m/s^2; stop returned READY; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.15 V; stream 2: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 47 ms, accel 9.70 m/s^2; stop returned READY |
| `soak.config_sessions` (csharp, BLE) | not covered, 1 run(s): C41C09399A3F ble: not in the C# runner yet: the Python HIL's opt-in soak (-m soak) |
| `stream.in_stream` (csharp, BLE) | passed, 1 run(s): C41C09399A3F ble: 503 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 59 ms, accel 9.70 m/s^2; battery 4.12 V, 96 %; status: DeviceStatus { Docked = False, Sensing = True, RtcSet = True, SdLogging = False, Streaming = True, SdPresent = True, SdError = False, RedLedOn = False, UsbPluggedIn = False, AudioRecording = False, AudioFault = False } |
| `stream.in_stream_overlap` (csharp, BLE) | not covered, 1 run(s): C41C09399A3F ble: not in the C# runner yet: it needs each round's writes counted, below the session |
| `stream.rest` (csharp, BLE) | passed, 1 run(s): C41C09399A3F ble: 1014 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 59 ms, accel 9.70 m/s^2 |
| `stream.rollover` (csharp, BLE) | not covered, 1 run(s): C41C09399A3F ble: it streams for minutes: opt in with --long |

**Not run:** not covered: `sd.abort` (python), `classic.idle_start` (csharp), `config.sampling_rate` (csharp), `link.start_on_connected` (csharp), `soak.config_sessions` (csharp), `stream.in_stream_overlap` (csharp), `stream.rollover` (csharp) (the reasons are in the table); Bluetooth Classic and USB: the unit was not paired or docked on this machine; A Shimmer3: the one free unit (BE92) is on LogAndStream v1.00.012, not the current v1.01.015, and was only connected to (handshake READY), not tested; The other bindings' runners (Java, Android, React Native, Dart, Swift, browser)

## Findings

Nothing failed.
