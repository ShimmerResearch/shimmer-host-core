# HIL, Swift and Dart after the restructure: a Shimmer3 and a Shimmer3R over BLE and USB, from a Mac

- **When:** 2026-12-16
- **Commit:** `e9eb4f6c4699b56c4c43ffe4a954e81ff3f0e0a7` (main, with the product-family restructure, #279), the checkout clean
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** the library 0.1.0 (ABI 44); Apple Swift 6.3.3 (Xcode 26.6); Flutter 3.47.9, Dart 3.13.7; Rust 1.99.0
- **Units:**
  - Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, MAC D8478F04BE69, in a
    Shimmer3 basic dock on the Mac's USB, charging. Over BLE it advertises as S3BLE-BE69; over USB,
    the dock's second port
  - Shimmer3R-EB67: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, MAC E7E04EC1EB67, on
    the Mac's USB-C

## Without hardware

| What | Result |
|---|---|
| `swift test` in `bindings/swift` | passed: 93 tests in 18 suites, 413 trace cases (412 traces), 0 failures |
| `dart test` in `bindings/dart` | passed: 551 |
| `flutter test` in `bindings/dart/capture` | passed: 27 |
| `flutter analyze` in `bindings/dart/capture` | no issues |

## With the units

| What | Result |
|---|---|
| `link.data_rate` (swift, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 35009 bytes in 5002 ms, 6.83 KiB/s: 7001 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (swift, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (swift, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: started on READY (31 channels, 51.2 Hz known); 505 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 149 ms, accel 9.88 m/s^2 |
| `smoke.quick` (swift, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: battery 4.16 V; stream 2: 248 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 149 ms, accel 9.88 m/s^2; stop returned READY |
| `stream.in_stream` (swift, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: status: docked, sensing, RTC set, streaming, SD card present |
| `stream.rest` (swift, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 1016 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 177 ms, accel 9.88 m/s^2 |
| `link.data_rate` (swift, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: 157837 bytes in 5001 ms, 30.82 KiB/s: 31567 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (swift, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (swift, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: started on READY (31 channels, 51.2 Hz known); 501 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 32 ms, accel 9.63 m/s^2 |
| `smoke.quick` (swift, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: battery 4.08 V; stream 2: 244 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 61 ms, accel 9.63 m/s^2; stop returned READY |
| `stream.in_stream` (swift, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: status: sensing, RTC set, streaming, SD card present, USB plugged in |
| `stream.rest` (swift, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: 1012 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 42 ms, accel 9.63 m/s^2 |
| `usb.reads` (swift, USB) | passed, 1 run(s): /dev/cu.usbserial-<serial>1 (BE69 in its dock) usb: battery, clock, Bluetooth module and configuration read |
| `usb.reads` (swift, USB) | passed, 1 run(s): /dev/cu.usbmodem2068326031432 (EB67) usb: battery, clock, Bluetooth module and configuration read |
| `smoke.quick` (dart, BLE) | passed, 1 run(s): S3BLE-BE69 ble: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 4.17 V; stream 1: 246 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 147 ms, accel 9.88 m/s^2; stream 2: 246 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 150 ms, accel 9.88 m/s^2 |
| `link.reconnect_loop` (dart, BLE) | passed, 1 run(s): S3BLE-BE69 ble: cycle 1: 246 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 148 ms, accel 9.88 m/s^2; cycle 2: 246 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 147 ms, accel 9.88 m/s^2; cycle 3: 246 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 149 ms, accel 9.88 m/s^2; cycle 4: 246 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 150 ms, accel 9.88 m/s^2; cycle 5: 240 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 150 ms, accel 9.88 m/s^2 |
| `smoke.quick` (dart, BLE) | passed, 1 run(s): Shimmer3R-EB67-BLE ble: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.12 V; stream 1: 243 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 42 ms, accel 9.63 m/s^2; stream 2: 242 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 33 ms, accel 9.63 m/s^2 |
| `link.reconnect_loop` (dart, BLE) | passed, 1 run(s): Shimmer3R-EB67-BLE ble: cycle 1: 243 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 33 ms, accel 9.63 m/s^2; cycle 2: 242 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 33 ms, accel 9.63 m/s^2; cycle 3: 243 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 32 ms, accel 9.63 m/s^2; cycle 4: 243 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 33 ms, accel 9.63 m/s^2; cycle 5: 243 samples, 0 missing (0.00 %), 51.200 Hz measured, longest silence 36 ms, accel 9.63 m/s^2 |

```
cargo build --release
bindings/swift/build-xcframework.sh
cd bindings/swift && swift test
cd bindings/dart && dart test
cd bindings/dart/capture && flutter test && flutter analyze
hil/swift-ble/run.sh Shimmer3-BE69
hil/swift-ble/run.sh Shimmer3R-EB67
swift run -c release --package-path hil/swift-usb SwiftUsbHIL /dev/cu.usbserial-<serial>1
swift run -c release --package-path hil/swift-usb SwiftUsbHIL /dev/cu.usbmodem2068326031432
cd bindings/dart/capture && flutter build macos --debug -t lib/hil.dart --dart-define=HIL_UNIT=BE69
open -W "build/macos/Build/Products/Debug/Shimmer Capture.app"    # then the same with HIL_UNIT=EB67
```

**Not run:**

- **`usb.config_write` (Swift):** it is opt-in (`--write`), and no configuration write was asked
  for.
- **Swift Classic (`hil/swift-classic`):** Bluetooth Classic on macOS opens the port but doesn't
  connect to a Shimmer, so Classic is tested on Windows.
- **Swift and Flutter Capture apps against a unit, iOS, and a device:** this run covers the
  bindings' HIL runners on macOS only.

## Findings

Nothing failed.

## Notes

- **Why this run:** the restructure (#279, DEV-1737) moved every binding's types into a package
  or module per product family and renamed every C name (C ABI 44). CI compiles Swift and Dart,
  but only a run against units shows the bindings still drive them end to end. This is the
  first run of each at ABI 44.
- **Every stream:** 0 missing, at 51.200 Hz measured against 51.2 Hz set, on both units, in both
  bindings. BE69 streamed docked and charging; its last loss while docked (open issue 3 on
  DEV-1134) was with its charger suspended.
- **One suite per unit at a time:** the six runs went one after another, each unit with one host.
