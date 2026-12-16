# HIL, Python, Swift and Flutter over BLE on Shimmer3-BE69, docked, from a Mac

- **When:** 2026-12-16
- **Commit:** `87d5ddc2176a69cb70f5c44c17dd4950157a7d8f`
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** the library 0.1.0 (ABI 43); Python 3.13.14 and bleak, run from Terminal.app; Swift 6.3.3 (Xcode 26.6), ShimmerHIL.app; Flutter 3.47.9, a debug build of lib/hil.dart opened with open; Rust 1.99.0
- **Units:** Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23, MAC D8478F04BE69; in its dock throughout (the status read docked), charging. The three runners name it `s3-be69` (Python's rig), `Shimmer3-BE69` (Swift) and `S3BLE-BE69` (Flutter)

| What | Result |
|---|---|
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3-be69 ble: 32183 bytes in 5001 ms, 6.28 KiB/s: 6436 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (python, BLE) | passed, 1 run(s): s3-be69 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (python, BLE) | passed, 1 run(s): s3-be69 ble: started on READY (31 channels, 51.2 Hz known); first sample 392 ms after; 506 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 149 ms, accel 9.88 m/s^2 |
| `sd.abort` (python, BLE) | not covered, 1 run(s): s3-be69 ble: the card cannot be read: SD listing of data: not sent; a Shimmer3 has no SD file transfer: its firmware ignores the commands. The item needs a Shimmer3R, undocked, neither logging nor sensing |
| `smoke.quick` (python, BLE) | passed, 1 run(s): s3-be69 ble: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 3.61 V; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 3.61 V; stream 1: 250 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 150 ms, accel 9.88 m/s^2; stop returned READY; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 3.61 V; stream 2: 250 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 151 ms, accel 9.88 m/s^2; stop returned READY |
| `stream.in_stream` (python, BLE) | passed, 1 run(s): s3-be69 ble: 509 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 150 ms, accel 9.88 m/s^2; battery 3.58 V, 0 %; status: docked, sensing, RTC set, streaming, SD card present |
| `stream.in_stream_overlap` (python, BLE) | passed, 1 run(s): s3-be69 ble: 3 rounds of battery and status asked together; 1019 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 154 ms, accel 9.88 m/s^2 |
| `stream.rest` (python, BLE) | passed, 1 run(s): s3-be69 ble: 1019 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 150 ms, accel 9.88 m/s^2 |
| `link.data_rate` (swift, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 24804 bytes in 5002 ms, 4.84 KiB/s: 4960 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (swift, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (swift, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: started on READY (31 channels, 51.2 Hz known); 505 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 150 ms, accel 9.88 m/s^2 |
| `smoke.quick` (swift, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: battery 3.71 V; stream 2: 248 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 149 ms, accel 9.88 m/s^2; stop returned READY |
| `stream.in_stream` (swift, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: status: docked, sensing, RTC set, streaming, SD card present |
| `stream.rest` (swift, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 1017 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 178 ms, accel 9.88 m/s^2 |
| `smoke.quick` (dart, BLE) | passed, 1 run(s): S3BLE-BE69 ble: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 3.76 V; stream 1: 246 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 148 ms, accel 9.88 m/s^2; stream 2: 240 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 150 ms, accel 9.88 m/s^2 |
| `link.reconnect_loop` (dart, BLE) | passed, 1 run(s): S3BLE-BE69 ble: cycle 1: 240 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 150 ms, accel 9.88 m/s^2; cycle 2: 246 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 149 ms, accel 9.88 m/s^2; cycle 3: 240 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 150 ms, accel 9.88 m/s^2; cycle 4: 246 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 151 ms, accel 9.88 m/s^2; cycle 5: 246 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 150 ms, accel 9.88 m/s^2 |

```
python -m pytest hil --rig <rig naming s3-be69, ble> --unit s3-be69 --transport ble -v   # from Terminal.app
hil/swift-ble/run.sh Shimmer3-BE69                       # after bindings/swift/build-xcframework.sh
cd bindings/dart/capture && flutter build macos --debug -t lib/hil.dart --dart-define=HIL_UNIT=BE69
open -W --stdout <log> "build/macos/Build/Products/Debug/Shimmer Capture.app"
```

**Not run:** not covered: `sd.abort` (python) (the reasons are in the table); React Native: its HIL needs Xcode to launch the app, not run this sitting; A Shimmer3R: this sitting was for the Shimmer3 cells

## Findings

Nothing failed.

## Notes

- **The first runs of these three on a Shimmer3 since 2026-12-10.** Their macOS BLE cells had
  passed on a Shimmer3R only, at C ABI 40 to 43; a Shimmer3 was flat or not advertising then.
- **BE69 was docked, and lost nothing:** every stream had 0 missing at 51.2 Hz, the longest silence
  about 150 ms. On 2026-12-15 the web page lost 40 to 60 % of BE69's samples while it was docked
  ([2026-12-15-macmini-m4-hil-web.md](2026-12-15-macmini-m4-hil-web.md)); the web page's own run on
  the docked unit today is [2026-12-16-macmini-m4-hil-web-be69-docked.md](2026-12-16-macmini-m4-hil-web-be69-docked.md).
- **Its battery:** 3.50 V, 0 %, charger status charging (0x80) at the first connection, rising to
  3.76 V as the runs went on. On 2026-12-15, while docked, it read "charger suspended".
