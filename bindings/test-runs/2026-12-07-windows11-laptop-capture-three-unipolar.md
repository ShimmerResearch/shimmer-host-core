# Shimmer Capture: three unipolar inputs offered on the ExG card

**When:** 2026-12-07. **Commit:** the `DEV-1684_capture_three_unipolar` branch, on `main` at `755b614`.
**Machine:** a Windows 11 laptop. **Hardware:** none. The recorded sensor only, with its configuration
taken as an ECG/EMG/Resp (SR47-8-1) board's, as each app's card tests take it.

## What changed

Each Capture app's ExG card offered Off, ECG, EMG, the test signal and respiration. It showed three
unipolar inputs and custom only while the chips held them. Consensys's ECG/EMG tile offers three
unipolar inputs as a mode to pick. So the card now offers it too, after respiration, in the
library's order (`exg_modes`).

- **Custom** is still shown only while held.
- **Picking three unipolar inputs** is `set_exg_mode`, which installs the Java driver's
  `setExgThreeUnipolarInput` registers. The reference starts at Fixed Potential, one of the mode's
  two references (Fixed Potential and Inverse of Ch1+Ch2).
- **Advanced** shows the reference and lead-off, as the library lists them.
- **The library is unchanged.**

The change is the held-only list in each app (`EXG_HELD_ONLY`, `HeldOnly`, `HELD_ONLY`):

- the TypeScript package's `/capture`, which the web Capture app uses;
- the React Native app;
- the Python app;
- the C# app;
- the Java (Swing) and Android apps.

Swift and Flutter have their card only in #200, still a draft.

## Toolchains

- Node 24.
- Python 3.10.5 with pytest. PySide6 is not installed on this machine, so the Python window tests
  were skipped (below).
- .NET SDK 10 (net8.0 projects).
- JDK 21 for Gradle 9.9.3.
- The native library, built from this branch with `cargo +1.99.0-x86_64-pc-windows-gnu build
  --release`.
- The WebAssembly core, built from this branch by the TypeScript binding's build.

## Results

| Suite | Command | Result |
|---|---|---|
| TypeScript package | `npm test` in `bindings/typescript` | 609 of 609. The card test now expects three unipolar inputs among the choices, and checks what picking it gives: it holds the mode, custom is still not offered, the reference options are Fixed Potential and Inverse of Ch1+Ch2 with Fixed Potential set, and lead-off detection is under Advanced. It then checks that custom is shown once held |
| TypeScript typecheck | `npm run typecheck` in `bindings/typescript` | clean |
| React Native | `npm test` in `bindings/typescript/react-native` | 70 of 70. The SR47 card's choices now include `exg_three_unipolar` |
| Python | `python -m pytest -q` in `bindings/python` | 663 passed, 7 skipped. The skips are the window tests, which need PySide6. The card's logic test ran and expects the new choices. The window test's expected labels are updated but were not run |
| C# Capture | `dotnet test examples\Capture\ShimmerCapture.Tests --configuration Release` | 55 of 55 |
| C# Capture window | `dotnet test examples\Capture\ShimmerCapture.UiTests --configuration Release` | 7 of 7. The card's radio buttons include three unipolar inputs |
| Java (Swing) Capture | `bindings\java\gradlew.bat -p bindings\java captureTest -PnativeDir=<the library's folder>` | 101 of 101. `ExgCardTest`'s held-only test is now `customShowsOnlyWhileHeld` |
| Android Capture, JVM | `bindings\android\gradlew.bat -p bindings\android :capture:testDebugUnitTest -x cargoNdk -PnativeDir=<the library's folder>` | 137 of 137 (19 classes). The NDK is not installed here, so the Android native build was left out (`-x cargoNdk`). The JVM tests load the desktop library |

**Not run:**

- the Python window tests (no PySide6);
- the React Native example's own typecheck, whose packages are not installed here;
- the Android APK and AAR builds, which need the NDK;
- Swift and Flutter (see #200).

None of the apps ran against a unit.

Shimmer Capture web, which runs on this library's TypeScript binding with `?engine=core`, gets the
same tile in its own change. Its page checks passed on this branch's WebAssembly build: 500 of 500
on the core engine.
