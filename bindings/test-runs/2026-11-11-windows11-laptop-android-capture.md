# The Android Capture app brought up to CAPTURE.md: its tests and the check against the recorded sensor, no hardware

- **When:** 2026-11-11
- **Commit:** the Android Capture branch, from `a8e960b` (on main at `2b0c105`); this record and the docs are the commit after it
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200; a Redmi Note 10 (Android 11) attached over USB
- **Toolchains:**
  - Java 17 (Amazon Corretto 17.0.21), Gradle 8.14.3, the Android Gradle plugin 8.10.1, NDK 30.0.16248370
  - Rust 1.99.0 (MSVC) and cargo-ndk, for the library: each Android ABI, and a Windows release build for the JVM's tests
- **Units:** none. Everything here ran against the recorded sensor (`CAPTURE.md`) and the conformance traces.

| What | Result |
|---|---|
| The app's unit tests: `./gradlew :capture:testDebugUnitTest` in `bindings/android` | 70 run, 0 failed, 7 skipped (the JVM's check and `DeviceJvmTest`, which need `-PnativeDir`) |
| The same with the library built for Windows: `-PnativeDir=<its release folder>` | 70 run, 0 failed, 0 skipped. `CaptureCheckJvmTest`, the check of `CAPTURE.md`'s "Checked with no hardware" through the app's `Device` against the recorded sensor: every step ok, 38 of 38 |
| The APK and the instrumented tests' APK: `:capture:assembleDebug :capture:assembleDebugAndroidTest` | built |
| The Java binding, for `LogAndStreamSession.query`, which the app needs: `./gradlew test -PnativeDir=<the same folder>` in `bindings/java` | 360 run, 0 failed |

Each new test was seen to fail once with its code broken, then pass with it restored: the recorded
sensor answering every repeat as the first (its in-turn test), the missing samples' rounding, the
drift's slope, the CSV's line ending and where JavaScript stops writing a number plainly, the ExG
registers not written first, the SD card's empty folders left undeleted, the calibration's
alignment one place off, the module's writes all failing, the red LED's result missed (the check),
and `query` from the protocol thread waiting on itself.

**Not run:**

| What | Why |
|---|---|
| Anything on the phone: the app, `CaptureCheckTest` (the check as an instrumented test) and a look at the screens | the phone refused every install, `INSTALL_FAILED_USER_RESTRICTED: Install canceled by user`: MIUI's install over USB is off, and turning it on is the phone's owner's to do |
| The Android library's instrumented trace replays | not changed here, and the phone takes no install |
| The app over BLE, and its module update on a unit | no unit is used from here; the update is never run on a unit from the check |

## Findings

1. The phone needs MIUI's "Install via USB" turned on (Developer options) before the app or its
   tests can be installed; once it is, `CaptureCheckTest` is the run to make there.
