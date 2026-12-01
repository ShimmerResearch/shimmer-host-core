# Dependency bumps: TypeScript 7, and Gradle 9.9 for Java and Android

- **When:** 2026-12-01
- **Commit:** main at `2e8f62a`, with three dependency updates merged after `cb35d80` (C ABI 33):
  TypeScript 5.9.3 to 7.0.2 (`bindings/typescript`), and the Gradle wrapper 8.14.3 to 9.9.2 in
  `bindings/java` and `bindings/android`. Each was first run on its own on `cb35d80`, then all three
  together on `2e8f62a`, in a fresh checkout with its own target directory.
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Business 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the MSVC host from the Visual Studio Build
    Tools environment; `wasm32-unknown-unknown` for the WebAssembly build; cargo-ndk with NDK
    30.0.16248370 for the AAR
  - Node 24.16.0, TypeScript 7.0.2
  - JDK 21.0.4, Gradle 9.9.2 through each wrapper; the Android Gradle plugin 8.10.1
- **Units:** none.

## The tests

| Suite | Command | Result |
|---|---|---|
| TypeScript | `npm ci`, `npm run typecheck`, `npm run build`, `npm test` in `bindings/typescript` | Typecheck clean, the package built, 537 of 537 |
| Java | `gradlew test checkJar captureTest` in `bindings/java` | The binding's 502 and Java Shimmer Capture's 61 passed; checkJar passed. Gradle 9.9 gave no deprecation warning; `javac` warns of the Java 8 source and target, as before |
| Android | `gradlew assembleRelease`, then `gradlew :capture:testDebugUnitTest -PnativeDir=../../../target/release -x :cargoNdk` in `bindings/android` | The release AAR built, the library for each ABI through cargo-ndk; the app's JVM tests 99 of 99 |

Each on its own, on `cb35d80`, gave the same: TypeScript 537 with the package built; Java 502 and 61;
Android the AAR and 99.

Gradle 9.9 warns, in the Android build, that the Groovy `prop value` assignment syntax used in its
scripts is removed in Gradle 10.

## Not taken, and why

| Update | What happened |
|---|---|
| The Android Gradle plugin 8.10.1 to 9.5.3 | The app's JVM tests passed (99), but `assembleRelease` failed in `build.gradle`'s `cargoNdk` task: the plugin no longer has `android.ndkDirectory` |
| xunit.v3 3.2.2 to 4.0.3 (C# UI tests) | `dotnet test` on the .NET 10 SDK refused the UI test project: VSTest is no longer supported by Microsoft.Testing.Platform there. The binding's 480 and Capture's 29 passed |

## Not run here, and why

| What | Why |
|---|---|
| Core (Rust), WebAssembly, Python, C#, React Native | Nothing they build changed since they passed on `b35a556` the same day ([run](2026-12-01-windows11-laptop-main-c-abi-33.md)) |
| Swift, Dart | No Mac and no Dart SDK on this machine |
| Android on an emulator or a phone | Not part of this run |
| Units | None |
