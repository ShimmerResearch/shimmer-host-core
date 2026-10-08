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
./gradlew connectedDebugAndroidTest
```

This replays every conformance trace (`../../conformance/traces`, packaged as the test app's
assets) through the binding on the device, with the library built for its ABI, through the same
replay as the desktop's `TraceReplayTest`.

## On a real Shimmer

`LiveDeviceTest` runs the library against a real Shimmer3 or Shimmer3R over Android's own
Bluetooth: it scans by name, connects with MTU 517, subscribes to notifications, asks for a high
connection priority, and streams or runs the firmware's data-rate test. It runs only when asked for:

```
./gradlew assembleDebugAndroidTest
adb install -r -t build/outputs/apk/androidTest/debug/shimmer-logandstream-android-debug-androidTest.apk
adb shell am instrument -w -r -e class com.shimmerresearch.logandstream.LiveDeviceTest -e device Shimmer3R-2F31 -e mode stream -e seconds 10 com.shimmerresearch.logandstream.test/androidx.test.runner.AndroidJUnitRunner
```

`mode` is `stream` or `rate`. The results come back as `INSTRUMENTATION_STATUS` lines. Install
with `adb install` rather than Gradle's `connectedDebugAndroidTest`, which uninstalls the test app
after every run.

The test app needs location (Android 11 and earlier, for scanning) or Nearby devices (Android 12
on), granted in its app info. While it scans it shows a screen, because with location allowed only
while in use, Android hands scan results only to an app in the foreground. On Xiaomi (MIUI), also:
Developer options > Install via USB, then Play Protect's More details > Install anyway, and the
app's Other permissions > Display pop-up windows while running in the background.

Measured on a Xiaomi Redmi Note 10 Pro (Android 11): the Shimmer3R streams with none missing and
runs the data-rate test at 73.0 KiB/s; the Shimmer3 streams at 102.4 Hz with none missing, but in
the data-rate test it stops sending within half a second and the link times out (GATT status 8).
