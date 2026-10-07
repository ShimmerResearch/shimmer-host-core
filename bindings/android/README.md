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
