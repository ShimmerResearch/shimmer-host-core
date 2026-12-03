# The Java (Swing) and Android Shimmer Capture apps: reconnecting automatically, Read from device, and the configuration image

- **When:** 2026-12-02
- **Commit:** the commit that records this run, on main at `0586887f` (clippy clean, and every
  binding run on main, #207). The Java commands ran on the Swing app's sources as this commit has
  them, before the Android app's changes were made; the Android command ran on this commit's
  sources but this file
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200, shared with three other builds at the
  time
- **Toolchains:** JDK 17.0.21 for the Java binding and the Swing app (Gradle 9.9.3, from the
  wrapper); JDK 21.0.4 for the Android build (the Android Gradle plugin 9.5.3, compile SDK 35, NDK
  30.0.16248370); Rust 1.99.0 with cargo-ndk for the Android libraries, which the Android build
  made on its first run
- **The library:** a release build for Windows (C ABI 36) from the same library sources as this
  commit (no change to `src/`, `include/` or `Cargo.toml`), given to both builds by `-PnativeDir`
- **Units:** none: the recorded sensor, a clock the tests move, and configurations of bytes.

## What changed

Both apps, over the Java binding, now do three things bindings/CAPTURE.md asks for. Neither the
Java binding (`bindings/java/src/main`) nor the Android library (`bindings/android/src`) changed.

- **Reconnecting automatically** ("Reconnecting automatically"). A Bluetooth link that drops
  without Disconnect is connected again, and what was running put back. The binding's `Reconnector`
  (C ABI 33) times the tries; a try is the app's own connect on the serial port (Swing) or the
  `BluetoothDevice` (Android) it kept, or on the recorded sensor; a try released has its device
  disconnected or its link closed. A banner with Cancel, Disconnect reading Cancel for the whole
  reconnect, and the setting, on unless turned off and remembered. Once back, the status is read
  and `Reconnector.planStreamResume` says what to start; a recording that was open goes on in a new
  file. A USB link (Swing) and a connection the Bluetooth module's update has run on (Android) are
  not reconnected.
- **Read from device.** The configuration read again (`readConfiguration`, C ABI 34; over USB in
  the Swing app, the dock's own read), the app's copy and the edit replaced, the bytes that differ
  said; asked first where there are unsaved edits.
- **The configuration image.** Save .bin, Load .bin (a file of another length refused; loaded in
  place of the edit, written only by Write, which asks), and after a complete write the read-back
  compared with what was written apart from `getConfigRewrittenRanges`.

The rules are in two plain classes, `AutoReconnect` and `ConfigImage`, the same file in each app,
with no Swing or Android views, tested on the JVM.

On Android the stream and the log are started one after the other where the plan says both
(`startStreaming`, then `startLogging`, which the firmware takes while it streams): the binding's
`LogAndStreamSession` has no `startStreamingAndLogging`, and the binding was not changed for it.
The Swing app, on the protocol itself, sends the one command.

## The tests

| Suite | Command | Result |
|---|---|---|
| Java binding, the jar, the Swing app's tests | `bindings\java\gradlew.bat -p bindings\java test checkJar captureTest -PnativeDir=<the library's folder> --console=plain` | `test` 517 of 517 (19 classes); `checkJar` ran; `captureTest` 100 of 100 (16 classes), 34 of them new: `AutoReconnectTest` 12, `DeviceReconnectTest` 5, `ConfigImageTest` 11, `ConfigImageDeviceTest` 6 |
| Android: the Capture app's JVM tests | `bindings\android\gradlew.bat -p bindings\android :capture:testDebugUnitTest -PnativeDir=<the library's folder> --console=plain` | 137 of 137 (19 classes), none skipped, 33 of them new: `AutoReconnectTest` 12, `DeviceReconnectJvmTest` 5, `ConfigImageTest` 11, `ConfigImageDeviceJvmTest` 5 |

What the new tests check:

- **`AutoReconnectTest`** (both apps), the library's default policy on a clock the test moves: the
  first try 1 s after the drop; failed tries waiting 2, 4, 8, 15 and 15 s, with the banner's words
  for each; Cancel between tries and during one, the cancelled try released and the link it makes
  afterwards closed; a try that overruns 30 s released, and the next made once it has unwound; a
  try that connects after it was given up on closed while the reconnect goes on; giving up at a
  limit of two tries, with the last try's reason; the setting on unless turned off; a cable, the
  module update's own drop, a cancelled reconnect and the setting off not reconnected.
- **`DeviceReconnectTest`, `DeviceReconnectJvmTest`**, each app's `Device` against the recorded
  sensor: its link dropped by the test while it streams and records, the recording saved whole,
  the next two tries refused and the third connected, the stream started again and the recording
  going on in a new file; a drop with nothing running putting nothing back but the status read; a
  stream that was logging getting its log back where the status says it ended (Swing: `0x70`;
  Android: `0x07` then `0x92`); Disconnect and a connect that never finished not taken for drops;
  giving up with no device back.
- **`ConfigImageTest`** (both apps): the rules above, to the word.
- **`ConfigImageDeviceTest`, `ConfigImageDeviceJvmTest`**: the configuration read again from the
  recorded sensor (two bytes, 232 and 233, differ from what the handshake took, and a second read
  finds none); an image saved under its name and loaded in place of the edit, the device unchanged
  until a write; a file of 128 bytes refused; a write's read-back verified. The Swing app's also
  reads again over USB and finds the recorded sensor on USB, which keeps no write, reading back
  differently; the Android app's writes an edit without the firmware's checks and finds two bytes
  reading back differently.

The Swing window was also driven once, never shown, by a scratch class outside the repository,
against the recorded sensor: Connect, Start, Record, the link dropped, the banner and Disconnect's
Cancel seen, the stream and the recording back after one try (3.7 s after the drop), Read from
device and Save .bin clicked, a second drop cancelled, and Connect by hand afterwards. Its
questions (the dialogs) were not opened.

## Not run here, and why

| What | Why |
|---|---|
| The Android app on a phone or an emulator | None here. Its activity, layout, banner, dialogs, file picker and share sheet were compiled, not run; nothing of it has run over BLE |
| The Android instrumented tests, `assembleRelease` and the APKs | No phone or emulator; the unit tests need no APK |
| A real unit, over Bluetooth Classic, BLE or USB | No hardware in this run: a real drop, a try that overruns on a real port, the SD log through a drop and a write's read-back on a unit are unchecked |
| The Swing app's dialogs and file chooser | Not opened by the scratch run |
| The other bindings and apps | Nothing they build changed |
