# The Android Gradle plugin 9.5.3

- **When:** 2026-12-01
- **Commit:** the commit that records this run: main at `bc7d09a`, with the Android Gradle plugin
  8.10.1 to 9.5.3 (`com.android.library` and `com.android.application`) and `build.gradle`'s
  `cargoNdk` task finding the NDK through `androidComponents`, in a fresh checkout with its own
  target directory
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Business 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the MSVC host from the Visual Studio Build
    Tools environment; cargo-ndk with NDK 30.0.16248370
  - JDK 21.0.4, Gradle 9.9.2 through the wrapper, the Android Gradle plugin 9.5.3, compileSdk 35
- **Units:** none.

## What changed

The plugin 9 no longer has `android.ndkDirectory`, which the `cargoNdk` task read to give cargo-ndk
`ANDROID_NDK_HOME`. With the plugin alone, `assembleRelease` failed there ("Could not get unknown
property 'ndkDirectory'"). The task now reads the same directory from
`androidComponents.sdkComponents.ndkDirectory`, the NDK at the module's `ndkVersion`.

## The tests

| Suite | Command | Result |
|---|---|---|
| The AAR | `gradlew assembleRelease` in `bindings/android` | Built, with the library for `arm64-v8a`, `armeabi-v7a` and `x86_64` |
| The app's JVM tests | `gradlew :capture:testDebugUnitTest -PnativeDir=../../../target/release -x :cargoNdk` | 99 of 99 |
| The app | `gradlew :capture:assembleDebug` | Built |

The build warns, as with the plugin 8.10.1: the Groovy `prop value` assignment syntax, removed in
Gradle 10; `Configuration.setVisible`, removed in Gradle 11; and JDK 21's deprecated Java 8 source
and target.

## Not run here, and why

| What | Why |
|---|---|
| The instrumented tests (`connectedDebugAndroidTest`) | No emulator or phone in this run |
| Every other binding | Nothing they build changed |
| Units | None |
