# HIL, csharp, python: link.data_rate, link.reconnect_loop, link.start_on_connected, sd.abort, smoke.quick, stream.in_stream, stream.in_stream_overlap, stream.rest

- **When:** 2026-12-16
- **Commit:** `a9a384661860f2e6b367e127a5dae7edd8548129`; `e966398e243727b63dd307e35ed5db6736a9b87e`
- **Where:** windows11-laptop, Windows-10, Microsoft Windows 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 44); Python 3.10.5, bleak; .NET SDK 10.0.301
- **Units:** s3-be92: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9; D8478F04BE92: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9

| What | Result |
|---|---|
| `link.start_on_connected` (python, BLE) | passed, 1 run(s): s3-be92 ble: started on READY (17 channels, 128 Hz known); first sample 266 ms after; 1270 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 125 ms |
| `stream.rest` (python, BLE) | passed, 1 run(s): s3-be92 ble: 2553 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 141 ms |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3-be92 ble: 62699 bytes in 5000 ms, 12.25 KiB/s: 12539 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (python, BLE) | passed, 1 run(s): s3-be92 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (python, BLE) | passed, 1 run(s): s3-be92 ble: started on READY (17 channels, 128 Hz known); first sample 282 ms after; 1272 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 125 ms |
| `sd.abort` (python, BLE) | not covered, 1 run(s): s3-be92 ble: the card cannot be read: SD listing of data: not sent; a Shimmer3 has no SD file transfer: its firmware ignores the commands. The item needs a Shimmer3R, undocked, neither logging nor sensing |
| `smoke.quick` (python, BLE) | passed, 1 run(s): s3-be92 ble: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9; battery 3.75 V; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9; battery 3.75 V; stream 1: 634 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 141 ms; stop returned READY; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9; battery 3.75 V; stream 2: 631 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 125 ms; stop returned READY |
| `stream.in_stream` (python, BLE) | passed, 1 run(s): s3-be92 ble: 1276 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 141 ms; battery 3.75 V, 38 %; status: sensing, RTC set, streaming, SD card present |
| `stream.in_stream_overlap` (python, BLE) | passed, 1 run(s): s3-be92 ble: 3 rounds of battery and status asked together; 2564 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 156 ms |
| `stream.rest` (python, BLE) | passed, 1 run(s): s3-be92 ble: 2553 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 141 ms |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): D8478F04BE92 ble: 37364 bytes in 5000 ms, 7.30 KiB/s: 7472 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): D8478F04BE92 ble: 42393 bytes in 5000 ms, 8.28 KiB/s: 8478 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): D8478F04BE92 ble: 47478 bytes in 5000 ms, 9.27 KiB/s: 9495 packets, 0 missing, 0 bytes dropped |

**Not run:** not covered: `sd.abort` (python) (the reasons are in the table); Bluetooth Classic and USB: the unit was not paired or docked on this machine

## Findings

Nothing failed.

The reruns of what failed in the [first run on this unit](2026-12-16-windows11-laptop-hil-csharp-python-be92.md), after a power cycle:

- **`link.start_on_connected` then `stream.rest` (python)**, the pair around the hang: both passed. The same pair passed first with the library before the restructure (C ABI 43, `ff75cc30`), from that checkout's own runner: 1,274 and 2,552 samples, 0 missing.
- **The eight Python items in one run**, as in the first run: 7 passed and `sd.abort` not covered, with no hang. The library before the restructure (C ABI 43, `ff75cc30`) ran the same eight first, from its own runner, with the same result. So the hang was seen once in two runs of this library and not in one of the library before it: not reproduced, and its cause not established.
- **`link.data_rate` (csharp)**, three times, each on a link of its own: 0 missing in each. With the first run that is 1 of 4 with a gap.
