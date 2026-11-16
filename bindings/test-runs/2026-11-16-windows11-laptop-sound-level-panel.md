# The Sound level panel: each Capture app's panel rule, no hardware

- **When:** 2026-11-16
- **Commit:** the branch that gives `Sound_Level` a panel of its own, on `67760a9`
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Python 3.10.5
  - Java 17 (Corretto 17.0.21), Gradle 8.14.3
  - .NET SDK 10.0.301, the tests targeting net8.0
  - Node 24.16.0
- **Units:** none.

What changed: `bindings/CAPTURE.md`'s plot table gives a Shimmer3R's `Sound_Level` a panel of its
own, **Sound level**, just before Other. In Other its axis was shared with the battery's percentage,
the ExG status channels and the event marker, and a few dB of change filled a few percent of the
panel. Every Capture app's panel list and rule follow: Android, C#, Dart, Java, Python, React Native,
Swift and the TypeScript web page.

## The tests

Only each app's panel tests and builds ran. The core library could not be built here (below), so
nothing that loads it ran.

| Suite | Command | Result |
|---|---|---|
| Python Capture, the panels | `python -m pytest tests/test_capture.py -k panel` | 21 of 21, the new `Sound_Level` case among them |
| Python Capture, the rest | `python -m pytest tests/test_capture.py` | 29 passed; 8 could not load the library (`shimmer_logandstream.dll` not found). The same 8 fail the same way on `67760a9` without the library. |
| Java Shimmer Capture (Swing), the panels | `./gradlew captureTest --tests '*.PanelsTest'` | 4 of 4, the new `theSoundLevelHasAPanelOfItsOwn` among them |
| C# Shimmer Capture, the panels | `dotnet test ShimmerCapture.Tests --filter ChannelsGoToThePanelsTheSpecNames` | 1 of 1, with the new case |
| C# Shimmer Capture, the app | `dotnet build ShimmerCapture` | builds, no warnings: the new panel's title is "Sound level" |
| The web page's rule | `groupForField` and `PLOT_GROUPS` imported from `common/plot.js` in Node | 5 of 5 names in the right groups; `SOUND_LEVEL` just before `OTHER` |

## Not run here, and why

| What | Why |
|---|---|
| The core and every test that loads it | `cargo build --release` stops at `LNK1104: cannot open file 'libcmt.lib'`: this machine's Visual Studio has no C++ libraries installed |
| Android Capture's `PanelsTest` (the list now 13 long) | no Android SDK here |
| Swift Capture's panel test | no Swift toolchain on Windows |
| Flutter Capture | no Dart or Flutter here; it has no panel test |
| React Native Capture | the package's dependencies are not installed in this sitting; it has no panel test |
| The web page in Chrome | the change is the rule checked above; the page was not opened |
