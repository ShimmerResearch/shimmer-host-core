# HIL, java: classic.idle_start, config.sampling_rate, link.data_rate, link.reconnect_loop, link.start_on_connected, smoke.quick, soak.config_sessions, stream.in_stream, stream.in_stream_overlap, stream.rest, stream.rollover

- **When:** 2026-12-14
- **Commit:** `af97b19dc37862e99fc65d3f024c27c6b0f7c03d`
- **Where:** windows11-laptop, Windows 11 10.0
- **Toolchains:** the library 0.1.0 (ABI 40); Amazon Corretto 17.0.21, Gradle 9.9.3 (wrapper); Rust 1.99.0 (rust-toolchain.toml), MSVC 14.51 Build Tools
- **Units:** Shimmer3R-2F31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23

| What | Result |
|---|---|
| `classic.idle_start` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: START_STREAMING after 40 s idle took 75 ms |
| `config.sampling_rate` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: write 51.2 Hz: sampling rate 51.2 Hz: already the device's; nothing written; fresh verify 51.2 Hz: 51.2 Hz; write 256 Hz: sampling rate 256 Hz: 1 configuration chunk(s) written and read back; fresh verify 256 Hz: 256 Hz; write 512 Hz: sampling rate 512 Hz: 1 configuration chunk(s) written and read back; fresh verify 512 Hz: 512 Hz; restore 51.2 Hz: sampling rate 51.2 Hz: 1 configuration chunk(s) written and read back; fresh verify 51.2 Hz |
| `link.data_rate` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: not yet in the Java Classic runner; the Python HIL covers it |
| `link.reconnect_loop` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: not yet in the Java Classic runner; the Python HIL covers it |
| `smoke.quick` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.11 V; stream 1: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 78 ms, accel 9.63 m/s^2; stop returned READY; Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.11 V; stream 2: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 62 ms, accel 9.63 m/s^2; stop returned READY |
| `soak.config_sessions` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: not yet in the Java Classic runner; the Python HIL covers it |
| `stream.in_stream` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: 502 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 78 ms, accel 9.64 m/s^2; battery 4.12 V, 96 %; status: sensing, RTC set, streaming, SD card present, USB not plugged in |
| `stream.in_stream_overlap` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: not yet in the Java Classic runner; the Python HIL covers it |
| `stream.rest` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: 1013 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 63 ms, accel 9.63 m/s^2 |
| `stream.rollover` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: opt-in: a ten-minute stream; run with --long |

**Not run:** not covered: `link.data_rate` (java), `link.start_on_connected` (java), `soak.config_sessions` (java), `stream.in_stream_overlap` (java), `stream.rollover` (java) (the reasons are in the table); stream.rollover (10 minutes): opt-in, not asked for; link.data_rate, link.start_on_connected, stream.in_stream_overlap, soak.config_sessions: not in the Java runner yet; A trial ahead of wave 3 (DEV-1713), not a release gate: this commit is not tagged

## Findings

Nothing failed.
