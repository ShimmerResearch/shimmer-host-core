# HIL, dart: link.reconnect_loop, smoke.quick

- **When:** 2026-12-14
- **Commit:** `d4d25d9cb30fe995b7c87801493db4ba5a5d0222`
- **Where:** macmini-m4, macos Version 26.6.2 (Build 25G83)
- **Toolchains:** the library 0.1.0 (ABI 40); Flutter 3.47.9, Dart 3.13.7, Rust 1.99.0, Xcode 26.6; a debug build of lib/hil.dart, launched with open (flutter run's debugger could not attach)
- **Units:** Shimmer3R-EB67-BLE: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23

| What | Result |
|---|---|
| `smoke.quick` (dart, BLE) | passed, 1 run(s): Shimmer3R-EB67-BLE ble: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 3.81 V; stream 1: 243 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 61 ms, accel 9.67 m/s^2; stream 2: 241 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 62 ms, accel 9.66 m/s^2 |
| `link.reconnect_loop` (dart, BLE) | passed, 1 run(s): Shimmer3R-EB67-BLE ble: cycle 1: 243 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 59 ms, accel 9.67 m/s^2; cycle 2: 243 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 60 ms, accel 9.67 m/s^2; cycle 3: 242 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 91 ms, accel 9.67 m/s^2; cycle 4: 243 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 60 ms, accel 9.67 m/s^2; cycle 5: 243 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 33 ms, accel 9.67 m/s^2 |

**Not run:** A Shimmer3: BE69 was flat; A rate above 51.2 Hz: the runner streams at the unit's own rate

## Findings

Nothing failed.
