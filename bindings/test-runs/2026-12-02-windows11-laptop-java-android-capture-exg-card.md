# The Java (Swing) and Android Shimmer Capture apps: the ExG card, the held rows, the rate rows and the calibration warning

- **When:** 2026-12-02
- **Commit:** the commit that records this run, on main at `a5fc8bd1` (the TypeScript app's ExG card,
  #198)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** JDK 17.0.21 for the Java binding and the Swing app (Gradle 9.9.3, from the
  wrapper); JDK 21.0.4 for the Android build (the Android Gradle plugin 9.5.3, compile SDK 35, NDK
  30.0.16248370); Rust 1.99.0 with cargo-ndk 4.1.2 for the Android libraries; the MSVC build tools
  for the Windows library
- **The library:** a release build for Windows (C ABI 36) from the same library sources as this
  commit (no change to `src/`, `include/` or `Cargo.toml` between them), given to both builds by
  `-PnativeDir`
- **Units:** none: the recorded sensor, and configurations of bytes.

## What changed

Both apps, over the Java binding, now do what bindings/CAPTURE.md's "The ExG card" asks, as the
TypeScript app does:

- **The ExG card** on an ExG board (`getExgModes()` not empty), in place of the ExG sensors' check
  boxes: Off and each mode as radio buttons (three unipolar inputs and custom only while held), "The
  chips hold: ..." with any ExG mode the library holds and why, the gain and resolution up front, and
  under Advanced (a toggle button in Swing, a header that expands on Android) the rest of the
  `exg_*` settings and the two chips' register banks (configuration bytes 10-19 and 20-29) as
  editable hex. A bank edit takes the configuration again from its own bytes with the bank in, for
  the device's identity (`new Configuration(bytes, hardware, firmware, board)`), the event channel
  and audio said again where the device has them; a bank that is not 10 bytes of hex is refused,
  saying so, and changes nothing. The settings list leaves the `exg_*` settings to the card.
- **The held rows:** the sensors of CAPTURE.md's table the board does not carry, greyed with
  `sensorUnavailable`'s reason (the ExG ones left to the card where it shows); the settings the
  library holds back with `settingGate`'s why (button mode, what else starts logging, TTL input,
  audio recording, sound level, the TCXO); and `getRateRows()`, each enabled sensor's rate against the
  sampling rate.
- **The calibration warning** (`getCalibrationWarnings()`, over Bluetooth and, in the Swing app, over
  the dock): shown in the calibration view while there is one, and logged once a connection.

The logic is in two plain classes, `ExgCard` and `FormRows`, the same file in each app, with no
Swing or Android views, so that it is tested on the JVM.

## The tests

| Suite | Command | Result |
|---|---|---|
| Java binding, the jar, the Swing app's tests | `bindings\java\gradlew.bat -p bindings\java test checkJar captureTest -PnativeDir=<the library's folder>` | `test` 517 of 517 (19 classes); `checkJar` loads ABI 36 from the jar; `captureTest` 66 of 66 (12 classes), 5 of them new in `ExgCardTest` |
| Android: the Capture app's JVM tests, the AAR, the APKs | `bindings\android\gradlew.bat -p bindings\android :capture:testDebugUnitTest assembleRelease :capture:assembleDebug -PnativeDir=<the library's folder>` | 104 of 104 (15 classes), none skipped, 5 of them new in `ExgCardTest`; the release AAR, `capture-release-unsigned.apk` and `capture-debug.apk` built |

The Swing app's `ExgCardTest` takes the recorded sensor's configuration, connected through the app's
own `Device`, as a Shimmer3R's with an SR47 board (47, revision 8, special 1), as the TypeScript
app's check does. The Android app's takes a 384-byte configuration as a Shimmer3R's (LogAndStream
1.1.16) with an SR47 board, and with a GSR+ board (SR48). Both check:

- on a board without ExG: no card, ECG held with the boards that carry it named, the TCXO held with
  why and no held setting also listed, and each rate row's words;
- on the SR47: the modes Off, ECG, EMG, Test signal, Respiration (the sensors `ecg`, `emg`,
  `exg_test`, `exg_respiration`), Off chosen; the gain and resolution up front and `exg_rate`,
  `exg_reference_electrode` and `exg_respiration_detect_freq` under Advanced; ECG, then EMG, one at a
  time; the test signal's banks with 0x15 at bytes 3 and 4 of each and the gain "1"; chip 1's bytes 3
  and 4 edited to 05 giving gain "6", chip 2's bank unchanged; banks that are not 10 bytes of hex
  refused with the same message and the bytes unchanged; Off turning every ExG sensor off;
- the banks' hex, and hex typed with 0x and other separators; the rates' figures.

The Swing app's also checks that three unipolar inputs and custom are offered only while held; the
Android app's that a bank edit is refused before the device's identity is read.

## Not run here, and why

| What | Why |
|---|---|
| The Swing window, and the app on a phone or emulator | The card's controls were not clicked: the logic under them is what the tests check |
| A real ExG board | None here; the card has only been exercised on configurations taken as an SR47's |
| The Android instrumented tests | No phone or emulator in this run |
| The other bindings and apps | Nothing they build changed |
