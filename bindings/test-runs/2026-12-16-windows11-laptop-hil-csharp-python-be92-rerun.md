# HIL, csharp, python: link.data_rate, link.start_on_connected, stream.rest

- **When:** 2026-12-16
- **Commit:** `a9a384661860f2e6b367e127a5dae7edd8548129`
- **Where:** windows11-laptop, Windows-10, Microsoft Windows 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 44); Python 3.10.5, bleak; .NET SDK 10.0.301
- **Units:** s3-be92: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9; D8478F04BE92: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9

| What | Result |
|---|---|
| `link.start_on_connected` (python, BLE) | passed, 1 run(s): s3-be92 ble: started on READY (17 channels, 128 Hz known); first sample 266 ms after; 1270 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 125 ms |
| `stream.rest` (python, BLE) | passed, 1 run(s): s3-be92 ble: 2553 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 141 ms |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): D8478F04BE92 ble: 37364 bytes in 5000 ms, 7.30 KiB/s: 7472 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): D8478F04BE92 ble: 42393 bytes in 5000 ms, 8.28 KiB/s: 8478 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): D8478F04BE92 ble: 47478 bytes in 5000 ms, 9.27 KiB/s: 9495 packets, 0 missing, 0 bytes dropped |

**Not run:** The eight Python items in one run again: the unit's hang at the end of the first run was not reproduced, by this library or the one before it

## Findings

Nothing failed.

The rerun of the two items that failed in the [first run on this unit](2026-12-16-windows11-laptop-hil-csharp-python-be92.md), after a power cycle:

- **`link.start_on_connected` then `stream.rest` (python)**, the pair around the hang: both passed. The same pair passed first with the library before the restructure (C ABI 43, `ff75cc30`), from that checkout's own runner: 1,274 and 2,552 samples, 0 missing.
- **`link.data_rate` (csharp)**, three times, each on a link of its own: 0 missing in each. With the first run that is 1 of 4 with a gap.
