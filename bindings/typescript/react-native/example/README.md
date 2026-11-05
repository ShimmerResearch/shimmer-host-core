# Shimmer Capture on React Native

The React Native package's example app is Shimmer Capture (`bindings/CAPTURE.md`), on the package
alone: a Shimmer found over BLE (`BlePlxLink`, `scanForShimmers`), or the recorded sensor, which
answers from the conformance traces. What it computes and writes is the TypeScript binding's own
(`@shimmerresearch/logandstream/capture`), as the web's Capture page's is. The screen
(`src/capture/CaptureScreen.tsx`) and the check (`src/capture/check.ts`) drive one controller
(`src/capture/controller.ts`), so the check runs what the buttons do.

**What it does:**
- **One device at a time.** You find it with the scan, or take the recorded sensor.
- **The figures,** as `/capture` computes them for the web's page, and the device's hardware and firmware, battery, MAC address, Bluetooth module, clock, and its last data-rate and factory test.
- **Start and stop.**
- **Record to CSV,** as shimmer-capture-web records. It's held while it records, then shared through the system's share sheet.
- **The commands:** read battery, read status, toggle the red LED, read and set the clock, read the Bluetooth module, the data-rate test, the factory test's chips suite, and the sampling rate.
- **The event log.**

**What it does not do yet, of `CAPTURE.md`:**
- several devices at once;
- the plot;
- the configuration editor, calibration, SD logging and the SD configuration file;
- the SD card view, the names and the module update;
- a USB connection;
- clock drift, and the factory test's other suites;
- writing the recording as it records, to a file of its own;
- the event log's filters and saving, and Copy summary.

**The test mode** opens as `logandstream://test`. It runs on the native core what the TypeScript binding's Node tests run on the WebAssembly one: every conformance trace and Verisense vector file, and the shared tests. Then it runs the native module's checks, and this app's check against the recorded sensor:
- connect and the handshake, then battery and status;
- a stream, recorded to CSV and checked (its names, units and rows);
- the sampling rate, the data-rate test, and the factory test's chips suite;
- the Bluetooth module and the MAC address;
- the clock read and set, the red LED twice;
- disconnect, and connect again.

It shows the result and logs it a line at a time, each starting `SHIMMER-REPLAY`; `scripts/replay-android.sh` and `replay-ios.sh` read those lines.

How to build and run it: `../README.md`. Over BLE it has not yet run against a unit; that's spike S2 on a phone (`../../REACT_NATIVE.md`).
