# HIL, android, react-native: classic.idle_start, config.sampling_rate, link.data_rate, link.reconnect_loop, link.start_on_connected, smoke.quick, soak.config_sessions, stream.in_stream, stream.in_stream_overlap, stream.rest, stream.rollover

- **When:** 2026-12-17
- **Commit:** `ac166da26bfed0f732848619975f5ba2fcadab55`
- **Where:** redmi9at-android10, Android 10
- **Toolchains:** the library 0.1.0 (ABI 44); Android 10, armeabi-v7a; built on Windows 11 with NDK 30.0.16248370 (the AAR's app) and 27.1.12297006 (the React Native app)
- **Units:** Shimmer3R-9A3F: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; S3BLE-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23

| What | Result |
|---|---|
| `classic.idle_start` (android, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: a Bluetooth Classic item; the Android runner has BLE only |
| `config.sampling_rate` (android, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: an opt-in configuration write; the Android runner has no write items yet |
| `link.data_rate` (android, BLE) | passed, 1 run(s): Shimmer3R-9A3F ble: 170344 bytes in 5002 ms, 33.26 KiB/s: 34068 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (android, BLE) | passed, 1 run(s): Shimmer3R-9A3F ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (android, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: not yet in the Android runner |
| `smoke.quick` (android, BLE) | passed, 1 run(s): Shimmer3R-9A3F ble: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.08 V; stream 1: 247 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 40 ms, accel 9.70 m/s^2; stop returned READY; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.08 V; stream 2: 247 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 36 ms, accel 9.70 m/s^2; stop returned READY |
| `soak.config_sessions` (android, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: an opt-in soak; the Android runner has no soak yet |
| `stream.in_stream` (android, BLE) | passed, 1 run(s): Shimmer3R-9A3F ble: 504 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 90 ms, accel 9.70 m/s^2; battery 4.09 V, 94 %; status: sensing, RTC set, streaming, SD card present, USB not plugged in |
| `stream.in_stream_overlap` (android, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: not yet in the Android runner |
| `stream.rest` (android, BLE) | passed, 1 run(s): Shimmer3R-9A3F ble: 1016 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 37 ms, accel 9.70 m/s^2 |
| `stream.rollover` (android, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: an opt-in ten-minute run; the Android runner has no long items yet |
| `classic.idle_start` (android, BLE) | not covered, 1 run(s): S3BLE-BE69 ble: a Bluetooth Classic item; the Android runner has BLE only |
| `config.sampling_rate` (android, BLE) | not covered, 1 run(s): S3BLE-BE69 ble: an opt-in configuration write; the Android runner has no write items yet |
| `link.data_rate` (android, BLE) | passed, 1 run(s): S3BLE-BE69 ble: 49296 bytes in 5003 ms, 9.62 KiB/s: 9859 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (android, BLE) | passed, 1 run(s): S3BLE-BE69 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (android, BLE) | not covered, 1 run(s): S3BLE-BE69 ble: not yet in the Android runner |
| `smoke.quick` (android, BLE) | passed, 1 run(s): S3BLE-BE69 ble: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 4.08 V; stream 1: 251 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 139 ms, accel 9.92 m/s^2; stop returned READY; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 4.08 V; stream 2: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 134 ms, accel 9.92 m/s^2; stop returned READY |
| `soak.config_sessions` (android, BLE) | not covered, 1 run(s): S3BLE-BE69 ble: an opt-in soak; the Android runner has no soak yet |
| `stream.in_stream` (android, BLE) | passed, 1 run(s): S3BLE-BE69 ble: 503 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 138 ms, accel 9.92 m/s^2; battery 4.08 V, 93 %; status: sensing, RTC set, streaming, SD card present |
| `stream.in_stream_overlap` (android, BLE) | not covered, 1 run(s): S3BLE-BE69 ble: not yet in the Android runner |
| `stream.rest` (android, BLE) | passed, 1 run(s): S3BLE-BE69 ble: 1019 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 141 ms, accel 9.92 m/s^2 |
| `stream.rollover` (android, BLE) | not covered, 1 run(s): S3BLE-BE69 ble: an opt-in ten-minute run; the Android runner has no long items yet |
| `classic.idle_start` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: React Native has no Bluetooth Classic link here (iOS has none; Android needs a native module of its own) |
| `config.sampling_rate` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: opt-in: it writes the configuration (--write) |
| `link.data_rate` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: not found over BLE in 30 s of scanning (off, out of range, or held by another host) |
| `link.reconnect_loop` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: not found over BLE in 30 s of scanning (off, out of range, or held by another host) |
| `link.start_on_connected` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: not yet in the React Native runner |
| `smoke.quick` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: not found over BLE in 30 s of scanning (off, out of range, or held by another host) |
| `soak.config_sessions` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: the opt-in soak is the Python suite's (-m soak) |
| `stream.in_stream` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: not found over BLE in 30 s of scanning (off, out of range, or held by another host) |
| `stream.in_stream_overlap` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: not yet in the React Native runner |
| `stream.rest` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: not found over BLE in 30 s of scanning (off, out of range, or held by another host) |
| `stream.rollover` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: opt-in: a 10-minute stream (--long) |
| `classic.idle_start` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: React Native has no Bluetooth Classic link here (iOS has none; Android needs a native module of its own) |
| `config.sampling_rate` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: opt-in: it writes the configuration (--write) |
| `link.data_rate` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: not found over BLE in 30 s of scanning (off, out of range, or held by another host) |
| `link.reconnect_loop` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: not found over BLE in 30 s of scanning (off, out of range, or held by another host) |
| `link.start_on_connected` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: not yet in the React Native runner |
| `smoke.quick` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: not found over BLE in 30 s of scanning (off, out of range, or held by another host) |
| `soak.config_sessions` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: the opt-in soak is the Python suite's (-m soak) |
| `stream.in_stream` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: not found over BLE in 30 s of scanning (off, out of range, or held by another host) |
| `stream.in_stream_overlap` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: not yet in the React Native runner |
| `stream.rest` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: not found over BLE in 30 s of scanning (off, out of range, or held by another host) |
| `stream.rollover` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: opt-in: a 10-minute stream (--long) |
| `classic.idle_start` (react-native, BLE) | not covered, 1 run(s): S3BLE-BE69 ble: React Native has no Bluetooth Classic link here (iOS has none; Android needs a native module of its own) |
| `config.sampling_rate` (react-native, BLE) | not covered, 1 run(s): S3BLE-BE69 ble: opt-in: it writes the configuration (--write) |
| `link.data_rate` (react-native, BLE) | passed, 1 run(s): S3BLE-BE69 ble: 18838 bytes in 5005 ms, 3.68 KiB/s: 3767 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (react-native, BLE) | passed, 1 run(s): S3BLE-BE69 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (react-native, BLE) | not covered, 1 run(s): S3BLE-BE69 ble: not yet in the React Native runner |
| `smoke.quick` (react-native, BLE) | passed, 1 run(s): S3BLE-BE69 ble: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 4.08 V; stream 1: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 148 ms, accel 9.93 m/s^2; stop returned READY; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 4.08 V; stream 2: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 147 ms, accel 9.92 m/s^2; stop returned READY |
| `soak.config_sessions` (react-native, BLE) | not covered, 1 run(s): S3BLE-BE69 ble: the opt-in soak is the Python suite's (-m soak) |
| `stream.in_stream` (react-native, BLE) | passed, 1 run(s): S3BLE-BE69 ble: 507 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 148 ms, accel 9.92 m/s^2; battery 4.08 V, 92 % |
| `stream.in_stream_overlap` (react-native, BLE) | not covered, 1 run(s): S3BLE-BE69 ble: not yet in the React Native runner |
| `stream.rest` (react-native, BLE) | passed, 1 run(s): S3BLE-BE69 ble: 1019 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 150 ms, accel 9.92 m/s^2 |
| `stream.rollover` (react-native, BLE) | not covered, 1 run(s): S3BLE-BE69 ble: opt-in: a 10-minute stream (--long) |
| `classic.idle_start` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: React Native has no Bluetooth Classic link here (iOS has none; Android needs a native module of its own) |
| `config.sampling_rate` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: opt-in: it writes the configuration (--write) |
| `link.data_rate` (react-native, BLE) | passed, 1 run(s): Shimmer3R-9A3F ble: 42971 bytes in 5030 ms, 8.34 KiB/s: 8594 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (react-native, BLE) | passed, 1 run(s): Shimmer3R-9A3F ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: not yet in the React Native runner |
| `smoke.quick` (react-native, BLE) | passed, 1 run(s): Shimmer3R-9A3F ble: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.05 V; stream 1: 247 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 41 ms, accel 9.70 m/s^2; stop returned READY; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.05 V; stream 2: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 25 ms, accel 9.70 m/s^2; stop returned READY |
| `soak.config_sessions` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: the opt-in soak is the Python suite's (-m soak) |
| `stream.in_stream` (react-native, BLE) | passed, 1 run(s): Shimmer3R-9A3F ble: 505 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 68 ms, accel 9.70 m/s^2; battery 4.08 V, 93 % |
| `stream.in_stream_overlap` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: not yet in the React Native runner |
| `stream.rest` (react-native, BLE) | passed, 1 run(s): Shimmer3R-9A3F ble: 1015 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 35 ms, accel 9.70 m/s^2 |
| `stream.rollover` (react-native, BLE) | not covered, 1 run(s): Shimmer3R-9A3F ble: opt-in: a 10-minute stream (--long) |

**Not run:** not covered: `classic.idle_start` (android), `config.sampling_rate` (android), `link.start_on_connected` (android), `soak.config_sessions` (android), `stream.in_stream_overlap` (android), `stream.rollover` (android), `classic.idle_start` (android), `config.sampling_rate` (android), `link.start_on_connected` (android), `soak.config_sessions` (android), `stream.in_stream_overlap` (android), `stream.rollover` (android), `classic.idle_start` (react-native), `config.sampling_rate` (react-native), `link.data_rate` (react-native), `link.reconnect_loop` (react-native), `link.start_on_connected` (react-native), `smoke.quick` (react-native), `soak.config_sessions` (react-native), `stream.in_stream` (react-native), `stream.in_stream_overlap` (react-native), `stream.rest` (react-native), `stream.rollover` (react-native), `classic.idle_start` (react-native), `config.sampling_rate` (react-native), `link.data_rate` (react-native), `link.reconnect_loop` (react-native), `link.start_on_connected` (react-native), `smoke.quick` (react-native), `soak.config_sessions` (react-native), `stream.in_stream` (react-native), `stream.in_stream_overlap` (react-native), `stream.rest` (react-native), `stream.rollover` (react-native), `classic.idle_start` (react-native), `config.sampling_rate` (react-native), `link.start_on_connected` (react-native), `soak.config_sessions` (react-native), `stream.in_stream_overlap` (react-native), `stream.rollover` (react-native), `classic.idle_start` (react-native), `config.sampling_rate` (react-native), `link.start_on_connected` (react-native), `soak.config_sessions` (react-native), `stream.in_stream_overlap` (react-native), `stream.rollover` (react-native) (the reasons are in the table)

## Findings

Nothing failed on a unit the scan found, and nothing was written to a unit.

- **The Android binding's app passed on both units**, 5 of 5 covered on each: Shimmer3R-9A3F
  first, then Shimmer3-BE69, given as `S3BLE-BE69`, the name it advertises.
- **React Native passed on both units**, 5 of 5 covered on each: Shimmer3-BE69 straight after the
  Android app's run on it, and Shimmer3R-9A3F at 09:41, once it had been power cycled.
- **Before the power cycle React Native did not find Shimmer3R-9A3F**: two runs, each
  `not_covered` after 30 s of scanning. The first also ran behind Android's permission prompt for
  the newly installed app. The second ran with the permission granted.
- **After the Android app's last link to it, the Shimmer3R went unheard by name.** That link
  closed at 09:20:10. Then:
  - 09:20:31 and 09:21:32: the React Native scans found no `Shimmer3R-9A3F*`.
  - 09:23: the Android app's `smoke.quick` alone: "no device named Shimmer3R-9A3F* advertising
    within 20 s". The next run on the phone replaced its report, so it is not in the table.
  - 09:24: two scans from a Windows laptop heard its address advertising the serial service,
    with no name.
  - 09:27: a link to its address over BLE from that laptop passed `smoke.quick`, and the scan
    after it heard the name again.
  - 09:28 to 09:30: its Bluetooth Classic port did not open from the laptop, in four attempts,
    and from 09:29 the laptop's scan heard nothing from its address
    ([the laptop's run](2026-12-17-windows11-laptop-hil-csharp-java-python.md)).
  - About 09:40: power cycled. The React Native run above then found it by name and passed.
  - 11:01: the laptop's scan again heard its address with no name, after that run's links. Its
    Bluetooth Classic port had opened a minute before
    ([the web page's run](2026-12-17-windows11-laptop-hil-web-classic.md)), so the missing name alone does not stop Bluetooth Classic.
  - 11:10: after twenty BLE links to its address from the laptop, the scan heard the name again.
    So a BLE link from another host has brought the name back both times.
- **This is the third Shimmer3R to go unheard after a link from a phone**
  ([2026-12-14](2026-12-14-redmi9a-android10-hil-android.md), on two others). New here: another
  host's scan heard it without its name, where on 2026-12-14 a laptop found the units by name
  throughout; and once it also refused Bluetooth Classic and stopped advertising.
- **The Shimmer3 did not show it.** React Native's scan found BE69 at once after the Android
  app's links to it. On 2026-12-14 a Shimmer3 had not been tried.
- **The cause was not established.**
- **The React Native example app needed two changes to build on Windows, neither kept in the
  repository.** Its Android build had not been made on Windows before.
  - The generated `Android-autolinking.cmake` named the package's own codegen directory with
    backslashes, which CMake refused as a parse error. The paths were changed to forward slashes
    by hand, and the task that writes the file left out of the next build.
  - ninja could not make a directory past 260 characters under `android/app/.cxx`. A Gradle init
    script put the build tree at a short path (`externalNativeBuild.cmake.buildStagingDirectory`).
- **Both apps were built for `armeabi-v7a`,** the phone's one ABI.
