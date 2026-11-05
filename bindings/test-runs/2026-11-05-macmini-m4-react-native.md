# React Native: the iOS Simulator, and a Mac over BLE

- **When:** 2026-11-05
- **Commit:** `5a8de3e` (main), with #80's content. The BLE runs were from its working tree just before it was committed.
- **Where:** a Mac mini (Apple M4), macOS 26.6.2, Xcode 26.6 (iOS 26.5 SDK). The iPhone 17 Pro Simulator ran iOS 26.5.
- **Toolchains:** React Native 0.88.1 (Hermes), react-native-ble-plx 3.5.1, CocoaPods 1.17.0, Node 26.13.0
- **Units:**
  - On BLE: which units were used was not written down at the time. The two on the desk that day were `Shimmer3R-2F31` (LogAndStream v1.01.025, set to 256 Hz, per [the Swift check](2026-11-05-macmini-m4-swift-capture.md)) and a Shimmer3, `Shimmer3-BE69`, which the Swift check could not find over BLE. So the stream here was most likely 2F31's alone.
  - The recorded sensor, on Bluetooth and on USB.

## The test mode, on the iOS Simulator

`npm run replay:ios`, from `bindings/typescript/react-native/example`, built for Release:

- **305 of 305 passed.** That covers every conformance trace, all 6 Verisense vector files, the shared tests, the native module's checks, and Shimmer Capture's check.
- **The Capture check is 60 steps:**
  - over Bluetooth, against the recorded sensor;
  - over USB, against the recorded sensor on USB;
  - two devices at once.
- **All 232 core functions were called** (C ABI 17).

## On a Mac, as "Designed for iPad", over BLE

The example app ran from Xcode, with the destination **My Mac (Designed for iPad)**, as a Debug build over Metro.

| What | Result |
|---|---|
| The scan, before the fix | failed: "BluetoothLE is in unknown state". The manager was still Unknown, and `scanForShimmers` now waits for PoweredOn (#80) |
| The scan, after the fix | found a unit; which ones it listed was not written down |
| Connect, and stream | streamed one unit |
| The delay over a long stream, before the fix | grew. The screen redrew once a sample (#80) |
| The delay over a long stream, after the fix | stayed flat |

The sampling rate was not written down. If the unit was 2F31, it was set to 256 Hz.

**Not tried on the units:**
- the plot at 512 Hz or more, and two units streaming together;
- the data-rate test;
- Configure, Calibration, the names, the SD card, the factory test and the module's update;
- a lost link, and a Release build.

## Launching it outside Xcode

- **A development-signed iOS app opened from the shell is stopped by macOS:** "Security policy would not allow process". This happened even wrapped as macOS wraps iOS apps.
- **Run it from Xcode.**
- **The iOS Simulator has no Bluetooth.** There, the scan says BluetoothLE is unsupported.
