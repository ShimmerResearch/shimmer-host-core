# HIL, csharp, java, python: classic.idle_start, config.sampling_rate, link.data_rate, link.reconnect_loop, link.start_on_connected, sd.abort, smoke.quick, soak.config_sessions, stream.in_stream, stream.in_stream_overlap, stream.rest, stream.rollover, usb.reads

- **When:** 2026-12-16
- **Commit:** `371a82cea8ff78b66c20871d2ebcff8ab0e69a49`
- **Where:** windows11-laptop, Windows-10, Microsoft Windows 10.0.26200, Windows 11 10.0
- **Toolchains:** the library 0.1.0 (ABI 44); Python 3.10.5, .NET SDK 10.0.301 (net8.0), OpenJDK 17 (Amazon Corretto 17.0.21) under Gradle, Visual Studio's C++ tools
- **Units:** s3r-9a3f: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; C41C09399A3F: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; Shimmer3R-9A3F: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; COM14: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, MAC C41C09399A3F

| What | Result |
|---|---|
| `classic.idle_start` (python, Bluetooth Classic) | passed, 1 run(s): s3r-9a3f classic: START_STREAMING after 40 s idle took 47 ms |
| `link.data_rate` (python, Bluetooth Classic) | passed, 1 run(s): s3r-9a3f classic: 710987 bytes in 5000 ms, 138.86 KiB/s: 142197 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (python, Bluetooth Classic) | passed, 1 run(s): s3r-9a3f classic: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (python, Bluetooth Classic) | passed, 1 run(s): s3r-9a3f classic: started on READY (31 channels, 51.2 Hz known); first sample 297 ms after; 504 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 109 ms, accel 9.73 m/s^2 |
| `sd.abort` (python, Bluetooth Classic) | not covered, 1 run(s): s3r-9a3f classic: no file of 65536 to 1048576 bytes in a session under data/ |
| `stream.in_stream` (python, Bluetooth Classic) | passed, 1 run(s): s3r-9a3f classic: 503 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 94 ms, accel 9.73 m/s^2; battery 4.03 V, 88 %; status: sensing, RTC set, streaming, SD card present, USB not plugged in |
| `stream.in_stream_overlap` (python, Bluetooth Classic) | passed, 1 run(s): s3r-9a3f classic: 3 rounds of battery and status asked together; 1016 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 109 ms, accel 9.73 m/s^2 |
| `stream.rest` (python, Bluetooth Classic) | passed, 1 run(s): s3r-9a3f classic: 1015 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 94 ms, accel 9.73 m/s^2 |
| `classic.idle_start` (csharp, Bluetooth Classic) | passed, 1 run(s): C41C09399A3F classic: START_STREAMING after 40 s idle took 28 ms |
| `config.sampling_rate` (csharp, Bluetooth Classic) | not covered, 1 run(s): C41C09399A3F classic: it writes the unit's configuration: opt in with --write |
| `link.data_rate` (csharp, Bluetooth Classic) | passed, 1 run(s): C41C09399A3F classic: 723207 bytes in 5001 ms, 141.22 KiB/s: 144641 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (csharp, Bluetooth Classic) | passed, 1 run(s): C41C09399A3F classic: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (csharp, Bluetooth Classic) | not covered, 1 run(s): C41C09399A3F classic: not in the C# runner yet: the session completes its open after READY, not on the READY event itself |
| `smoke.quick` (csharp, Bluetooth Classic) | passed, 1 run(s): C41C09399A3F classic: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.01 V; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.01 V; stream 1: 247 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 66 ms, accel 9.73 m/s^2; stop returned READY; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.01 V; stream 2: 245 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 63 ms, accel 9.72 m/s^2; stop returned READY |
| `soak.config_sessions` (csharp, Bluetooth Classic) | not covered, 1 run(s): C41C09399A3F classic: not in the C# runner yet: the Python HIL's opt-in soak (-m soak) |
| `stream.in_stream` (csharp, Bluetooth Classic) | passed, 1 run(s): C41C09399A3F classic: 502 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 65 ms, accel 9.73 m/s^2; battery 4.03 V, 88 %; status: DeviceStatus { Docked = False, Sensing = True, RtcSet = True, SdLogging = False, Streaming = True, SdPresent = True, SdError = False, RedLedOn = False, UsbPluggedIn = False, AudioRecording = False, AudioFault = False } |
| `stream.in_stream_overlap` (csharp, Bluetooth Classic) | not covered, 1 run(s): C41C09399A3F classic: not in the C# runner yet: it needs each round's writes counted, below the session |
| `stream.rest` (csharp, Bluetooth Classic) | passed, 1 run(s): C41C09399A3F classic: 1013 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 64 ms, accel 9.73 m/s^2 |
| `stream.rollover` (csharp, Bluetooth Classic) | not covered, 1 run(s): C41C09399A3F classic: it streams for minutes: opt in with --long |
| `classic.idle_start` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-9A3F classic: START_STREAMING after 40 s idle took 10 ms |
| `config.sampling_rate` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: opt-in: it writes the unit's configuration; run with --write |
| `link.data_rate` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: not yet in the Java Classic runner; the Python HIL covers it |
| `link.reconnect_loop` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-9A3F classic: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: not yet in the Java Classic runner; the Python HIL covers it |
| `smoke.quick` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-9A3F classic: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.04 V; stream 1: 245 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 64 ms, accel 9.73 m/s^2; stop returned READY; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.04 V; stream 2: 245 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 65 ms, accel 9.72 m/s^2; stop returned READY |
| `soak.config_sessions` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: not yet in the Java Classic runner; the Python HIL covers it |
| `stream.in_stream` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-9A3F classic: 502 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 67 ms, accel 9.73 m/s^2; battery 4.03 V, 88 %; status: sensing, RTC set, streaming, SD card present, USB not plugged in |
| `stream.in_stream_overlap` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: not yet in the Java Classic runner; the Python HIL covers it |
| `stream.rest` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-9A3F classic: 1013 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 62 ms, accel 9.73 m/s^2 |
| `stream.rollover` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-9A3F classic: opt-in: a ten-minute stream; run with --long |
| `usb.reads` (csharp, USB) | passed, 1 run(s): COM14 usb: battery, clock, Bluetooth module and configuration read |
| `usb.reads` (java, USB) | passed, 1 run(s): COM14 usb: battery, clock, Bluetooth module and configuration read |

