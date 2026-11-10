# shimmer-logandstream for Android

The Java binding (`../java`, package `com.shimmerresearch.logandstream`) as an Android library
(AAR), with `libshimmer_logandstream.so` built for each Android ABI: `arm64-v8a`, `armeabi-v7a` and
`x86_64`. It compiles the Java binding's own sources, so Android and the desktop share one binding,
and JNA loads the library as on the desktop, through JNA's Android build.

The transport is the app's: Android's own Bluetooth (`BluetoothGatt`, or a library over it) passes
each notification to `LogAndStreamSession.onBytes` and writes what the session asks it to write.

Android 7.0 (API 24) or later: `LogAndStreamSession` uses `java.util.function`.

## Build

Needs the Android SDK (`ANDROID_HOME`, or `sdk.dir` in `local.properties`) with NDK
`30.0.16248370`, JDK 17 or later, and cargo-ndk with the Android Rust targets:

```
cargo install cargo-ndk
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
./gradlew assembleRelease          # build/outputs/aar/shimmer-logandstream-android-release.aar
```

`assembleRelease` runs cargo-ndk itself. The 64-bit libraries are linked for 16 KB pages, as
Google Play requires.

## Test

With an emulator or a device connected (`adb devices`):

```
./gradlew :connectedDebugAndroidTest
```

This replays every conformance trace and Verisense vector file (`../../conformance/traces` and
`../../conformance/verisense`, packaged as the test app's assets) through the binding on the device,
with the library built for its ABI, through the same replays as the desktop's `TraceReplayTest` and
`VerisenseVectorsTest`. The Java binding's Verisense classes (`VerisenseMessages`,
`VerisensePayload`, `VerisenseOperationalConfig`, and for its data `VerisenseDataStream`,
`VerisenseDataFile` and `VerisenseDataBlock`) come with it, as every other class does.

So do C ABI 19's: `SdSession`, which reads a logging session's files (`000`, `001`, ...) one after
another as one recording, `SdSession.chooseFiles` choosing them from the folder's names, and returns
a file refused as an ERROR event rather than throwing, since the session goes on;
`FactoryTestReport.parse`, which reads a FACTORY_TEST_RESULT's report test by test (the report's
fields, each test's number, test, verdict, detail and values, and the failed tests the mask the
firmware meant names); and `LogAndStreamProtocol.startStreamingAndLogging` and
`stopStreamingAndLogging`. `startFactoryTest` reads the device's status first, and does not send the
test to a device that is sensing. The instrumented tests replay the SD session and factory report
traces through the same `TraceReplayTest.replay`.

And C ABI 20's, for a Verisense: `VerisenseSession`, a Verisense on one link (its bootstrap, streaming,
the operational configuration's write with the comms interlock and the Bluetooth-off guard, and the
logged data's transfer), fed and drained as `LogAndStreamProtocol` is, each call returning its writes
(each with or without response) and events, with `VerisenseConnectRetry` deciding whether to try a
connection again; `VerisenseDfu`, the firmware update over the bootloader's USB port or BLE service
and the buttonless entry into it, drained of steps as `If820Update` is, with `VerisenseDfuAttempts`
and `VerisenseMessages.Request.WRITE_DFU_MODE` and `usbDfuRefused` for the way in;
`VerisenseCalibration`, the device's calibration blob, read or seeded, which
`VerisenseDataStream.setCalibration` and `VerisenseDataFile.read(file, calibration)` decode with; and
`FactoryTestReport.parseVerisense`, a Verisense's factory test report in the same shape as a
Shimmer's. The instrumented tests replay the Verisense session and DFU traces and the calibration
and firmware update vectors through the same replays.

And C ABI 21's, shared with the Java binding: `LogAndStreamProtocol.setCrcMode`, `getCrcMode` and
`getCrcFailures` (the link's checksum mode); `updateCalibrationDump` (the calibration dump applied
again); `readConfigurationMemory`, `writeConfigurationMemory`, `readExpansionBoardMemory`,
`writeExpansionBoardMemory` and `getMemoryRead` (memory by address, a `MemoryRead`); `configure` and
`editOlderConfiguration` (a Shimmer3 before LogAndStream v0.5.4, configured by its settings' own
commands); and `DockProtocol.readClockSetTime`, `getClockSetTime`, `writeExpansionBoardId` and
`enterBootloader`, with `DockResult.Request` 8 to 10. The instrumented tests replay their traces with
the rest.

## LogAndStream Capture, the example app

