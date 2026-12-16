# HIL, csharp, python: classic.idle_start, config.sampling_rate, link.data_rate, link.reconnect_loop, link.start_on_connected, sd.abort, smoke.quick, soak.config_sessions, stream.in_stream, stream.in_stream_overlap, stream.rest, stream.rollover

- **When:** 2026-12-16
- **Commit:** `a9a384661860f2e6b367e127a5dae7edd8548129`
- **Where:** windows11-laptop, Windows-10, Microsoft Windows 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 44); Python 3.10.5, bleak; .NET SDK 10.0.301
- **Units:** s3-be92: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9; D8478F04BE92: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9

| What | Result |
|---|---|
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3-be92 ble: 63740 bytes in 5000 ms, 12.45 KiB/s: 12748 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (python, BLE) | passed, 1 run(s): s3-be92 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (python, BLE) | passed, 1 run(s): s3-be92 ble: started on READY (17 channels, 128 Hz known); first sample 266 ms after; 1270 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 125 ms |
| `sd.abort` (python, BLE) | not covered, 1 run(s): s3-be92 ble: the card cannot be read: SD listing of data: not sent; a Shimmer3 has no SD file transfer: its firmware ignores the commands. The item needs a Shimmer3R, undocked, neither logging nor sensing |
| `smoke.quick` (python, BLE) | passed, 1 run(s): s3-be92 ble: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9; battery 3.76 V; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9; battery 3.76 V; stream 1: 634 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 125 ms; stop returned READY; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9; battery 3.76 V; stream 2: 634 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 125 ms; stop returned READY |
| `stream.in_stream` (python, BLE) | passed, 1 run(s): s3-be92 ble: 1278 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 140 ms; battery 3.75 V, 40 %; status: sensing, RTC set, streaming, SD card present |
| `stream.in_stream_overlap` (python, BLE) | passed, 1 run(s): s3-be92 ble: 3 rounds of battery and status asked together; 2564 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 157 ms |
| `stream.rest` (python, BLE) | failed, 1 run(s): s3-be92 ble: host.HostError: the ble link did not open in 3 tries:; the unit did not answer for 39 s after link.start_on_connected over ble; run again once it did |
| `classic.idle_start` (csharp, BLE) | not covered, 1 run(s): D8478F04BE92 ble: a classic item; this run is over ble |
| `config.sampling_rate` (csharp, BLE) | not covered, 1 run(s): D8478F04BE92 ble: it writes the unit's configuration: opt in with --write |
| `link.data_rate` (csharp, BLE) | failed, 1 run(s): D8478F04BE92 ble: 77561 bytes in 5002 ms, 15.14 KiB/s: 15511 packets, 32 missing, 3 bytes dropped; 77561 bytes in 5002 ms, 15.14 KiB/s: 15511 packets, 32 missing, 3 bytes dropped |
| `link.reconnect_loop` (csharp, BLE) | passed, 1 run(s): D8478F04BE92 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (csharp, BLE) | not covered, 1 run(s): D8478F04BE92 ble: not in the C# runner yet: the session completes its open after READY, not on the READY event itself |
| `smoke.quick` (csharp, BLE) | passed, 1 run(s): D8478F04BE92 ble: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9; battery 3.75 V; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9; battery 3.75 V; stream 1: 631 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 132 ms; stop returned READY; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9; battery 3.75 V; stream 2: 631 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 148 ms; stop returned READY |
| `soak.config_sessions` (csharp, BLE) | not covered, 1 run(s): D8478F04BE92 ble: not in the C# runner yet: the Python HIL's opt-in soak (-m soak) |
| `stream.in_stream` (csharp, BLE) | passed, 1 run(s): D8478F04BE92 ble: 1276 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 134 ms; battery 3.75 V, 38 %; status: DeviceStatus { Docked = False, Sensing = True, RtcSet = True, SdLogging = False, Streaming = True, SdPresent = True, SdError = False, RedLedOn = False, UsbPluggedIn = , AudioRecording = , AudioFault = } |
| `stream.in_stream_overlap` (csharp, BLE) | not covered, 1 run(s): D8478F04BE92 ble: not in the C# runner yet: it needs each round's writes counted, below the session |
| `stream.rest` (csharp, BLE) | passed, 1 run(s): D8478F04BE92 ble: 2551 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 131 ms |
| `stream.rollover` (csharp, BLE) | not covered, 1 run(s): D8478F04BE92 ble: it streams for minutes: opt in with --long |

**Not run:** not covered: `sd.abort` (python), `classic.idle_start` (csharp), `config.sampling_rate` (csharp), `link.start_on_connected` (csharp), `soak.config_sessions` (csharp), `stream.in_stream_overlap` (csharp), `stream.rollover` (csharp) (the reasons are in the table); Bluetooth Classic and USB: the unit was not paired or docked on this machine

## Findings

- `stream.rest` (python): s3-be92 ble: host.HostError: the ble link did not open in 3 tries:; the unit did not answer for 39 s after link.start_on_connected over ble; run again once it did
- `link.data_rate` (csharp): D8478F04BE92 ble: 77561 bytes in 5002 ms, 15.14 KiB/s: 15511 packets, 32 missing, 3 bytes dropped; 77561 bytes in 5002 ms, 15.14 KiB/s: 15511 packets, 32 missing, 3 bytes dropped

What the logs show, and what was not established:

- **`stream.rest` (python)** was the last of the eight items. `link.start_on_connected` before it passed and closed its link. The next link opened 23 s later and the first command had no ACK; the suite's probe then found the unit still streaming. It answered once, 28 s on, and then stopped advertising until it was power cycled. Nothing was written to the unit in this run.
- **`link.data_rate` (csharp)** lost 32 packets and 3 bytes in one gap, about one BLE notification of the RN4678's.
- **The cause of neither was established.** Both are what a Shimmer3's RN4678 is known to do over BLE (a notification lost; a stream it does not stop and a module that goes silent), and this unit is on v1.00.012, older than the firmware's fixes around it. The eight items were not run again in one run, with this library or the one before it, so the hang was not reproduced. The [rerun](2026-12-16-windows11-laptop-hil-csharp-python-be92-rerun.md) has each failed item passing.
