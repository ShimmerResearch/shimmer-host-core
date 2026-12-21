# C ABI 48: the calibration a docked unit holds in RAM (DEV-1827)

- **When:** 2026-12-21
- **Commit:** this change, on `DEV-1827_dock_calib_dump` from `main` at `e95b4945`, C ABI 48
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 with the GNU host (`x86_64-pc-windows-gnu`), the core built with
  `cargo build --release` and for `wasm32-unknown-unknown`; Node 24.16.0; Python 3.10.11; Temurin
  JDK 21.0.13; .NET SDK 10.0.405 (the tests on net8.0); Dart 3.13.7; the Android SDK, no NDK
- **Hardware:** none

Three dock calls are new, with a new event and a new outcome, and no existing call changed:

- `logandstream_dock_read_calibration_flags` reads the firmware's flag, which says undocking will
  write the calibration image in RAM over the card's calibration file, and a count of changes to
  that image.
- `logandstream_dock_read_calibration_dump` reads the image whole, in pages of 128, and again from
  the start when the count moves between pages. After three reads that each changed it ends
  `SHIMMER_LOGANDSTREAM_DOCK_CHANGED_DURING_READ` (8).
- `logandstream_dock_clear_calibration_flag` clears the flag.
- `SHIMMER_EVENT_LOGANDSTREAM_CALIBRATION_DUMP` (61) carries the flags, the count and the image.

The firmware's side is log-and-stream-common DEV-1826, a draft on its `DEV-1826_dock_calib_dump`
branch, in no release. So no unit answers these requests yet, and nothing here reads a device. The
requests and replies are held to the frames that branch's dock protocol document gives, and the
reads run against a device scripted after its handler.

## What ran

| What | Result |
|---|---|
| `cargo test --release` | 2,368 passed in 10 binaries, among them `the_calibration_requests_and_replies_are_the_documented_frames`, `the_calibration_image_is_read_in_pages_for_as_long_as_its_length_says`, `an_image_written_over_bluetooth_between_its_pages_is_read_again`, `an_image_that_changes_during_every_read_ends_changed_during_read`, `firmware_without_the_property_is_not_supported_rather_than_failed` and the C ABI's own for the new calls |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| The WebAssembly build: `node conformance/run_traces.mjs` | 416 of 416 traces, 16 of 16 staged traces and 9 of 9 Verisense vector files replayed identically, at ABI 48 |
| TypeScript: `npm run typecheck`, `npm run build`, `npm run example:build`, `npm test` | clean; 774 passed |
| React Native: `node scripts/generate-core.mjs --check`, `npm test` | the generated core is what the header makes, 706 functions; 71 passed. The example app's typecheck was not run: its dependencies are not installed here |
| Python: `pytest`, and `pytest hil` from the repository root | 746 passed, none skipped (the Capture window tests ran offscreen); `hil` 70 passed, 9 skipped (no rig file, so no hardware) |
| C#: `dotnet test` | the binding's 565, Capture's 55 and its headless window's 7 passed |
| Java: `gradlew test`, `gradlew captureTest hilTest checkJar` | `test` 583, `captureTest` 101, `hilTest` 28; `checkJar` loaded the library from the jar at ABI 48 |
| Android: `gradlew testDebugUnitTest compileDebugAndroidTestJavaWithJavac -PnativeDir=… -x cargoNdk` | 137 passed, none skipped; the instrumented tests' sources, which carry the Java tests, compile. No AAR or APK: no NDK here, and no phone for the instrumented tests |
| Dart: `dart run tool/ffigen.dart`, `dart analyze --fatal-infos`, `dart test` | `lib/src/native.dart` regenerated from the header, changed only by the ABI 48 declarations; clean; 581 passed. The build hook was pointed at the GNU host for these runs and put back afterwards. The Flutter packages were not run: no Flutter here |
| Swift | not run: no Swift here. CI is the first compile and the first run of its tests |

Four traces are new, `dock_calibration_dump_shimmer3r`, `_shimmer3`, `_not_supported` and
`_changed_or_too_long`, and no existing trace changed. Each binding replays all 416, and each has
an ABI 48 test file that drives a dock through the recorded Shimmer3R handshake and the documented
frames: the flags read with the flag clear and set, the clear and its ACK, and BAD_CMD reported as
not supported with the dock still READY.

## Not run

- **A device.** It needs firmware with DEV-1826, which is in no release. The bench run owed is
  docked, on a Shimmer3 and a Shimmer3R: the flag clear, a calibration written over Bluetooth
  while docked (the flag set, the count moved), the image read whole, the flag cleared, and an
  undock that loads the card's file.
- **The docked flow** in `bindings/HOST.md`: no Capture app runs it, and the configuration call
  it gives the image to is not in the C ABI yet.