`capture/` is an app over this library: one Shimmer3 or Shimmer3R over Android's own Bluetooth. It
scans, connects (MTU 517, notifications, the connection priority and PHY chosen on screen, which can
change while connected), shows the device and the link (MTU, connection interval, PHY), streams with
a live plot of a chosen channel and the samples missing by device timestamp, and runs the firmware's
data-rate test. The library runs the protocol; the app's `GattLink` only moves bytes between
`BluetoothGatt` and `LogAndStreamSession`. Not here yet, of what `bindings/CAPTURE.md` asks: several
devices at once, recording to CSV, the battery and status reads, the sampling-rate write, the
configuration editor, calibration, SD logging, the recorded sensor, the factory self-test, the
device's clock and its drift, the red LED, the Bluetooth module's version and the MAC address, and
the Bluetooth module's update: the Java binding has the update's handle (`If820Update`), but no BLE
link in the AAR to run it over yet (`GattLink` is the app's). Nor the USB connection: the AAR has
the dock protocol (`DockProtocol`, C ABI 17, its traces replayed by the instrumented tests), but
reaching a Shimmer3R's USB-C port needs a USB serial driver, which the app does not have yet. The
same holds for a multi-slot dock: the AAR has its own protocol (`SmartDockProtocol`, C ABI 18, its
traces replayed by the instrumented tests through the Java's replay), and the app's base view is to
come.

```
./gradlew :capture:assembleDebug
adb install -r capture/build/outputs/apk/debug/capture-debug.apk
```

CI builds the same APK on every push (the `logandstream-capture-apk` artifact). The app asks for
the Bluetooth permissions itself before it first scans: location up to Android 11 (with location
turned on), Nearby devices from Android 12.

## On a real Shimmer

The HIL suite's short items (`hil/README.md`) run through this binding and the Capture app's
`GattLink` as `HilTest`, an instrumented test of the app that runs only when given a unit: see
`hil/android/README.md`.

`LiveDeviceTest` runs the library against a real Shimmer3 or Shimmer3R over Android's own
Bluetooth: it scans by name, connects with MTU 517, subscribes to notifications, asks for a
connection priority, and streams or runs the firmware's data-rate test. It runs only when asked for:

```
./gradlew assembleDebugAndroidTest
adb install -r -t build/outputs/apk/androidTest/debug/shimmer-logandstream-android-debug-androidTest.apk
adb shell am instrument -w -r -e class com.shimmerresearch.logandstream.LiveDeviceTest -e device Shimmer3R-2F31 -e mode stream -e seconds 10 com.shimmerresearch.logandstream.test/androidx.test.runner.AndroidJUnitRunner
```

`mode` is `stream` or `rate`, `priority` is `high` (the default), `balanced` or `low_power`, and
`-e phy 2m` asks for the 2M PHY. `-e interval 7.5` asks for a connection interval in ms through
Android's hidden `requestLeConnectionUpdate`, below the 11.25-15 ms that high priority asks for.
The results come back as `INSTRUMENTATION_STATUS` lines, with the connection interval and the PHY
the link settled on. Install
with `adb install` rather than Gradle's `connectedDebugAndroidTest`, which uninstalls the test app
after every run.

The test app needs location (Android 11 and earlier, for scanning) or Nearby devices (Android 12
on), granted in its app info. While it scans it shows a screen, because with location allowed only
while in use, Android hands scan results only to an app in the foreground. On Xiaomi (MIUI), also:
Developer options > Install via USB, then Play Protect's More details > Install anyway, and the
app's Other permissions > Display pop-up windows while running in the background.

Measured on a Xiaomi Redmi Note 10 Pro (Android 11), 5 s data-rate tests:

| Device | Priority (connection interval), PHY | Data-rate test |
|---|---|---|
| Shimmer3R-2F31 (LogAndStream v1.01.018) | high (15 ms), 1M | 73.0 and 74.4 KiB/s, none missing |
| Shimmer3R-2F31 | high (15 ms), 2M asked for and given | 11.3 and 11.4 KiB/s, none missing |
| Shimmer3R-2F31 | 7.5 ms asked for and given, 1M | 55.9, 56.9 and 58.5 KiB/s, none missing |
| Shimmer3R-2F31 | 7.5 ms asked for and given, 2M | 22.0, 22.2 and 22.7 KiB/s, none missing |
| Shimmer3-3E36 (LogAndStream v1.01.005) | high (15 ms) | fails, 3 of 3 runs |
| Shimmer3-3E36 | balanced (45 ms) | 13.9 and 14.6 KiB/s, none missing |
| Shimmer3-3E36 | low_power (120 ms, latency 2) | 4.45 KiB/s, none missing |

At high priority the Shimmer3 sends at about 28 KiB/s, stops within 0.3-0.75 s with every packet
in sequence, and the link times out about 3.5 s later (GATT status 8). Streaming at 102.4 Hz is
clean at high priority (none missing in 10 s), as is the Shimmer3R at every rate it was tried.
So it is the Shimmer3 at a high sustained rate over a short connection interval: a question for
its firmware or its RN4678, not for the library.

On Windows the same Shimmer3R runs on the 2M PHY at a 7.5 ms interval (read from the live link
through WinRT, the stack Chrome, bleak and btleplug all use there), where it measures 80-88 KiB/s.
So the Shimmer3R handles 2M well, and the limit on this phone is the phone's. Matching Windows'
7.5 ms does not help: on 2M the phone takes about 170 bytes per connection event whatever the
interval, so halving it only doubles 11 KiB/s to 22, and on 1M it is slower at 7.5 ms than at 15.
Hinting a connection event as long as the interval (the hidden call's last two arguments) changed
nothing. High priority on 1M, the test's default, is this phone's fastest.
