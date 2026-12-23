# Shimmer Capture: the Bluetooth module's label, who wrote a name record, a module image's CRC and a refusal a firmware update mends (DEV-1134)

- **When:** 2026-12-23
- **Commit:** this change with `main` at `4a54e4dc` merged in, C ABI 50. The same suite passed
  before the merge, from `main` at `f02fa98f` at C ABI 48
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC), the core built with `cargo build --release` and for
  `wasm32-unknown-unknown`; Node 24.16.0; Python 3.10.5; Temurin JDK 21.0.4 for Android and
  Corretto 17 for Java; .NET SDK 10.0.301 (the tests on net8.0); the Android SDK and NDK, with
  cargo-ndk
- **Hardware:** none for the suite: every answer there is the recorded sensor's. The Android app
  was then looked at on a phone (redmi9at-android10, Android 10) with Shimmer3R-001C (LogAndStream
  v1.01.030, IF820 v1.4.16.16) over BLE: [below](#on-a-phone).

The Capture apps show four reads the library has had since C ABI 47 and 48, in the words
`bindings/CAPTURE.md` now gives: the Bluetooth module by its label, the platform that wrote a name
record, a chosen module image with its CRC-32, and `: update the firmware first` after a refusal a
firmware update would mend. No Rust changed, and the C ABI is as it was. C#'s `ShimmerSession`
gains three members that pass to its protocol (`NamesPlatform`, `If820UnsupportedReason`,
`BluetoothModuleLabel`), which its app needed.

## What ran

| What | Result |
|---|---|
| The WebAssembly build: `node conformance/run_traces.mjs` | 413 of 413 traces, 16 of 16 staged traces and 9 of 9 Verisense vector files replayed identically, at ABI 50 |
| TypeScript: `npm run typecheck`, `npm run build`, `npm run example:build`, `npm test` | clean; 783 passed (5 new) |
| The TypeScript Capture page in headless Chrome: `examples/capture/verify.mjs` | 50 of 50 checks: the label over Bluetooth and USB, its log line, `Written by: Shimmer3R`, and the image line `if820.bin, 1.3 KB, CRC-32 5d8caf24` among them |
| React Native: `node scripts/generate-core.mjs --check`, `npm test`; the example's `npm run conformance` and `npm run typecheck` | the generated core is what the header makes; 79 passed; the example's conformance and typecheck passed |
| Python: `pytest` | 786 passed (3 new), 18 skipped (no pandas or PySide6 in this environment) |
| C#: `dotnet test` | the binding's 570, Capture's 62 (7 new) and its headless window's 7 passed |
| Java: `gradlew test checkJar captureTest` | `test` 589, `captureTest` 106 (3 new), `checkJar` passed |
| Android: `gradlew :capture:testDebugUnitTest assembleRelease :capture:assembleDebug` | 144 run (7 new), 0 failed, 0 skipped; the AAR and the app's debug APK built |

`cargo test` and clippy were not run: no Rust file changed.

## On a phone

The Android app's debug build from this change, on redmi9at-android10, connected to Shimmer3R-001C
over BLE (MTU 517, 15 ms interval). A person tapped; the screen was read from screenshots. Nothing
was written to the unit, and Update was not pressed.

| What | Seen |
|---|---|
| The module in the device's figures | `Bluetooth module  IF820 v1.4.16.16` |
| The module in the event log | `Bluetooth module: IF820 v1.4.16.16 (CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1)` |
| The names view, after a read | "the stock names", and `Written by: Shimmer3R` under it (read by the person, not in a screenshot) |
| A file chosen as the module's image | its name, `27.0 MB` and a CRC-32 of eight hex digits, on the card and in the log |

The first image chosen was named `video:834`: the picker's ID for the file, not its name. The app
took the URI's last part, as it did before this change. It now asks the provider for the file's
name, as the events view does, and a second file chosen on the rebuilt app showed its own name.

The ending `: update the firmware first` was not seen: the unit's firmware is new enough for the
update.

## What each app shows

| App | The module's label | Written by | The image's CRC and the firmware hint |
|---|---|---|---|
| TypeScript (the web page) | yes | yes | yes |
| React Native | yes | yes | yes |
| Android | yes | yes | yes |
| C# | yes, over Bluetooth (it has no USB link) | yes | yes |
| Swift | yes | yes | yes |
| Dart (Flutter) | yes | yes | yes |
| Java | yes | yes | no: it has no module update card |
| Python | yes | no: it has no names view | no: it has no module update card |

## Findings

- **Android, as it was before this change:** on a refused module update the card's
  "Cannot update: ..." text is replaced by the figures' refresh about 250 ms later, and nothing is
  logged, so on a phone the reason only flashes. Not fixed here.
- **TypeScript, as it was before this change:** `ShimmerSession.readBluetoothModuleVersion()`
  resolves with the command result's message when the command did not finish, so a failure's text
  can be taken for the module's. Seen with a trace that does not answer the command. Not fixed here.
- **Java trims more than the others:** `String.trim()` also removes control characters from the
  module's own text, where the other apps remove white space only. The lines differ only for a
  text that ends in NUL bytes.
- **`: update the firmware first` covers the two C ABI 47 reasons** (not LogAndStream, firmware too
  old). C ABI 48's reason for a build the firmware does not report is not given the ending.

## Not run

- **Swift and Dart:** no toolchain here, so neither app's new code has been compiled or analysed.
  CI builds and tests both.
- **React Native on a phone:** the app's own check (`check.ts`) runs only there. The new code was
  type-checked.
- **Android's instrumented check and HIL** were not built or run. The phone run above is a look at
  the four lines, not the HIL.
- **The C# and Python windows on a screen:** C#'s window ran headless; Python's window code did not
  run (no PySide6).
- **A device, for every app but Android:** none. Only the Android app's lines have been seen
  against a real unit.
- **Before the merge, the first Android run failed** when the disk filled (Gradle could not write
  its cache), and passed when run again with space free. The run above, after the merge, passed
  the first time.
