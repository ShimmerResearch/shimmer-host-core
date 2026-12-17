# HIL, csharp, java, python: classic.idle_start, config.sampling_rate, link.data_rate, link.reconnect_loop, link.start_on_connected, sd.abort, smoke.quick, soak.config_sessions, stream.in_stream, stream.in_stream_overlap, stream.rest, stream.rollover

- **When:** 2026-12-17
- **Commit:** `ac166da26bfed0f732848619975f5ba2fcadab55`
- **Where:** windows11-laptop, Windows-10, Microsoft Windows 10.0.26200, Windows 11 10.0
- **Toolchains:** the library 0.1.0 (ABI 44); Python 3.10.5, .NET SDK 10.0.301, JDK 17
- **Units:** s3-be69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; D8478F04BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; C41C09399A3F: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23

| What | Result |
|---|---|
| `classic.idle_start` (python, Bluetooth Classic) | passed, 1 run(s): s3-be69 classic: START_STREAMING after 40 s idle took 47 ms |
| `link.data_rate` (python, Bluetooth Classic) | passed, 1 run(s): s3-be69 classic: 280516 bytes in 5000 ms, 54.79 KiB/s: 56103 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (python, Bluetooth Classic) | passed, 1 run(s): s3-be69 classic: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (python, Bluetooth Classic) | passed, 1 run(s): s3-be69 classic: started on READY (31 channels, 51.2 Hz known); first sample 250 ms after; 505 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 63 ms, accel 9.93 m/s^2 |
| `sd.abort` (python, Bluetooth Classic) | not covered, 1 run(s): s3-be69 classic: the card cannot be read: SD listing of data: not sent; a Shimmer3 has no SD file transfer: its firmware ignores the commands. The item needs a Shimmer3R, undocked, neither logging nor sensing |
| `stream.in_stream` (python, Bluetooth Classic) | passed, 1 run(s): s3-be69 classic: 507 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 63 ms, accel 9.93 m/s^2; battery 4.09 V, 93 %; status: sensing, RTC set, streaming, SD card present |
| `stream.in_stream_overlap` (python, Bluetooth Classic) | passed, 1 run(s): s3-be69 classic: 3 rounds of battery and status asked together; 1021 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 94 ms, accel 9.93 m/s^2 |
| `stream.rest` (python, Bluetooth Classic) | passed, 1 run(s): s3-be69 classic: 1020 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 63 ms, accel 9.93 m/s^2 |
| `classic.idle_start` (csharp, Bluetooth Classic) | passed, 1 run(s): D8478F04BE69 classic: START_STREAMING after 40 s idle took 20 ms |
| `config.sampling_rate` (csharp, Bluetooth Classic) | not covered, 1 run(s): D8478F04BE69 classic: it writes the unit's configuration: opt in with --write |
| `link.data_rate` (csharp, Bluetooth Classic) | passed, 1 run(s): D8478F04BE69 classic: 300996 bytes in 5000 ms, 58.79 KiB/s: 60199 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (csharp, Bluetooth Classic) | passed, 1 run(s): D8478F04BE69 classic: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (csharp, Bluetooth Classic) | not covered, 1 run(s): D8478F04BE69 classic: not in the C# runner yet: the session completes its open after READY, not on the READY event itself |
| `smoke.quick` (csharp, Bluetooth Classic) | passed, 1 run(s): D8478F04BE69 classic: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 4.09 V; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 4.09 V; stream 1: 247 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 41 ms, accel 9.93 m/s^2; stop returned READY; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 4.09 V; stream 2: 247 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 48 ms, accel 9.93 m/s^2; stop returned READY |
| `soak.config_sessions` (csharp, Bluetooth Classic) | not covered, 1 run(s): D8478F04BE69 classic: not in the C# runner yet: the Python HIL's opt-in soak (-m soak) |
| `stream.in_stream` (csharp, Bluetooth Classic) | passed, 1 run(s): D8478F04BE69 classic: 505 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 36 ms, accel 9.93 m/s^2; battery 4.07 V, 92 %; status: DeviceStatus { Docked = False, Sensing = True, RtcSet = True, SdLogging = False, Streaming = True, SdPresent = True, SdError = False, RedLedOn = False, UsbPluggedIn = , AudioRecording = , AudioFault = } |
| `stream.in_stream_overlap` (csharp, Bluetooth Classic) | not covered, 1 run(s): D8478F04BE69 classic: not in the C# runner yet: it needs each round's writes counted, below the session |
| `stream.rest` (csharp, Bluetooth Classic) | passed, 1 run(s): D8478F04BE69 classic: 1016 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 50 ms, accel 9.93 m/s^2 |
| `stream.rollover` (csharp, Bluetooth Classic) | not covered, 1 run(s): D8478F04BE69 classic: it streams for minutes: opt in with --long |
| `classic.idle_start` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3-BE69 classic: START_STREAMING after 40 s idle took 27 ms |
| `config.sampling_rate` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3-BE69 classic: opt-in: it writes the unit's configuration; run with --write |
| `link.data_rate` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3-BE69 classic: not yet in the Java Classic runner; the Python HIL covers it |
| `link.reconnect_loop` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3-BE69 classic: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3-BE69 classic: not yet in the Java Classic runner; the Python HIL covers it |
| `smoke.quick` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3-BE69 classic: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 4.08 V; stream 1: 248 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 55 ms, accel 9.93 m/s^2; stop returned READY; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 4.08 V; stream 2: 248 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 52 ms, accel 9.93 m/s^2; stop returned READY |
| `soak.config_sessions` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3-BE69 classic: not yet in the Java Classic runner; the Python HIL covers it |
| `stream.in_stream` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3-BE69 classic: 504 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 52 ms, accel 9.93 m/s^2; battery 4.08 V, 93 %; status: sensing, RTC set, streaming, SD card present |
| `stream.in_stream_overlap` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3-BE69 classic: not yet in the Java Classic runner; the Python HIL covers it |
| `stream.rest` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3-BE69 classic: 1016 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 46 ms, accel 9.92 m/s^2 |
| `stream.rollover` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3-BE69 classic: opt-in: a ten-minute stream; run with --long |
| `smoke.quick` (csharp, BLE) | passed, 1 run(s): C41C09399A3F ble: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.10 V; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.10 V; stream 1: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 34 ms, accel 9.70 m/s^2; stop returned READY; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.10 V; stream 2: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 44 ms, accel 9.70 m/s^2; stop returned READY |
| `smoke.quick` (csharp, Bluetooth Classic) | failed, 1 run(s): C41C09399A3F classic: the link did not open: The semaphore timeout period has expired. : 'COM51' |
| `smoke.quick` (csharp, Bluetooth Classic) | failed, 1 run(s): C41C09399A3F classic: the link did not open: The semaphore timeout period has expired. : 'COM51' |

