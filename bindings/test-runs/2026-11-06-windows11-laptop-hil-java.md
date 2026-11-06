# HIL, java: classic.idle_start, config.sampling_rate, link.data_rate, link.reconnect_loop, link.start_on_connected, smoke.quick, soak.config_sessions, stream.in_stream, stream.in_stream_overlap, stream.rest, stream.rollover

- **When:** 2026-11-06
- **Commit:** `c15009361caf0c5d4455a3abf69f521aec7e29f0`
- **Where:** windows11-laptop, Windows 11 10.0
- **Toolchains:** the library 0.1.0 (ABI 19)
- **Units:** Shimmer3R-2F31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.025, 256 Hz, packet size 9; Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.009, 256 Hz, packet size 9

| What | Result |
|---|---|
| `classic.idle_start` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: START_STREAMING after 40 s idle took 17 ms |
| `config.sampling_rate` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: opt-in: it writes the unit's configuration; run with --write |
| `link.data_rate` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: not yet in the Java Classic runner; the Python HIL covers it |
| `link.reconnect_loop` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: not yet in the Java Classic runner; the Python HIL covers it |
| `smoke.quick` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.025, 256 Hz, packet size 9; battery 3.94 V; stream 1: 1242 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 51 ms, accel 9.89 m/s^2; stop returned READY; Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.025, 256 Hz, packet size 9; battery 3.94 V; stream 2: 1242 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 50 ms, accel 9.89 m/s^2; stop returned READY |
| `soak.config_sessions` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: not yet in the Java Classic runner; the Python HIL covers it |
| `stream.in_stream` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: 2523 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 51 ms, accel 9.89 m/s^2; battery 3.93 V, 77 %; status: sensing, RTC set, streaming, SD card present, USB not plugged in |
| `stream.in_stream_overlap` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: not yet in the Java Classic runner; the Python HIL covers it |
| `stream.rest` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3R-2F31 classic: 5090 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 53 ms, accel 9.89 m/s^2 |
| `stream.rollover` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3R-2F31 classic: opt-in: a ten-minute stream; run with --long |
| `classic.idle_start` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3-BE69 classic: START_STREAMING after 40 s idle took 27 ms |
| `config.sampling_rate` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3-BE69 classic: opt-in: it writes the unit's configuration; run with --write |
| `link.data_rate` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3-BE69 classic: not yet in the Java Classic runner; the Python HIL covers it |
| `link.reconnect_loop` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3-BE69 classic: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3-BE69 classic: not yet in the Java Classic runner; the Python HIL covers it |
| `smoke.quick` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3-BE69 classic: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.009, 256 Hz, packet size 9; battery 3.93 V; stream 1: 1270 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 250 ms, accel 9.91 m/s^2; stop returned READY; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.009, 256 Hz, packet size 9; battery 3.93 V; stream 2: 1269 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 250 ms, accel 9.91 m/s^2; stop returned READY |
| `soak.config_sessions` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3-BE69 classic: not yet in the Java Classic runner; the Python HIL covers it |
| `stream.in_stream` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3-BE69 classic: 2550 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 255 ms, accel 9.90 m/s^2; battery 3.93 V, 76 %; status: sensing, RTC set, streaming, SD card present |
| `stream.in_stream_overlap` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3-BE69 classic: not yet in the Java Classic runner; the Python HIL covers it |
| `stream.rest` (java, Bluetooth Classic) | passed, 1 run(s): Shimmer3-BE69 classic: 5111 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 254 ms, accel 9.91 m/s^2 |
| `stream.rollover` (java, Bluetooth Classic) | not covered, 1 run(s): Shimmer3-BE69 classic: opt-in: a ten-minute stream; run with --long |

**Not run:** not covered: `config.sampling_rate` (java), `link.data_rate` (java), `link.start_on_connected` (java), `soak.config_sessions` (java), `stream.in_stream_overlap` (java), `stream.rollover` (java), `config.sampling_rate` (java), `link.data_rate` (java), `link.start_on_connected` (java), `soak.config_sessions` (java), `stream.in_stream_overlap` (java), `stream.rollover` (java) (the reasons are in the table)

## Findings

Nothing failed.
