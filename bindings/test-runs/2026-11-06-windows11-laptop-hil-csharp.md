# HIL, csharp: classic.idle_start, config.sampling_rate, link.data_rate, link.reconnect_loop, link.start_on_connected, smoke.quick, soak.config_sessions, stream.in_stream, stream.in_stream_overlap, stream.rest, stream.rollover

- **When:** 2026-11-06
- **Commit:** `c15009361caf0c5d4455a3abf69f521aec7e29f0`
- **Where:** windows11-laptop, Microsoft Windows 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 19)
- **Units:** E747AA7D2F31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.025, 256 Hz, packet size 9; COM32: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.025, 256 Hz, packet size 9; COM25: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.009, 256 Hz, packet size 9

| What | Result |
|---|---|
| `classic.idle_start` (csharp, BLE) | not covered, 1 run(s): E747AA7D2F31 ble: a classic item; this run is over ble |
| `config.sampling_rate` (csharp, BLE) | not covered, 1 run(s): E747AA7D2F31 ble: it writes the unit's configuration: opt in with --write |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): E747AA7D2F31 ble: 270753 bytes in 5010 ms, 52.78 KiB/s: 54150 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (csharp, BLE) | passed, 1 run(s): E747AA7D2F31 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (csharp, BLE) | not covered, 1 run(s): E747AA7D2F31 ble: not in the C# runner yet: the session completes its open after READY, not on the READY event itself |
| `smoke.quick` (csharp, BLE) | passed, 1 run(s): E747AA7D2F31 ble: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.025, 256 Hz, packet size 9; battery 3.94 V; Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.025, 256 Hz, packet size 9; battery 3.94 V; stream 1: 1250 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 45 ms, accel 9.89 m/s^2; stop returned READY; Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.025, 256 Hz, packet size 9; battery 3.94 V; stream 2: 1249 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 30 ms, accel 9.89 m/s^2; stop returned READY |
| `soak.config_sessions` (csharp, BLE) | not covered, 1 run(s): E747AA7D2F31 ble: not in the C# runner yet: the Python HIL's opt-in soak (-m soak) |
| `stream.in_stream` (csharp, BLE) | passed, 1 run(s): E747AA7D2F31 ble: 2536 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 47 ms, accel 9.89 m/s^2; battery 3.93 V, 76 %; status: DeviceStatus { Docked = False, Sensing = True, RtcSet = True, SdLogging = False, Streaming = True, SdPresent = True, SdError = False, RedLedOn = False, UsbPluggedIn = False } |
| `stream.in_stream_overlap` (csharp, BLE) | not covered, 1 run(s): E747AA7D2F31 ble: not in the C# runner yet: it needs each round's writes counted, below the session |
| `stream.rest` (csharp, BLE) | passed, 1 run(s): E747AA7D2F31 ble: 5086 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 59 ms, accel 9.89 m/s^2 |
| `stream.rollover` (csharp, BLE) | not covered, 1 run(s): E747AA7D2F31 ble: it streams for minutes: opt in with --long |
| `classic.idle_start` (csharp, Bluetooth Classic) | passed, 1 run(s): COM32 classic: START_STREAMING after 40 s idle took 11 ms |
| `config.sampling_rate` (csharp, Bluetooth Classic) | not covered, 1 run(s): COM32 classic: it writes the unit's configuration: opt in with --write |
| `link.data_rate` (csharp, Bluetooth Classic) | passed, 1 run(s): COM32 classic: 797549 bytes in 5007 ms, 155.55 KiB/s: 159509 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (csharp, Bluetooth Classic) | passed, 1 run(s): COM32 classic: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (csharp, Bluetooth Classic) | not covered, 1 run(s): COM32 classic: not in the C# runner yet: the session completes its open after READY, not on the READY event itself |
| `smoke.quick` (csharp, Bluetooth Classic) | passed, 1 run(s): COM32 classic: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.025, 256 Hz, packet size 9; battery 3.95 V; Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.025, 256 Hz, packet size 9; battery 3.95 V; stream 1: 1242 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 48 ms, accel 9.89 m/s^2; stop returned READY; Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.025, 256 Hz, packet size 9; battery 3.95 V; stream 2: 1242 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 36 ms, accel 9.89 m/s^2; stop returned READY |
| `soak.config_sessions` (csharp, Bluetooth Classic) | not covered, 1 run(s): COM32 classic: not in the C# runner yet: the Python HIL's opt-in soak (-m soak) |
| `stream.in_stream` (csharp, Bluetooth Classic) | passed, 1 run(s): COM32 classic: 2529 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 36 ms, accel 9.89 m/s^2; battery 3.94 V, 77 %; status: DeviceStatus { Docked = False, Sensing = True, RtcSet = True, SdLogging = False, Streaming = True, SdPresent = True, SdError = False, RedLedOn = False, UsbPluggedIn = False } |
| `stream.in_stream_overlap` (csharp, Bluetooth Classic) | not covered, 1 run(s): COM32 classic: not in the C# runner yet: it needs each round's writes counted, below the session |
| `stream.rest` (csharp, Bluetooth Classic) | passed, 1 run(s): COM32 classic: 5082 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 53 ms, accel 9.89 m/s^2 |
| `stream.rollover` (csharp, Bluetooth Classic) | not covered, 1 run(s): COM32 classic: it streams for minutes: opt in with --long |
| `classic.idle_start` (csharp, Bluetooth Classic) | passed, 1 run(s): COM25 classic: START_STREAMING after 40 s idle took 24 ms |
| `config.sampling_rate` (csharp, Bluetooth Classic) | not covered, 1 run(s): COM25 classic: it writes the unit's configuration: opt in with --write |
| `link.data_rate` (csharp, Bluetooth Classic) | passed, 1 run(s): COM25 classic: 327508 bytes in 5011 ms, 63.83 KiB/s: 65501 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (csharp, Bluetooth Classic) | passed, 1 run(s): COM25 classic: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (csharp, Bluetooth Classic) | not covered, 1 run(s): COM25 classic: not in the C# runner yet: the session completes its open after READY, not on the READY event itself |
| `smoke.quick` (csharp, Bluetooth Classic) | passed, 1 run(s): COM25 classic: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.009, 256 Hz, packet size 9; battery 3.93 V; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.009, 256 Hz, packet size 9; battery 3.93 V; stream 1: 1272 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 252 ms, accel 9.91 m/s^2; stop returned READY; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.009, 256 Hz, packet size 9; battery 3.93 V; stream 2: 1271 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 233 ms, accel 9.90 m/s^2; stop returned READY |
| `soak.config_sessions` (csharp, Bluetooth Classic) | not covered, 1 run(s): COM25 classic: not in the C# runner yet: the Python HIL's opt-in soak (-m soak) |
| `stream.in_stream` (csharp, Bluetooth Classic) | passed, 1 run(s): COM25 classic: 2579 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 253 ms, accel 9.90 m/s^2; battery 3.93 V, 76 %; status: DeviceStatus { Docked = False, Sensing = True, RtcSet = True, SdLogging = False, Streaming = True, SdPresent = True, SdError = False, RedLedOn = False, UsbPluggedIn = } |
| `stream.in_stream_overlap` (csharp, Bluetooth Classic) | not covered, 1 run(s): COM25 classic: not in the C# runner yet: it needs each round's writes counted, below the session |
| `stream.rest` (csharp, Bluetooth Classic) | passed, 1 run(s): COM25 classic: 5112 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 255 ms, accel 9.91 m/s^2 |
| `stream.rollover` (csharp, Bluetooth Classic) | not covered, 1 run(s): COM25 classic: it streams for minutes: opt in with --long |

**Not run:** not covered: `classic.idle_start` (csharp), `config.sampling_rate` (csharp), `link.start_on_connected` (csharp), `soak.config_sessions` (csharp), `stream.in_stream_overlap` (csharp), `stream.rollover` (csharp), `config.sampling_rate` (csharp), `link.start_on_connected` (csharp), `soak.config_sessions` (csharp), `stream.in_stream_overlap` (csharp), `stream.rollover` (csharp), `config.sampling_rate` (csharp), `link.start_on_connected` (csharp), `soak.config_sessions` (csharp), `stream.in_stream_overlap` (csharp), `stream.rollover` (csharp) (the reasons are in the table)

## Findings

Nothing failed.