**Not run:** not covered: `sd.abort` (python), `config.sampling_rate` (csharp), `link.start_on_connected` (csharp), `soak.config_sessions` (csharp), `stream.in_stream_overlap` (csharp), `stream.rollover` (csharp), `config.sampling_rate` (java), `link.data_rate` (java), `link.start_on_connected` (java), `soak.config_sessions` (java), `stream.in_stream_overlap` (java), `stream.rollover` (java) (the reasons are in the table); BLE: run on this unit earlier the same day (2026-12-16-windows11-laptop-hil-csharp-python.md); Any write (config.sampling_rate, usb.config_write) and the long items (stream.rollover, the soak): not asked for

## Findings

Nothing failed, and nothing was written to the unit.

- **A fresh clone.** The runs were made from a new clone of `main` in an empty folder, built and
  tested by the README's commands alone: `cargo build --release` (no warnings),
  `cargo test --release` (2308 passed) and `python -m pytest` in `bindings/python` (706 passed, 7
  skipped, on Python 3.10). Each runner found the library in the clone's `target/release`, with
  `SHIMMER_HOST_CORE_LIBRARY` unset. The working tree was clean afterwards.
- **Java's USB runner on Windows, for the first time.** `hilUsb` opened `COM14`, a Shimmer3R's
  USB-C port, through `SerialLink.openUsb`. Until 2026-12-16 the runner refused Windows.
- **Bluetooth Classic at C ABI 44 on Windows.** The earlier Classic runs here were at C ABI 40.
- **The unit** is one Shimmer3R, named three ways above because each runner is given it its own
  way: the rig file's name (Python), its MAC (C#) and the name it reports (Java).