**Not run:** not covered: `sd.abort` (python), `config.sampling_rate` (csharp), `link.start_on_connected` (csharp), `soak.config_sessions` (csharp), `stream.in_stream_overlap` (csharp), `stream.rollover` (csharp), `config.sampling_rate` (java), `link.data_rate` (java), `link.start_on_connected` (java), `soak.config_sessions` (java), `stream.in_stream_overlap` (java), `stream.rollover` (java) (the reasons are in the table)

## Findings

- `smoke.quick` (csharp): C41C09399A3F classic: the link did not open: The semaphore timeout period has expired. : 'COM51'
- `smoke.quick` (csharp): C41C09399A3F classic: the link did not open: The semaphore timeout period has expired. : 'COM51'

What the logs show, and what was not established:

- **Bluetooth Classic on Shimmer3-BE69 passed in all three bindings**: Python 7 of 7 run, C# 6 of
  6 and Java 5 of 5. The unit was paired with this machine that morning. Nothing was written to
  it.
- **The three `smoke.quick` (csharp) rows on `C41C09399A3F` are probes of Shimmer3R-9A3F**, made
  because a phone's scans had stopped finding it ([the phone's run](2026-12-17-redmi9at-android10-hil-android-react-native.md) has the account).
  Over BLE, to its address, it passed at 09:27. Over Bluetooth Classic at 09:29 and 09:30 its port
  did not open, three tries each. From 09:29 this machine's scan heard nothing from its address.
- **Why the unit stopped answering was not established.** It had passed Bluetooth Classic and USB
  on this machine the day before. Power cycled at about 09:40, it answered again on both links.
