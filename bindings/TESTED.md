# What has been tested, where

The bindings and their apps run on many platforms and links, and are tested from more than one
machine and session. This file is where a result is kept, so the next session, on any PC, can see
what has run and what has not without working it out again.

- **The matrix** below says, for each binding or app on each platform, the latest result over each
  kind of link, and links to the run behind it.
- **A run** is a file in `test-runs/`, one per sitting: `<date>-<machine>-<what>.md`. It records
  when and at which commit, the machine and its OS, the toolchains, the units with their firmware,
  the commands, and the results with their counts. It also records what was not run, and why.

A file per run means two sessions or two PCs never edit the same lines. The matrix is the one shared
part: update its cells in the same change as the run.

## The rules

- **Only what ran.** A cell holds a result someone saw, with its run. "Should work", or a README's
  claim with no run behind it, goes in the notes, not in a cell.
- **Every result names its commit and date.** A later change does not make a result wrong. It makes
  it older, which the date shows.
- **Not run, said so.** A step skipped (no JDK, no unit, no rig) is in its run with the reason.
- **Failures stay.** A run that failed is kept as it was. A fix gets a run of its own.
- **Units by name and firmware.** "Shimmer3R-2F31, LogAndStream v1.01.022". A run that did not note
  the firmware says so.
- **Nothing personal or private: this repository is public.** A machine is its model and OS ("a Mac
  mini (Apple M4), macOS 26.6.2"), never its name, its user's, or a path in a home folder. No
  person's name or email, no customer, no signing team or certificate, no serial number beyond the
  unit's advertised name, and no link to an internal system.

## The matrix

Each cell gives the result, the date and the run. A dash means nothing has run there. **No hardware**
means the binding's tests, trace replays and the app's check against the recorded sensor.

**CI has been off since 2026-11-03** (disabled by hand). Its last run on main was at `d4974d8`; the
26 commits after it, #54 to #80, had no CI. A CI result below is from that run, and is older than
everything those commits changed.

| Binding or app | Platform | No hardware | BLE | Bluetooth Classic | USB |
|---|---|---|---|---|---|
| Core (Rust) and the C ABI | macOS | passed, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)) | n/a | n/a | n/a |
| | Windows, Linux | Windows: passed, 2026-11-23, with the reconnect policy (#118, not in the C ABI): 1,698 tests, 27 of them the policy's; the bindings were not rerun ([run](test-runs/2026-11-23-windows11-laptop-reconnect-policy.md)). Earlier: passed, 2026-11-14, at C ABI 23: 1,671 tests, and 329 traces and 9 Verisense vector files replayed by WebAssembly ([run](test-runs/2026-11-14-windows11-laptop-c-abi-23.md)). Earlier: passed, 2026-11-13, with logging and the event opt-in taken while streaming (#111): 1,662 tests, and every trace replayed by WebAssembly ([run](test-runs/2026-11-13-windows11-laptop-event-audio-gaps.md)). Earlier: passed, 2026-11-13, at C ABI 22 ([run](test-runs/2026-11-13-windows11-laptop-c-abi-22.md)); earlier at C ABI 21, 2026-11-10 ([run](test-runs/2026-11-10-windows11-laptop-c-abi-21.md)), and at C ABI 20, 2026-11-06 ([run](test-runs/2026-11-06-windows11-laptop-c-abi-20.md)). Linux: passed, CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)) | n/a | n/a | n/a |
| Java | macOS | CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)). Not run 2026-11-05: no JDK | – | – | 2F31 physical DockProtocol reads and RTC configuration write/read-back/restore passed, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-hil-physical.md)) |
| | Windows, Linux | Windows: passed, 2026-11-14, at C ABI 23: 430, the HIL runners' 28 ([run](test-runs/2026-11-14-windows11-laptop-c-abi-23.md)). Earlier: passed, 2026-11-13, with logging and the event opt-in taken while streaming (#111): 411, the HIL runners' 28 ([run](test-runs/2026-11-13-windows11-laptop-event-audio-gaps.md)). Earlier: passed, 2026-11-13, at C ABI 22 ([run](test-runs/2026-11-13-windows11-laptop-c-abi-22.md)); earlier, 2026-11-11, on Java 11 and 17, the HIL runners' offline tests with it ([run](test-runs/2026-11-11-windows11-laptop-java-capture-full.md)); earlier that day ([run](test-runs/2026-11-11-windows11-laptop-java-capture.md)); earlier at C ABI 21, 2026-11-10 ([run](test-runs/2026-11-10-windows11-laptop-c-abi-21.md)); at C ABI 20, 2026-11-06 ([run](test-runs/2026-11-06-windows11-laptop-c-abi-20.md)). Linux: CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)) | – | Windows: HIL (`hilClassic`) on s3r-2f31 and s3-be69: 5 of 5 run passed, 2026-11-06 ([run](test-runs/2026-11-06-windows11-laptop-hil-java.md)) | – |
| Java Shimmer Capture (Swing) | Windows | the Sound level panel, 2026-11-16: its panel tests only, 4 of 4; the core not built ([run](test-runs/2026-11-16-windows11-laptop-sound-level-panel.md)). Full suite last: passed, 2026-11-14, with the binding at C ABI 23: its tests 48 ([run](test-runs/2026-11-14-windows11-laptop-c-abi-23.md)). Earlier: passed, 2026-11-13, with logging and the event opt-in taken while streaming (#111): its tests 48 ([run](test-runs/2026-11-13-windows11-laptop-event-audio-gaps.md)). Earlier: passed, 2026-11-13, at C ABI 22 with the event markers and audio view: its tests 48, the check 62 steps ([run](test-runs/2026-11-13-windows11-laptop-c-abi-22.md)). Earlier: passed, 2026-11-11, brought to CAPTURE.md's scope: its tests 41 of 41 on Java 11 and 17, the check 37 of 37 against the recorded sensor and 19 of 19 against the recorded sensor on USB, and the window on both ([run](test-runs/2026-11-11-windows11-laptop-java-capture-full.md)). Earlier, the first version: its tests 15 of 15, and the window, 5 runs of 6 streamed and recorded (in the first, Start did not start the stream, not explained) ([run](test-runs/2026-11-11-windows11-laptop-java-capture.md)) | n/a: no BLE link yet | – | – |
| | macOS, Linux | – | n/a: no BLE link yet | – | – |
| C# and Shimmer Capture (Avalonia) | macOS | passed on .NET 10, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)) | n/a: the BLE link is Windows-only | – | C# binding: 2F31 physical reads and configuration write/read-back/restore passed; Capture app has no USB option, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-hil-physical.md)) |
| | Windows, Linux | Windows: the Sound level panel, 2026-11-16: Capture's panel test only, 1 of 1, and the app builds; the core not built ([run](test-runs/2026-11-16-windows11-laptop-sound-level-panel.md)). Full suite last: passed, 2026-11-14, at C ABI 23: 408, Capture's 18 and its UI's 3 ([run](test-runs/2026-11-14-windows11-laptop-c-abi-23.md)). Earlier: passed, 2026-11-13, with logging and the event opt-in taken while streaming (#111): 394, Capture's 18 and its UI's 3 ([run](test-runs/2026-11-13-windows11-laptop-event-audio-gaps.md)). Earlier: passed, 2026-11-13, at C ABI 22 ([run](test-runs/2026-11-13-windows11-laptop-c-abi-22.md)); earlier at C ABI 21, 2026-11-10 ([run](test-runs/2026-11-10-windows11-laptop-c-abi-21.md)), and at C ABI 20, 2026-11-06 ([run](test-runs/2026-11-06-windows11-laptop-c-abi-20.md)), Capture's tests and its UI test with it. Linux: – | Windows: HIL (`hil/csharp`) on s3r-2f31: 5 of 5 run passed, 2026-11-06 ([run](test-runs/2026-11-06-windows11-laptop-hil-csharp.md)). Earlier: Windows BE69 baseline passed; 2F31 passed on rerun with USB unplugged after its first run failed only at SD free-space, 2026-11-06 ([run](test-runs/2026-11-06-windows11-laptop-hil-physical.md)) | Windows: HIL (`hil/csharp`) on s3r-2f31 and s3-be69: 6 of 6 run passed, 2026-11-06 ([run](test-runs/2026-11-06-windows11-laptop-hil-csharp.md)) | – |
| Python and LogAndStream Capture | macOS | passed, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)) | Quick smoke retry: BE69 passed stream/stop/reconnect; 2F31 streamed with 0 loss but again missed STOP_STREAMING ACK. Five-cycle reconnect on 2F31: failed on cycle 4, repeat failed on cycle 1. Earlier: both passed physical smoke checks and rate writes/restoration; BE69 exceeded strict 1% loss twice, field-accepted with a macOS BLE reception qualification; overlap HIL: BE69 passed, 2F31 command timeouts twice ([run](test-runs/2026-11-05-macmini-m4-hil-physical.md)) | – | 2F31: physical dock reads and configuration write/read-back/restore passed, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-hil-physical.md)) |
| | Windows, Linux | Windows: the Sound level panel, 2026-11-16: Capture's panel tests only, 21 of 21 on 3.10.5; the core not built ([run](test-runs/2026-11-16-windows11-laptop-sound-level-panel.md)). Full suite last: passed, 2026-11-14, at C ABI 23: 502 on 3.14.5 and on 3.10.5 ([run](test-runs/2026-11-14-windows11-laptop-c-abi-23.md)). Earlier: passed, 2026-11-13, with logging and the event opt-in taken while streaming (#111): 481 on 3.14.5 and on 3.10.5 ([run](test-runs/2026-11-13-windows11-laptop-event-audio-gaps.md)). Earlier: passed, 2026-11-13, at C ABI 22 ([run](test-runs/2026-11-13-windows11-laptop-c-abi-22.md)); earlier at C ABI 21, 2026-11-10 ([run](test-runs/2026-11-10-windows11-laptop-c-abi-21.md)), and at C ABI 20, 2026-11-06 ([run](test-runs/2026-11-06-windows11-laptop-c-abi-20.md)), Capture's tests with it. Linux: CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)) | 2F31 and 86F8 on LogAndStream v1.01.026, C ABI 22: Capture's check passed but the SD card (refused, the units on USB), the probes and both statuses among it; the event markers live on 2F31, button presses recorded with Button Mode 5 and the configuration restored, 2026-11-13 ([run](test-runs/2026-11-13-windows11-laptop-c-abi-22-units.md)). Earlier: Windows: HIL quick items on s3r-2f31: 7 of 7 passed, 2026-11-06 ([run](test-runs/2026-11-06-windows11-laptop-hil-python.md)). Earlier: Windows 2F31 and BE69 quick smoke and five-cycle reconnect passed, 2026-11-06 ([run](test-runs/2026-11-06-windows11-laptop-hil-physical.md)) | 2F31 on v1.01.026, #111: SD logging started and stopped while streaming, 5 of 5, each acknowledged within 217 ms, logging then on and off as asked, no sample lost; the event stream opted in and out while streaming, 5 of 5, no sample lost, 2026-11-13 ([run](test-runs/2026-11-13-windows11-laptop-event-audio-gaps-2f31.md)). Earlier: 2F31 and 86F8 on v1.01.026, C ABI 22: as over BLE, 2026-11-13 ([run](test-runs/2026-11-13-windows11-laptop-c-abi-22-units.md)). Earlier: Windows: HIL quick items on s3r-2f31 and s3-be69: 7 of 7 passed, 2026-11-06 ([run](test-runs/2026-11-06-windows11-laptop-hil-python.md)). Earlier: Windows 2F31 and BE69 idle-start, rest stream and five-cycle reconnect passed, 2026-11-06 ([run](test-runs/2026-11-06-windows11-laptop-hil-physical.md)) | – |
| Swift and Shimmer Capture (SwiftUI) | macOS | ABI 23: not yet run; the binding was written on Windows and has not been compiled ([run](test-runs/2026-11-14-windows11-laptop-c-abi-23.md)). ABI 22: not yet run; the binding and Capture's event markers and audio view were written on Windows and have not been compiled ([run](test-runs/2026-11-13-windows11-laptop-c-abi-22.md)). ABI 21, 2026-11-11: the binding did not compile at `ea5f36b`; fixed, its tests 49 passed, Capture's check 16 passed, the HIL runners build ([run](test-runs/2026-11-11-macmini-m4-abi-21.md)). Earlier: ABI 19, 2026-11-06, fixed: the binding's tests 37 passed, Capture's check 16 passed ([run](test-runs/2026-11-06-macmini-m4-abi-19-fixed.md)); before the fix, the tests did not compile and Capture's check was 13 of 16 ([run](test-runs/2026-11-06-macmini-m4-abi-19.md)). Earlier: **failed**, 2026-11-05: the ABI test still asserts 16; passes once fixed ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)). Capture's check on the recorded sensor, 38 of 38, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-swift-capture.md)) | HIL at `755d4c8` (main), 2026-11-06: Shimmer3-BE69 6 of 6; Shimmer3R-2F31 3 of 6, its STOP_STREAMING and data-rate stop unacknowledged within 2 s ([run](test-runs/2026-11-06-macmini-m4-hil-swift.md)). Earlier: Quick smoke: after BE69 power cycle, both units passed stream/stop/reconnect. Five-cycle reconnect on 2F31 failed on cycle 1, repeat on cycle 2. Earlier: Capture check on 2F31, 20/20; BE69 19/20 after reconnect handshake fail; main build on BE69 streamed 256 Hz with 0 missing; at `e775604` Capture passed on both while HIL saw intermittent command failures ([run](test-runs/2026-11-05-macmini-m4-hil-physical.md), [BE69 scan](test-runs/2026-11-05-macmini-m4-ble-scan-s3ble.md), [main run](test-runs/2026-11-05-macmini-m4-main-after-ble-fix.md)) | – | Swift binding: 2F31 physical reads and configuration write/read-back/restore passed; Capture app has no USB link, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-hil-physical.md)) |
| | iOS | ABI 21, 2026-11-11, fixed: the binding's tests on the Simulator, 44 passed ([run](test-runs/2026-11-11-macmini-m4-abi-21.md)). Earlier: ABI 19, 2026-11-06, fixed: the binding's tests on the Simulator, 32 passed ([run](test-runs/2026-11-06-macmini-m4-abi-19-fixed.md)); before the fix they did not compile ([run](test-runs/2026-11-06-macmini-m4-abi-19.md)). Earlier: the binding's tests on the Simulator, passed, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)) | – | n/a | n/a |
| Dart | macOS | ABI 23: not yet run; the binding was written on Windows, `native.dart` by hand, and has not been compiled ([run](test-runs/2026-11-14-windows11-laptop-c-abi-23.md)). ABI 22: not yet run; the binding was written on Windows and has not been compiled, nor Flutter Capture's event markers and audio view ([run](test-runs/2026-11-13-windows11-laptop-c-abi-22.md)). ABI 21, 2026-11-11: brought up to 21, 362 passed (every trace and Verisense vector file), and CI's format, analyze and ffigen pass ([run](test-runs/2026-11-11-macmini-m4-dart-abi-21.md)). Before, at ABI 21 with the Dart binding at 19's calls, 2026-11-11: 304 passed, analyze clean; ffigen **differs**: the binding has C ABI 19's calls, not 20's or 21's (its `native.dart` constant set by hand) ([run](test-runs/2026-11-11-macmini-m4-abi-21.md)). Earlier: ABI 19, 2026-11-06: brought up to 19, 301 passed (every trace), and CI's analyze and ffigen pass ([run](test-runs/2026-11-06-macmini-m4-dart-abi-19.md)); before, at ABI 16, 235 passed and the CI job failed ([run](test-runs/2026-11-06-macmini-m4-abi-19.md)). Earlier: tests passed, 2026-11-05; the CI job **fails** (analyze, ffigen) ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)) | n/a | n/a | n/a |
| Flutter: the BLE link and Shimmer Capture | macOS | ABI 21, 2026-11-11, with the Dart binding at 21: analyzes clean, 3 passed ([run](test-runs/2026-11-11-macmini-m4-dart-abi-21.md)). Before, at ABI 21 with the Dart binding at 19's calls, 2026-11-11: analyzes clean, 3 passed ([run](test-runs/2026-11-11-macmini-m4-abi-21.md)). Earlier: ABI 19, 2026-11-06, fixed: analyzes clean, 3 passed ([run](test-runs/2026-11-06-macmini-m4-abi-19-fixed.md)); before the fix, `lib/hil.dart`'s warning and stale trace copies ([run](test-runs/2026-11-06-macmini-m4-abi-19.md)). Earlier: passed, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)) | Automated HIL: BE69 quick smoke and five-cycle reconnect passed; 2F31 quick smoke passed, but reconnect failed on cycle 1 and its repeat on cycle 2. Earlier manual checks passed on both units, 2026-11-05–06 ([run](test-runs/2026-11-05-macmini-m4-hil-physical.md)) | n/a | n/a |
| | Linux, Windows, iOS, Android | – | – | n/a | n/a |
| TypeScript, WebAssembly | Linux (Node) | CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)) | n/a | n/a | n/a |
| | Windows (Node) | passed, 2026-11-14, at C ABI 23: 445 tests, every trace and Verisense vector file replayed ([run](test-runs/2026-11-14-windows11-laptop-c-abi-23.md)). Earlier: passed, 2026-11-13, with logging and the event opt-in taken while streaming (#111): 431 tests ([run](test-runs/2026-11-13-windows11-laptop-event-audio-gaps.md)). Earlier: passed, 2026-11-13, at C ABI 22: 431 tests, every trace replayed ([run](test-runs/2026-11-13-windows11-laptop-c-abi-22.md)). Earlier: passed, 2026-11-10, at C ABI 21: the tests and every trace replayed ([run](test-runs/2026-11-10-windows11-laptop-c-abi-21.md)); earlier at C ABI 20, 2026-11-06 ([run](test-runs/2026-11-06-windows11-laptop-c-abi-20.md)). The build, typecheck and tests also passed with the HIL runners, 2026-11-06 ([run](test-runs/2026-11-06-windows11-laptop-hil-physical.md)) | n/a | n/a | n/a |
| Shimmer Capture (Rust), the web page | Linux (Chrome) | CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)) | – | – | – |
| | macOS (Chrome) | 27/27 recorded-sensor checks passed, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-hil-physical.md)) | BE69: 6/6 passed; 2F31: one intermittent stop ACK timeout, then two 6/6 repeats, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-hil-physical.md)) | – | 2F31: physical reads and configuration write/read-back/restore passed, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-hil-physical.md)) |
| | Windows (Chrome) | the recorded-sensor check 28 of 28, 2026-11-13, at C ABI 22 ([run](test-runs/2026-11-13-windows11-laptop-c-abi-22.md)) | 2F31 quick smoke passed; reconnect failed on cycle 3 handshake then passed on rerun. BE69 quick smoke passed; reconnect cycle 5 lost 154 samples then all five passed on rerun, 2026-11-06 ([run](test-runs/2026-11-06-windows11-laptop-hil-physical.md)) | – | – |
| React Native and Shimmer Capture | iOS (Simulator) | ABI 21, 2026-11-11: passed, 392 of 392, the Capture check's 62 steps among them ([run](test-runs/2026-11-11-macmini-m4-abi-21.md)). Earlier: ABI 19, 2026-11-06: passed, 344 of 344, the Capture check's 62 steps among them ([run](test-runs/2026-11-06-macmini-m4-abi-19.md)). Earlier: passed, 305 of 305, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-react-native.md)) | n/a: no Bluetooth there | n/a | n/a |
| | macOS ("Designed for iPad") | – | one unit, most likely Shimmer3R-2F31 (not written down): scan, connect, stream, the delay flat; 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-react-native.md)) | n/a | n/a |
| | iOS (a device), Android | – | – | n/a | – |
| | Windows (Node, the package's tests) | passed, 34 of 34, 2026-11-14, with the generator fixed for Windows and the generated file checked out with LF: the generated-file check passes on a fresh checkout ([run](test-runs/2026-11-14-windows11-laptop-react-native-generator.md)). Earlier: passed, 33 of 33, 2026-11-14, at C ABI 23, the regenerated file written with LF ([run](test-runs/2026-11-14-windows11-laptop-c-abi-23.md)). Earlier: **failed**, 32 of 33, 2026-11-13, with logging and the event opt-in taken while streaming (#111): the generated-file check sees the checkout's CRLF line endings; with both files read as LF the generated file is what the header makes ([run](test-runs/2026-11-13-windows11-laptop-event-audio-gaps.md)). Earlier: passed, 33 of 33, 2026-11-13, at C ABI 22 ([run](test-runs/2026-11-13-windows11-laptop-c-abi-22.md)); earlier 2026-11-10, at C ABI 21, the regenerated file written with LF ([run](test-runs/2026-11-10-windows11-laptop-c-abi-21.md)). Earlier: **failed**, 32 of 33, at C ABI 20 on 2026-11-06 and 19 on 2026-11-05 ([run](test-runs/2026-11-06-windows11-laptop-c-abi-20.md)): the generated-file check sees the checkout's CRLF line endings; generating from the committed header gives the committed file | n/a | n/a | n/a |
| Android (the AAR) and LogAndStream Capture | Android (emulator) | CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)) | – | – | – |
| | Windows (the app's JVM tests, the library built for Windows) | 84 passed, the check against the recorded sensor among them, 2026-11-14, with the binding at C ABI 23; the instrumented tests compile ([run](test-runs/2026-11-14-windows11-laptop-c-abi-23.md)). Earlier: 84 passed, the check against the recorded sensor among them, 2026-11-13, with logging and the event opt-in taken while streaming (#111) ([run](test-runs/2026-11-13-windows11-laptop-event-audio-gaps.md)). Earlier: 84 passed, the check against the recorded sensor among them, 2026-11-13, at C ABI 22 with the event markers and audio view ([run](test-runs/2026-11-13-windows11-laptop-c-abi-22.md)). Earlier: Capture's unit tests 70 passed, and its check against the recorded sensor 38 of 38, 2026-11-11 ([run](test-runs/2026-11-11-windows11-laptop-android-capture.md)) | n/a | n/a | n/a |
| | Android (a phone) | Not run 2026-11-11: the phone refused the install ([run](test-runs/2026-11-11-windows11-laptop-android-capture.md)) | – | – | – |

### Verisense

The matrix above is the Shimmer3 and Shimmer3R side. This is the Verisense side: what each
binding's Verisense tests replay or cover, and their latest result. **No binding has a Verisense
link yet, and no HIL runner covers a Verisense**, so nothing has run over a link. A dash means no
run's file shows the binding's Verisense tests running there.

The conformance set holds 30 Verisense traces (19 sessions, the session's operations and its
factory test report run among them from C ABI 23; 7 firmware updates; 4 factory reports) and 9
Verisense vector files (requests, received, payloads, operational configuration, data blocks, data
files, calibration, firmware update, and from C ABI 23 a host's utilities).

| Binding | Platform | What its Verisense tests replay or cover | No hardware | Over a link |
|---|---|---|---|---|
| Core (Rust) and the C ABI | Windows | the 17 `verisense_*` test targets: messages, payloads, the operational configuration, data blocks and logged files against the Java driver's output, the calibration blob and the firmware's seed, the second generation's default alignment, the firmware update, the session, the factory report, the utilities, the vectors and traces | passed, 434 of 434, 2026-11-10 ([run](test-runs/2026-11-10-windows11-laptop-verisense.md)) | – |
| | macOS, Linux | the same | – | – |
| WebAssembly | Windows (Node) | `conformance/run_traces.mjs`: the 9 vector files, and the 30 traces among every trace | passed, 9 of 9 vector files and every trace, 2026-11-14, at C ABI 23 ([run](test-runs/2026-11-14-windows11-laptop-c-abi-23.md)). Earlier: passed, 8 of 8 vector files and 21 of 21 traces, 2026-11-10 ([run](test-runs/2026-11-10-windows11-laptop-verisense.md)). Earlier, the vector files 8 of 8 at C ABI 20, 2026-11-06 ([run](test-runs/2026-11-06-windows11-laptop-c-abi-20.md)) | – |
| | Linux (Node) | the same | – | – |
| Java | Windows | `VerisenseTest`, `VerisenseVectorsTest` (the 9 vector files), `VerisenseSessionTest` (the session, its operations and the firmware update), `VerisenseUtilitiesTest`, and the 30 traces | passed, 9 of 9 vector files and every trace, 2026-11-14, at C ABI 23 ([run](test-runs/2026-11-14-windows11-laptop-c-abi-23.md)). Earlier: passed, 24 of 24 and 21 of 21 traces, 2026-11-10 ([run](test-runs/2026-11-10-windows11-laptop-verisense.md)) | – |
| | macOS, Linux | the same | – | – |
| Python | Windows | `test_verisense.py`, `test_verisense_vectors.py` (the 9 vector files), `test_verisense_session.py`, `test_verisense_operations.py`, and the 30 traces | passed, among 502, 2026-11-14, at C ABI 23 ([run](test-runs/2026-11-14-windows11-laptop-c-abi-23.md)). Earlier: passed, 42 of 42 (`-k verisense`), 2026-11-10 ([run](test-runs/2026-11-10-windows11-laptop-verisense.md)) | – |
| | macOS, Linux | the same | – | – |
| TypeScript | Windows (Node) | the two Verisense test files (`verisense`, and `verisenseVectors` over the 9 vector files), and the 30 traces | passed, among 445, 2026-11-14, at C ABI 23 ([run](test-runs/2026-11-14-windows11-laptop-c-abi-23.md)). Earlier: passed, 35 of 35, 2026-11-10 ([run](test-runs/2026-11-10-windows11-laptop-verisense.md)) | – |
| | Linux (Node) | the same | – | – |
| C# | Windows | the session and its operations, the firmware update, the calibration blob, the factory report and the utilities through the API, the `utilities` vectors through `VerisenseUtilities`, and the 30 traces; no other vector replay | passed, among 408, 2026-11-14, at C ABI 23 ([run](test-runs/2026-11-14-windows11-laptop-c-abi-23.md)). Earlier: passed, 25 of 25, 2026-11-10 ([run](test-runs/2026-11-10-windows11-laptop-verisense.md)) | – |
| | macOS | the same | – | – |
| React Native | iOS (Simulator) | the test mode: every trace and the Verisense vector files | ABI 21, 2026-11-11: 392 of 392, the Verisense files and traces among them ([run](test-runs/2026-11-11-macmini-m4-abi-21.md)). Earlier: ABI 19, 2026-11-06: 344 of 344, the Verisense files among them ([run](test-runs/2026-11-06-macmini-m4-abi-19.md)). Earlier, 305 of 305, all 6 vector files then, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-react-native.md)) | – |
| | Android (emulator) | the test mode, as on iOS | – | – |
| | Windows (Node, the package's tests) | the native module's functions against the core, with every trace and Verisense vector file | – (its 33 tests passed at C ABI 21, but that run does not count the Verisense part) | – |
| Swift | macOS, iOS | the API's and the trace replay's tests, and the vector files | ABI 23: not yet run, written on Windows ([run](test-runs/2026-11-14-windows11-laptop-c-abi-23.md)). ABI 21, 2026-11-11: once the binding compiled (fixed), 49 passed on macOS and 44 on the iOS Simulator, the Verisense session's and firmware update's among them ([run](test-runs/2026-11-11-macmini-m4-abi-21.md)) | – |
| Dart | macOS | `verisense_vectors_test.dart` (the 9 vector files), the 30 traces, and the session and its operations, the firmware update, the calibration blob, the factory report and the utilities through the API (`abi_20_and_21_test.dart`, `abi_23_test.dart`) | ABI 23: not yet run, written on Windows ([run](test-runs/2026-11-14-windows11-laptop-c-abi-23.md)). ABI 21: passed, 8 of 8 vector files, 21 of 21 traces and the API's 11 Verisense tests, 2026-11-11 ([run](test-runs/2026-11-11-macmini-m4-dart-abi-21.md)) | – |
| Android (the AAR) | Android (emulator) | `AndroidVerisenseVectorsTest`, instrumented | – | – |

### Known gaps found by a run

- **Fixed:** at C ABI 21 (`ea5f36b`), the Swift binding did not compile (a parameter named `internal` in `VerisenseSession.swift`, #91), and once it did its tests did not (`VerisenseWrite`'s and `VerisenseRecord`'s initializers). ([run](test-runs/2026-11-11-macmini-m4-abi-21.md))
- **Fixed:** Dart bound C ABI 19's calls, not 20's or 21's: its `native.dart` constant was set to 21 by hand, so the binding loaded the library and its tests passed, but CI's ffigen check would not ([run](test-runs/2026-11-11-macmini-m4-abi-21.md)). Brought up to 21, every trace and Verisense vector file replayed ([run](test-runs/2026-11-11-macmini-m4-dart-abi-21.md)).
- **Shimmer3R-2F31 (v1.01.025) over BLE does not acknowledge STOP_STREAMING, or stop the data-rate test, within 2 s,** at `main` as on 2026-11-05: Swift's `link.reconnect_loop`, `link.start_on_connected` and `link.data_rate` fail on it, while Shimmer3-BE69 passes them. It loses no samples. ([run](test-runs/2026-11-06-macmini-m4-hil-swift.md))

- **Fixed:** at C ABI 19 (`cf8bdff`), Swift and Flutter did not pass ([run](test-runs/2026-11-06-macmini-m4-abi-19.md)): the Swift binding's tests and `hil/swift-ble` did not compile, the tests' factory-test case predated #87, and Swift Capture's and Flutter Capture's trace copies were stale. All of it was fixed and rerun ([run](test-runs/2026-11-06-macmini-m4-abi-19-fixed.md)).
- **Fixed:** Dart's `native.dart` was at ABI 16, without the dock, the multi-slot base or C ABI 19's calls ([run](test-runs/2026-11-06-macmini-m4-abi-19.md)). Brought to 19, every trace replayed ([run](test-runs/2026-11-06-macmini-m4-dart-abi-19.md)).

- **2F31 BLE in-stream command timeouts:** `stream.in_stream_overlap` failed twice with no replies to three battery/status request pairs and no STOP_STREAMING ACK. The unit reconnected afterward at 256 Hz. [Physical checks](test-runs/2026-11-05-macmini-m4-hil-physical.md).
- **BE69 BLE rate-change stream loss (field-accepted with qualification):** physical `config.sampling_rate` failed the 1% missing-sample limit in two runs, at different rates (256 Hz: 15/1,283 missing; repeat at 512 Hz: 374/2,566 missing). All configuration writes completed and a fresh connection showed the original 256 Hz restored. The published [SwiftAPI BLE Throughput](https://github.com/ShimmerResearch/SwiftAPI/wiki/BLE-Throughput) results support accepting variable macOS BLE reception as a field performance characteristic, while the strict HIL test remains failed and the measurements are not directly comparable. [Physical checks](test-runs/2026-11-05-macmini-m4-hil-physical.md).
- **Intermittent physical BLE command failures at `e775604`:** 2F31 missed STOP_STREAMING ACKs in Chrome and Swift HIL, and Swift HIL’s data-rate test did not stop; BE69 once missed GET_INFOMEM@256 during a fresh Swift handshake. Later app checks passed. Cause open. [Physical checks](test-runs/2026-11-05-macmini-m4-hil-physical.md).
- **Intermittent quick BLE smoke failure on 2F31:** Python missed STOP_STREAMING ACK on both runs, even though the retried stream had 0 missing samples; Swift missed it once and then passed the complete smoke on retry. BE69 passed after a physical power cycle following its first reconnect handshake timeout. [Physical checks](test-runs/2026-11-05-macmini-m4-hil-physical.md).
- **2F31 reconnect-loop stop ACK:** Python, Swift and Dart failed repeated five-cycle reconnect HIL runs, but the failing cycle varied: Python cycle 4 then cycle 1; Swift cycle 1 then cycle 2; Dart cycle 1 then cycle 2. The completed streams had no missing samples. This isolates the observed failure to stopping/acknowledgement, not sample reception. [Physical checks](test-runs/2026-11-05-macmini-m4-hil-physical.md).
- **Python `Session.ble(BLEDevice)` across event loops:** passing a scan result from another loop failed on macOS; passing its UUID worked. [Physical checks](test-runs/2026-11-05-macmini-m4-hil-physical.md).

- **Fixed:** a Shimmer3 advertising its stock BLE name, `S3BLE-XXXX`, was not found by any binding's scanner ([run](test-runs/2026-11-05-macmini-m4-shimmer3-ble-name.md)). Every binding now applies `HOST.md`'s rule. It was seen working in Swift on a unit; the other bindings' tests pass, but none of them has met a unit ([run](test-runs/2026-11-05-macmini-m4-ble-scan-s3ble.md)).
- **Swift Capture's sampling rate chooser does not start at the device's rate** (51.2 Hz shown, 256 Hz set), and **the apps disagree on what the "Other" panel plots** (Swift: `Batt_Percentage`, `Event_Marker`; the web and React Native leave them out). [Run](test-runs/2026-11-05-macmini-m4-main-after-ble-fix.md).
- **A Shimmer3 (v1.01.009, RN4678) fails the handshake when reconnected straight after a session:** no ACK, or 0xFE for 0x25. Seen in Swift; the cause is open. [Run](test-runs/2026-11-05-macmini-m4-ble-scan-s3ble.md).
- **Fixed:** the Dart CI job failed at `dart analyze` (the nested Flutter packages) and at ffigen (the binding had no dock yet) ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)); fixed at ABI 19 ([run](test-runs/2026-11-06-macmini-m4-dart-abi-19.md)). At ABI 20 and 21 ffigen differed again, the binding left at ABI 19's calls, until it was brought up to 21 ([run](test-runs/2026-11-11-macmini-m4-dart-abi-21.md)).

### Claimed, with no run here yet

These are in READMEs, PRs or Jira, from before this file. They are worth a run that records them:

- **Java:** the capture app, live on macOS (DEV-1134's description).
- **Python:** Shimmer3 and Shimmer3R over BLE (bleak) and Bluetooth Classic, on Windows (DEV-1134).
- **Android:** the capture app on a phone (DEV-1134).
- **C#:** BLE on Windows (WinRT, #70).
- **React Native:** the test mode on an Android 16 emulator, at C ABI 16 (`typescript/react-native/README.md`).
- **The web page:** its HIL over Web Bluetooth (`typescript/examples/capture/README.md`), and the Swift HIL over CoreBluetooth (`hil/README.md`).

### HIL runners built, not yet run on a unit

Each keeps `hil/SPEC.md` and writes its report for `hil/record.py`; their offline checks pass
(`hil/README.md`, "The runners"), but none has met a unit, so no cell above claims them. The C#
(`hil/csharp`) and Java Classic (`hilClassic`) runners left this list on 2026-11-06, when they first
ran on Windows (the matrix above):

- **Swift:** `hil/swift-classic`, over Bluetooth Classic on macOS (written, not yet built).
- **Android:** the Capture app's `HilTest`, over BLE on a phone.
- **React Native:** the example app's HIL mode, over BLE on an Android phone.
- **Python:** `hil/base_hil.py`, a multi-slot base (Base6, Base15).
- **The web page:** `hil-serial.mjs`, over Web Serial: USB and a multi-slot base (run so far only on the recorded sensor, `--mock`).

## A run's file

A HIL run's file is written by `hil/record.py` from the runners' `report.json` files (`hil/README.md`,
"Recording a run"): `python hil/record.py --machine <a generic name> <report.json ...>`. It writes
the file in this format and prints the matrix cells to paste here. For any other run, write it by
hand:

```
# <what was run>

- **When:** <date>
- **Commit:** `<sha>` (<branch>)
- **Where:** <machine>, <OS and version>
- **Toolchains:** <the versions that matter>
- **Units:** <name, firmware>; or none

| What | Result |
|---|---|
| <the command, or what was done> | <passed with the counts, or failed and why> |

**Not run:** <what, and why>

## Findings
<what failed or surprised, and where it was taken up>
```
