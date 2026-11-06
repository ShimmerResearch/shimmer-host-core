# Shimmer Capture on React Native

The React Native package's example app is Shimmer Capture (`bindings/CAPTURE.md`), on the package
alone. It connects Shimmers found over BLE (`BlePlxLink`, `scanForShimmers`), several at once, or the
recorded sensor, which answers from the conformance traces, over Bluetooth or over USB. What it
computes and writes is the TypeScript binding's own (`@shimmerresearch/logandstream/capture`), as the
web's Capture page's is. Its logic is laid out as the Flutter app's (`bindings/dart/capture/lib/kit`),
so that the two compare.

**What it does,** as `CAPTURE.md` says:
- **Several devices at once,** a row each in the device table, with every figure `CAPTURE.md` names (Rate Hz, Rx /s, Samples, Missing, Reception, PRR, Delay ms, Last sample, Battery, Link lost, Errors, Data rate, Hardware / firmware). A device already connected is only chosen. Start all, Stop all, Disconnect all and Remove ended.
- **The chosen device:** its battery (volts, percent, the charger), its status's nine flags, the red LED, the MAC address, the Bluetooth module's version, its clock against this host's, its last factory test, and the clock drift.
- **The commands:** start and stop; record to CSV; read battery and status; the sampling rate; the data-rate test (5, 10 or 30 s, with the steady rate from 1 s in); the factory test's four suites, its report with PASS, FAIL and WARNING picked out, copied or saved; read and set the clock; the clock drift (every 1, 10, 30 or 60 s, a new fit when this host's clock steps, saved as CSV); the red LED; the Bluetooth module; start and stop SD logging; the SD configuration file.
- **The plot:** the chosen device's channels in `CAPTURE.md`'s panels, over 5, 10 or 30 s, calibrated or raw, and Clear. Then the Reception chart: a point a second for each device, for up to ten minutes (the samples received, the reception and the worst delay).
- **Configure:** every sensor and setting the library lists, under the Java driver's labels made plain, with what each change also changed, the configuration's problems and the bytes it changes. Write writes the ExG registers first if they changed, then the configuration. Revert takes it afresh.
- **Calibration:** each inertial sensor at each range (the range in use marked, and chosen first), the device's own or the defaults, edited and written. Put the defaults in, and Revert.
- **The SD card:** a Shimmer3R's card over Bluetooth, its folders, the files ticked downloaded (the Consensys backup layout unless turned off), with progress, Abort and Resume. Each file is verified, and the verified files are deleted from the card, with their empty folders, after a confirmation.
- **The names:** read, each name previewed as the device will make it or why it would not take it, written and read back, the stock names restored, and the reboot on disconnect armed.
- **The Bluetooth module's update:** an image you choose (nothing is bundled), after a confirmation, with progress and Cancel.
- **USB, the recorded sensor only:** the dock protocol's commands (the battery, the clock, the configuration, the names, the factory test, the Bluetooth module). What the dock protocol cannot do is greyed out, saying why.
- **The files:** the recording is written as it records, a few times a second, and closed when it stops, when the stream stops and when the link drops. The files go in `Shimmer Capture/`: on iOS in the app's Documents, which the Files app shows; on Android in the app's folder on external storage. Each can be shared from where it is made.
- **The event log:** filtered to errors, or to warnings and errors. It can be saved or copied, and Copy summary puts the devices' figures, the platform and the library's version on the clipboard.

**What it does not do, of `CAPTURE.md`:**
- **Bluetooth Classic:** iOS has none, and Android's needs a native module of its own (`../../REACT_NATIVE.md`, the open questions).
- **USB to a real device:** React Native has no serial port. iOS has none for a Shimmer, and Android needs a USB serial driver, as the Android app does.
- **A multi-slot dock (Base6, Base15):** the base view is to come. The binding has `SmartDockProtocol` (C ABI 18), and the test mode replays the smart dock traces.
- **Link options:** the connection priority and the PHY on Android. The Link figure shows the transport and the MTU.

**The test mode** opens as `logandstream://test`. It runs on the native core what the TypeScript binding's Node tests run on the WebAssembly one: every conformance trace and Verisense vector file, and the shared tests. Then it runs the native module's checks. Then it runs this app's check (`src/capture/check.ts`) through the same model and devices the screen drives, as `CAPTURE.md` asks:
- **Over Bluetooth:** connect and handshake, battery and status, a device already connected only chosen, and a stream recorded to CSV and checked (its names, units and rows). Then the plot's ring and the Reception chart, the sampling rate, the configuration edited and written, and a calibration written. Then SD logging and the SD configuration file, the names (read, the Acme names previewed and written, the reboot armed, the stock restored), and the SD card (down to a session, both files downloaded under `<stamp>/<MAC>/` and verified, then deleted with their folders). Then the data-rate test, the factory test's chips suite and its report saved, the Bluetooth module and the MAC, the clock read and set, the red LED twice, and the clock drift over 3 samples, saved. Last, the module's update with a 1300-byte image (the session ends as the module restarts), and connect again.
- **Over USB:** connect (the MAC, the rate from the configuration), and what the dock protocol cannot do greyed out, saying why. Then the battery, the clock read and set, the Bluetooth module, the configuration written, the names read, written and restored, the chips suite and its report, and the clock drift.
- **Two devices at once:** the recorded sensor over Bluetooth beside the one on USB, with Start all, Stop all, Disconnect all and Remove ended.

The test mode shows the result and logs it a line at a time, each starting `SHIMMER-REPLAY` (each Capture step by name). `scripts/replay-android.sh` and `replay-ios.sh` read those lines.

**Running it on a Mac:** there is no macOS target. On Apple silicon, the iOS app runs as "Designed for iPad", with the Mac's Bluetooth: choose **My Mac (Designed for iPad)** as Xcode's destination, with a signing team. The iOS Simulator has no Bluetooth, so the scan there says BluetoothLE is unsupported.

How to build and run it: `../README.md`.
