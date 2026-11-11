# HIL, swift: link.data_rate, link.reconnect_loop, link.start_on_connected, smoke.quick, stream.in_stream, stream.rest

- **When:** 2026-11-06
- **Commit:** `755d4c8f11c41fc727e1fc10e4d8131ab4458a17`
- **Where:** macmini-m4, macOS Version 26.6.2 (Build 25G83)
- **Toolchains:** the library 0.1.0 (ABI 19); Swift 6.3.3 (Xcode 26.6), Rust 1.99.0
- **Units:** Shimmer3R-2F31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.025, 256 Hz, packet size 9; Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.009, 256 Hz, packet size 9

**By unit:** Shimmer3-BE69 passed all 6. Shimmer3R-2F31 passed 3 of 6. It failed the three items that
stop a stream or the data-rate test while data flows: the device did not acknowledge STOP_STREAMING,
or did not stop the data-rate test, within 2 s. It lost no samples in any stream. This is the
missed stop ACK that the Mac runs of 2026-11-05 saw on the same unit in Python, Swift, Chrome and
Dart ([run](2026-11-05-macmini-m4-hil-physical.md)), now at `main`. BE69's failed handshake on a
quick reconnect (2026-11-05, [run](2026-11-05-macmini-m4-ble-scan-s3ble.md)) did not happen: all
five cycles of `link.reconnect_loop` passed.

| What | Result |
|---|---|
| `link.data_rate` (swift, BLE) | failed, 2 run(s): Shimmer3R-2F31 ble: the protocol failed: the device did not stop the data-rate test within 2000 ms; Shimmer3-BE69 ble: 25305 bytes in 5000 ms, 4.94 KiB/s: 5061 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (swift, BLE) | failed, 2 run(s): Shimmer3R-2F31 ble: cycle 1 of 5: the protocol failed: no ACK to STOP_STREAMING within 2000 ms; Shimmer3-BE69 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (swift, BLE) | failed, 2 run(s): Shimmer3R-2F31 ble: the protocol failed: no ACK to STOP_STREAMING within 2000 ms; Shimmer3-BE69 ble: started on READY (17 channels, 256.0 Hz known); 2555 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 90 ms, accel 9.90 m/s^2 |
| `smoke.quick` (swift, BLE) | passed, 2 run(s): Shimmer3R-2F31 ble: battery 4.13 V; stream 2: 1250 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 31 ms, accel 9.89 m/s^2; stop returned READY; Shimmer3-BE69 ble: battery 3.83 V; stream 2: 1273 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 92 ms, accel 9.90 m/s^2; stop returned READY |
| `stream.in_stream` (swift, BLE) | passed, 2 run(s): Shimmer3R-2F31 ble: status: sensing, RTC set, streaming, SD card present, USB not plugged in; Shimmer3-BE69 ble: status: sensing, RTC set, streaming, SD card present |
| `stream.rest` (swift, BLE) | passed, 2 run(s): Shimmer3R-2F31 ble: 5089 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 58 ms, accel 9.89 m/s^2; Shimmer3-BE69 ble: 5112 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 89 ms, accel 9.89 m/s^2 |

**Not run:** config.sampling_rate (a write): not asked for; stream.in_stream_overlap: the Swift BLE runner does not have it; Python over BLE: this sitting's shell may not use Bluetooth, and no one was at the Mac to grant it; Dart (lib/hil.dart): its app had no Bluetooth permission and no one was at the Mac to grant it; its report then went to //hil, fixed alongside this record; Classic: not on macOS

## Findings

- `link.data_rate` (swift): Shimmer3R-2F31 ble: the protocol failed: the device did not stop the data-rate test within 2000 ms; Shimmer3-BE69 ble: 25305 bytes in 5000 ms, 4.94 KiB/s: 5061 packets, 0 missing, 0 bytes dropped
- `link.reconnect_loop` (swift): Shimmer3R-2F31 ble: cycle 1 of 5: the protocol failed: no ACK to STOP_STREAMING within 2000 ms; Shimmer3-BE69 ble: 5 cycles connected, streamed 5 s and closed
- `link.start_on_connected` (swift): Shimmer3R-2F31 ble: the protocol failed: no ACK to STOP_STREAMING within 2000 ms; Shimmer3-BE69 ble: started on READY (17 channels, 256.0 Hz known); 2555 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 90 ms, accel 9.90 m/s^2
