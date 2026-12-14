# HIL, csharp: classic.idle_start, config.sampling_rate, link.data_rate, link.reconnect_loop, link.start_on_connected, smoke.quick, soak.config_sessions, stream.in_stream, stream.in_stream_overlap, stream.rest, stream.rollover, usb.reads

- **When:** 2026-12-14
- **Commit:** `d4d25d9cb30fe995b7c87801493db4ba5a5d0222`; `5390fe3cf52887569e661950c7a42889e399b11d`
- **Where:** windows11-laptop, Microsoft Windows 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 40); .NET SDK 10.0.301; Rust 1.99.0 (rust-toolchain.toml), MSVC 14.51 Build Tools
- **Units:** Shimmer3R-2F31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; E747AA7D2F31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; COM48: Shimmer3R Bridge Amplifier+ (SR49-4-0), LogAndStream v1.01.031, MAC D9343268001C

| What | Result |
|---|---|
| `classic.idle_start` (csharp, BLE) | not covered, 1 run(s): Shimmer3R-2F31 ble: a classic item; this run is over ble |
| `config.sampling_rate` (csharp, BLE) | not covered, 1 run(s): Shimmer3R-2F31 ble: it writes the unit's configuration: opt in with --write |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: 74695 bytes in 5000 ms, 14.59 KiB/s: 14939 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (csharp, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (csharp, BLE) | not covered, 1 run(s): Shimmer3R-2F31 ble: not in the C# runner yet: the session completes its open after READY, not on the READY event itself |
| `smoke.quick` (csharp, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.14 V; Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.14 V; stream 1: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 59 ms, accel 9.63 m/s^2; stop returned READY; Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.14 V; stream 2: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 47 ms, accel 9.63 m/s^2; stop returned READY |
| `soak.config_sessions` (csharp, BLE) | not covered, 1 run(s): Shimmer3R-2F31 ble: not in the C# runner yet: the Python HIL's opt-in soak (-m soak) |
| `stream.in_stream` (csharp, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: 503 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 46 ms, accel 9.64 m/s^2; battery 4.14 V, 98 %; status: DeviceStatus { Docked = False, Sensing = True, RtcSet = True, SdLogging = False, Streaming = True, SdPresent = True, SdError = False, RedLedOn = False, UsbPluggedIn = False, AudioRecording = False, AudioFault = False } |
| `stream.in_stream_overlap` (csharp, BLE) | not covered, 1 run(s): Shimmer3R-2F31 ble: not in the C# runner yet: it needs each round's writes counted, below the session |
| `stream.rest` (csharp, BLE) | passed, 1 run(s): Shimmer3R-2F31 ble: 1015 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 120 ms, accel 9.63 m/s^2 |
| `stream.rollover` (csharp, BLE) | not covered, 1 run(s): Shimmer3R-2F31 ble: it streams for minutes: opt in with --long |
| `classic.idle_start` (csharp, Bluetooth Classic) | passed, 1 run(s): E747AA7D2F31 classic: START_STREAMING after 40 s idle took 80 ms |
| `config.sampling_rate` (csharp, Bluetooth Classic) | not covered, 1 run(s): E747AA7D2F31 classic: it writes the unit's configuration: opt in with --write |
| `link.data_rate` (csharp, Bluetooth Classic) | passed, 1 run(s): E747AA7D2F31 classic: 753728 bytes in 5001 ms, 147.18 KiB/s: 150745 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (csharp, Bluetooth Classic) | passed, 1 run(s): E747AA7D2F31 classic: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (csharp, Bluetooth Classic) | not covered, 1 run(s): E747AA7D2F31 classic: not in the C# runner yet: the session completes its open after READY, not on the READY event itself |
| `smoke.quick` (csharp, Bluetooth Classic) | passed, 1 run(s): E747AA7D2F31 classic: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.15 V; Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.15 V; stream 1: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 58 ms, accel 9.64 m/s^2; stop returned READY; Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.15 V; stream 2: 245 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 73 ms, accel 9.64 m/s^2; stop returned READY |
| `soak.config_sessions` (csharp, Bluetooth Classic) | not covered, 1 run(s): E747AA7D2F31 classic: not in the C# runner yet: the Python HIL's opt-in soak (-m soak) |
| `stream.in_stream` (csharp, Bluetooth Classic) | passed, 1 run(s): E747AA7D2F31 classic: 502 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 76 ms, accel 9.64 m/s^2; battery 4.14 V, 97 %; status: DeviceStatus { Docked = False, Sensing = True, RtcSet = True, SdLogging = False, Streaming = True, SdPresent = True, SdError = False, RedLedOn = False, UsbPluggedIn = False, AudioRecording = False, AudioFault = False } |
| `stream.in_stream_overlap` (csharp, Bluetooth Classic) | not covered, 1 run(s): E747AA7D2F31 classic: not in the C# runner yet: it needs each round's writes counted, below the session |
| `stream.rest` (csharp, Bluetooth Classic) | passed, 1 run(s): E747AA7D2F31 classic: 1013 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 83 ms, accel 9.64 m/s^2 |
| `stream.rollover` (csharp, Bluetooth Classic) | not covered, 1 run(s): E747AA7D2F31 classic: it streams for minutes: opt in with --long |
| `usb.reads` (csharp, USB) | passed, 1 run(s): COM48 usb: battery, clock, Bluetooth module and configuration read |

**Not run:** not covered: `classic.idle_start` (csharp), `config.sampling_rate` (csharp), `link.start_on_connected` (csharp), `soak.config_sessions` (csharp), `stream.in_stream_overlap` (csharp), `stream.rollover` (csharp), `config.sampling_rate` (csharp), `link.start_on_connected` (csharp), `soak.config_sessions` (csharp), `stream.in_stream_overlap` (csharp), `stream.rollover` (csharp) (the reasons are in the table); config.sampling_rate (writes the configuration), stream.rollover (10 minutes) and usb.config_write (writes the configuration): opt-in, not asked for; stream.in_stream_overlap, link.start_on_connected, soak.config_sessions: not in the C# runner yet; A trial ahead of wave 3 (DEV-1713), not a release gate: this commit is not tagged. One earlier Classic attempt never reached the unit (the MAC given was not the paired one) and tested nothing, so it is not recorded

## Findings

Nothing failed.
