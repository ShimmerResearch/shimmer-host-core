# What has been tested, where

The bindings and their apps run on many platforms and links, and are tested from more than one
machine and session. This file is where a result is kept, so the next session, on any PC, can see
what has run and what has not without working it out again.

- **The matrix** below says, for each binding or app on each platform, the latest result over each
  kind of link, and links to the run behind it.
- **A run** is normally a file in `test-runs/`, one per sitting: `<date>-<machine>-<what>.md`. It records
  when and at which commit, the machine and its OS, the toolchains, the units with their firmware,
  the commands, and the results with their counts. It also records what was not run, and why.

A file per run means two sessions or two PCs never edit the same lines. The matrix is the one shared
part: update its cells in the same change as the run. The 2026-11-05 macOS physical checks are
recorded below in this file, at the tester’s request; their matrix cells link to that section.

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
| | Windows, Linux | Windows: passed, 2026-11-05, on #87's branch ([run](test-runs/2026-11-05-windows11-laptop-c-abi-19.md)). Linux: passed, CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)) | n/a | n/a | n/a |
| Java | macOS | CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)). Not run 2026-11-05: no JDK | – | – | 2F31 physical DockProtocol reads and RTC configuration write/read-back/restore passed, 2026-11-05 ([run](#macos-physical-checks-2026-11-05)) |
| | Windows, Linux | Windows: passed, 2026-11-05, on #87's branch ([run](test-runs/2026-11-05-windows11-laptop-c-abi-19.md)). Linux: CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)) | – | – | – |
| C# and Shimmer Capture (Avalonia) | macOS | passed on .NET 10, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)) | n/a: the BLE link is Windows-only | – | C# binding: 2F31 physical reads and configuration write/read-back/restore passed; Capture app has no USB option, 2026-11-05 ([run](#macos-physical-checks-2026-11-05)) |
| | Windows, Linux | Windows: passed, 2026-11-05, on #87's branch ([run](test-runs/2026-11-05-windows11-laptop-c-abi-19.md)), Capture's tests and its UI test with it. Linux: – | Windows BE69 baseline passed; 2F31 passed on rerun with USB unplugged after its first run failed only at SD free-space, 2026-11-06 ([run](#windows-physical-checks-2026-11-06)) | – | – |
| Python and LogAndStream Capture | macOS | passed, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)) | Quick smoke retry: BE69 passed stream/stop/reconnect; 2F31 streamed with 0 loss but again missed STOP_STREAMING ACK. Five-cycle reconnect on 2F31: failed on cycle 4, repeat failed on cycle 1. Earlier: both passed physical smoke checks and rate writes/restoration; BE69 exceeded strict 1% loss twice, field-accepted with a macOS BLE reception qualification; overlap HIL: BE69 passed, 2F31 command timeouts twice ([run](#macos-physical-checks-2026-11-05)) | – | 2F31: physical dock reads and configuration write/read-back/restore passed, 2026-11-05 ([run](#macos-physical-checks-2026-11-05)) |
| | Windows, Linux | Windows: passed, 2026-11-05, on #87's branch ([run](test-runs/2026-11-05-windows11-laptop-c-abi-19.md)), Capture's tests with it. Linux: CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)) | Windows 2F31 and BE69 quick smoke and five-cycle reconnect passed, 2026-11-06 ([run](#windows-physical-checks-2026-11-06)) | Windows 2F31 and BE69 idle-start, rest stream and five-cycle reconnect passed, 2026-11-06 ([run](#windows-physical-checks-2026-11-06)) | – |
| Swift and Shimmer Capture (SwiftUI) | macOS | **failed**, 2026-11-05: the ABI test still asserts 16; passes once fixed ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)). Capture's check on the recorded sensor, 38 of 38, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-swift-capture.md)) | Quick smoke: after BE69 power cycle, both units passed stream/stop/reconnect. Five-cycle reconnect on 2F31 failed on cycle 1, repeat on cycle 2. Earlier: Capture check on 2F31, 20/20; BE69 19/20 after reconnect handshake fail; main build on BE69 streamed 256 Hz with 0 missing; at `e775604` Capture passed on both while HIL saw intermittent command failures ([run](#macos-physical-checks-2026-11-05), [BE69 scan](test-runs/2026-11-05-macmini-m4-ble-scan-s3ble.md), [main run](test-runs/2026-11-05-macmini-m4-main-after-ble-fix.md)) | – | Swift binding: 2F31 physical reads and configuration write/read-back/restore passed; Capture app has no USB link, 2026-11-05 ([run](#macos-physical-checks-2026-11-05)) |
| | iOS | the binding's tests on the Simulator, passed, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)) | – | n/a | n/a |
| Dart | macOS | tests passed, 2026-11-05; the CI job **fails** (analyze, ffigen) ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)) | n/a | n/a | n/a |
| Flutter: the BLE link and Shimmer Capture | macOS | passed, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)) | Automated HIL: BE69 quick smoke and five-cycle reconnect passed; 2F31 quick smoke passed, but reconnect failed on cycle 1 and its repeat on cycle 2. Earlier manual checks passed on both units, 2026-11-05–06 ([run](#macos-physical-checks-2026-11-05)) | n/a | n/a |
| | Linux, Windows, iOS, Android | – | – | n/a | n/a |
| TypeScript, WebAssembly | Linux (Node) | CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)) | n/a | n/a | n/a |
| | Windows (Node) | build, typecheck and tests passed, 2026-11-06 ([run](#windows-physical-checks-2026-11-06)). Earlier: passed on #87's branch, the tests and every trace replayed, 2026-11-05 ([run](test-runs/2026-11-05-windows11-laptop-c-abi-19.md)) | n/a | n/a | n/a |
| Shimmer Capture (Rust), the web page | Linux (Chrome) | CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)) | – | – | – |
| | macOS (Chrome) | 27/27 recorded-sensor checks passed, 2026-11-05 ([run](#macos-physical-checks-2026-11-05)) | BE69: 6/6 passed; 2F31: one intermittent stop ACK timeout, then two 6/6 repeats, 2026-11-05 ([run](#macos-physical-checks-2026-11-05)) | – | 2F31: physical reads and configuration write/read-back/restore passed, 2026-11-05 ([run](#macos-physical-checks-2026-11-05)) |
| | Windows (Chrome) | – | 2F31 quick smoke passed; reconnect failed on cycle 3 handshake then passed on rerun. BE69 quick smoke passed; reconnect cycle 5 lost 154 samples then all five passed on rerun, 2026-11-06 ([run](#windows-physical-checks-2026-11-06)) | – | – |
| React Native and Shimmer Capture | iOS (Simulator) | passed, 305 of 305, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-react-native.md)) | n/a: no Bluetooth there | n/a | n/a |
| | macOS ("Designed for iPad") | – | one unit, most likely Shimmer3R-2F31 (not written down): scan, connect, stream, the delay flat; 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-react-native.md)) | n/a | n/a |
| | iOS (a device), Android | – | – | n/a | – |
| | Windows (Node, the package's tests) | **failed**, 22 of 23, 2026-11-05, on #87's branch: the generated-file check sees the checkout's CRLF line endings; generating from the committed header gives the committed file ([run](test-runs/2026-11-05-windows11-laptop-c-abi-19.md)) | n/a | n/a | n/a |
| Android (the AAR) and LogAndStream Capture | Android (emulator) | CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)) | – | – | – |

### Windows physical checks, 2026-11-06

- **Commits:** initial implementation runs at `8eb8d52d060566340cc6f3d6db51956b62c5e37d` (`codex/hil-usb-physical-windows`, dirty with the TypeScript HIL implementation under test); later BE69 and C# reruns at `02639f6f08ed2606fcaed97f7b06fd79764152f7` (`codex/hil-usb-physical`).
- **Where:** a laptop (Intel Core i7-12700H), Windows 11 build 26200.9711 (25H2).
- **Tools:** Chrome 157.0.8103.38; Node 24.16.0, npm 11.13.0, TypeScript 5.9; .NET SDK 10.0.301; Python 3.14.5, pytest 9.1.1, bleak 3.0.2, pyserial 3.5.
- **Units:** Shimmer3R-2F31-BLE, GSR+ (SR48-8-1), LogAndStream v1.01.025, 256 Hz, CYW20820 v01.04.16.16, paired on COM32; Shimmer3-BE69 (`S3BLE-BE69`), ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.009, 256 Hz, RN4678 v1.23, paired on COM25. BE69 was unavailable during the initial scan and advertised later for the follow-up runs.

| Physical run | Result |
|---|---|
| TypeScript build and checks: `npm run build`, `npm run typecheck`, `npm test`, and `node --check examples/capture/hil.mjs` | Passed. The package test run passed all 310 tests. The native Rust build initially failed because this Visual Studio installation has only the OneCore C runtime library directory; rebuilding with that installed library directory and Windows SDK libraries passed. The WebAssembly release build passed. |
| Browser HIL implementation validation, before the missing-sample snapshot fix | Invalid run retained: `smoke.quick` printed `undefined missing`; `link.reconnect_loop` reported wall-clock rate failures on cycles 1 and 4. The raw report is `hil/out/20261106-024756-web/report.json`. The runner was fixed to take missing count, median device-timestamp rate, host arrival silence and calibrated accel from `StreamFigures`; this run is not accepted as evidence. |
| Chrome Web Bluetooth `smoke.quick,link.reconnect_loop` on 2F31 | Corrected run: smoke passed with battery 4.15 V, 2,558 samples, 0 missing, 256.000 Hz, 113 ms longest silence, accel 9.92 m/s², clean stop and reconnect. Reconnect cycles 1 and 2 streamed with 0 missing, then cycle 3 failed its fresh handshake after Chrome reported a disconnected GATT server and the retry did not finish within 60 s. Report: `hil/out/20261106-025158-web/report.json`. |
| Chrome Web Bluetooth `link.reconnect_loop` rerun on 2F31 | Passed all five cycles. Each 5 s stream had 0 missing samples at 256.000 Hz; longest silence was 61–116 ms and accel 9.92 m/s². Report: `hil/out/20261106-025333-web/report.json`. The earlier handshake failure remains recorded. |
| C# Capture BLE baseline on 2F31 | The first attempt failed before hardware because an ABI 3 DLL from another checkout had been copied in; this invalid setup run is retained here. After building the branch's ABI 18 DLL, the run connected and passed battery/status, 3 s stream (726 samples, 0 missing), CSV recording, stop, configuration/calibration/names, 54.88 KiB/s data-rate test (0 missing packets, 0 dropped bytes), module/MAC/clock/drift, disconnect and reconnect. It **failed overall** because firmware refused SD free-space while status said USB plugged in. No configuration was written. |
| Python BLE `smoke.quick` and `link.reconnect_loop` on 2F31 | Passed both. Smoke: battery 4.17 V; 2,515 samples, 0 missing, 256.000 Hz, 29 ms longest silence, accel 9.92 m/s²; stop and reconnect READY. All five reconnect cycles connected, streamed 5 s and closed. Report: `hil/out/20261106-105624/report.json`. |
| Python Bluetooth Classic `classic.idle_start`, `stream.rest` and `link.reconnect_loop` on 2F31 | Passed all three through COM32. START_STREAMING after 40 s idle took 62 ms. The 20 s stream delivered 5,092 samples, 0 missing, 256.000 Hz, 65 ms longest silence and accel 9.92 m/s². All five reconnect cycles passed. Report: `hil/out/20261106-105837/report.json`. |
| Chrome Web Bluetooth `smoke.quick,link.reconnect_loop` on BE69 | Smoke passed: battery 4.15 V; 2,562 samples, 0 missing, 256.000 Hz, 236 ms longest silence, accel 9.62 m/s², clean stop and reconnect. Reconnect cycles 1–4 had 0 missing; cycle 5 failed with 154 missing of 1,309 due (11.76%). Report: `hil/out/20261106-044742-web/report.json`. |
| Chrome Web Bluetooth `link.reconnect_loop` rerun on BE69 | Passed all five cycles. Every stream had 0 missing samples at 256.000 Hz; longest silence was 119–178 ms and accel 9.62 m/s². Report: `hil/out/20261106-044916-web/report.json`. The first run's cycle-5 loss remains recorded. |
| C# Capture BLE baseline on BE69, then 2F31 rerun | Both passed. BE69: 756 samples with 0 missing, 15.11 KiB/s data-rate test with 0 missing packets and 0 dropped bytes, configuration/calibration/names/module/MAC/clock/drift, disconnect and reconnect all passed; SD transfer was correctly not sent because Shimmer3 firmware does not support it. 2F31, now with USB unplugged: 729 samples with 0 missing, SD free-space and root listing passed, 55.95 KiB/s with 0 missing packets and 0 dropped bytes, and every remaining check including reconnect passed. This resolves the earlier C# baseline failure, while retaining it above. |
| Python BLE `smoke.quick` and `link.reconnect_loop` on BE69 | Passed both. The unit initially did not answer for 40 s and the HIL ran the smoke again once it answered: battery 4.14 V; 2,563 samples, 0 missing, 256.000 Hz, 75 ms longest silence, accel 9.61 m/s²; stop and reconnect READY. All five reconnect cycles passed. Report: `hil/out/20261106-125048/report.json`. |
| Python Bluetooth Classic `classic.idle_start`, `stream.rest` and `link.reconnect_loop` on BE69 | Passed all three through COM25. START_STREAMING after 40 s idle took 58 ms. The 20 s stream delivered 5,121 samples, 0 missing, 256.000 Hz, 296 ms longest silence and accel 9.61 m/s². All five reconnect cycles passed. Report: `hil/out/20261106-125355/report.json`. |

**Not run:** Flutter Windows HIL: the project contains a Windows target and documents Windows BLE support, but Flutter is not installed or on this machine's `PATH`. Android and React Native physical HIL need mobile devices; none was available. Java has no BLE transport. No soak, rollover, configuration writes or SD writes were run.

### macOS physical checks, 2026-11-05

- **Commit:** `e775604dbeda421b791a82c6182ff6f8e1f2399b` (main, clean tree during the initial physical checks). The later USB HIL runners ran on `codex/hil-usb-physical`.
- **Where:** Mac mini (Apple M4), macOS 26.6.2.
- **Tools:** Chrome 156.0.8078.80; Python 3.14.6 with bleak 3.0.2; Swift 6.3.3; Flutter macOS debug app. The Flutter release build did not complete: its Dart snapshotter exited `-9`.
- **Units:** Shimmer3R-2F31-BLE, GSR+ (SR48-8-1), LogAndStream v1.01.025; Shimmer3-BE69 (`S3BLE-BE69` in Flutter), ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.009. Both were configured at 256 Hz. The USB port identified itself as “Shimmer 2F31.”

| Physical run | Result |
|---|---|
| Chrome Capture Web Bluetooth, `hil.mjs --unit … --seconds 10` on each unit | BE69: 6/6 passed, including stop, throughput and reconnect. 2F31: 4/6 passed initially; STOP_STREAMING lacked an ACK within 2 s, so throughput was blocked; reconnect passed. Two later repeats passed 6/6 each, one with a captured `20` stop write and `FF F4` ACK 22.4 ms later. |
| Python `Session.ble` with each unit’s macOS Bluetooth UUID | Both passed connect, battery/status, in-stream reads, 10 s stream, stop, 5 s throughput and reconnect. 2F31: 2,548 samples, 0 missing; 26.83 KiB/s. BE69: 2,585 samples, 1 missing (0.04%); 6.74 KiB/s. Passing a discovered `BLEDevice` object from a separate event loop failed before connection; the documented UUID form worked. |
| Swift `hil/swift-ble/run.sh --items stream.rest,stream.in_stream,link.data_rate,link.reconnect_loop` on both units | 2F31: 20 s rest stream passed (5,090 samples, none missing) and in-stream battery/status passed; data-rate test did not stop within 2 s, with data still arriving; reconnect loop failed on cycle 1 when STOP_STREAMING had no ACK within 2 s. BE69: 20 s rest stream passed (5,113 samples, none missing); one in-stream test failed during handshake, no ACK to GET_INFOMEM@256 within 5 s; throughput passed at 6.72 KiB/s; all five reconnect cycles passed. |
| Swift Capture `build-app.sh --check` on both physical units | Both passed the app’s non-writing check: connect, battery/status, 10 s stream and CSV, stop, configuration/calibration/names/SD reads, throughput, module/clock reads, drift and reconnect. 2F31: 2,522 samples, none missing; 20.77 KiB/s. BE69: 2,534 samples, none missing; 4.61 KiB/s. |
| Flutter Capture macOS debug app, manual BLE check | Scanned both units. 2F31: READY, 4,575 streamed samples at 256 Hz, none missing, stop returned READY, throughput 28.92 KiB/s with no missing packets. BE69: READY, 4,268 streamed samples, none missing, stop returned READY, throughput 6.68 KiB/s with no missing packets. Both disconnected. |
| Dart/Flutter BLE HIL `smoke.quick,link.reconnect_loop` on both units, 2026-11-05–06 | BE69 passed both items: the 10 s smoke received 2,534 samples with none missing at 256.000 Hz, and all five fresh-link cycles received 1,246 samples with none missing. 2F31 passed the smoke with 2,512 samples, none missing, stop and reconnect READY. Its reconnect loop then streamed cycle 1 cleanly (1,228 samples, none missing) but missed the STOP_STREAMING ACK; a repeat completed cycle 1 and failed the same way on cycle 2 after another clean 1,229-sample stream. Reports: `hil/out/20261105-163231-dart/report.json`, `hil/out/20261106-102929-dart/report.json`, `hil/out/20261106-103022-dart/report.json`. |
| Python Capture `--check usb:<Shimmer 2F31 port>` | Passed physical USB dock identity, battery, clock, Bluetooth module, configuration read (26 settings, 13 sensors), 3-point clock drift and disconnect. No write steps ran on the real unit. |
| Python Capture USB configuration write/read-back/restore on 2F31 | Toggled `rtc_error_leds` from 1 to 0 and back. Both writes reported complete and read back the requested setting with no other writable byte changed. A fresh USB connection confirmed the original setting and all writable configuration bytes restored. Firmware set its own configuration-file flag (byte 230 bit 0) from 0 to 1 on the first write; the protocol explicitly excludes this firmware-owned bit from write comparisons. |
| Opt-in `hil/test_usb_config.py` on 2F31, branch `codex/hil-usb-physical` | `HIL_USB_PORT=<Shimmer 2F31 port> bindings/python/.venv/bin/python -m pytest hil/test_usb_config.py -q`: 1 passed. The same reversible setting write, read-back, restore, and fresh reconnect check passed with the reusable test. With `HIL_USB_PORT` unset: 1 skipped, so an ordinary HIL run does not write to USB hardware. |
| Chrome Capture, physical USB via Web Serial | Selected “Shimmer 2F31”; READY with the correct firmware and 256 Hz rate. Battery, clock, Bluetooth module, names and configuration read; the stream controls were correctly disabled for USB. Disconnected with no error. |
| Chrome Capture USB configuration write/read-back/restore on 2F31 | In the Configure tab, changed `RTC Error LEDs` from On to Off (one byte changed). Chrome reported `1 of 1 configuration chunk(s) written and read back`; its setting showed Off with no pending changes. Changed it back to On; Chrome again reported one chunk written and read back. After disconnect and a fresh USB connection, the setting showed On at 256 Hz with no pending changes. Disconnected cleanly. A separate read-only Python USB connection compared all 384 configuration bytes with the saved pre-write snapshot: only byte 230 bit 0 differed, the firmware-owned configuration-file flag already set by the earlier Python write test. |
| C# binding `hil/csharp-usb` on 2F31 | Read-only run passed dock handshake, battery, clock, Bluetooth module and 384-byte configuration read. Opt-in `--write` run passed `rtc_error_leds` toggle, write/read-back, restore and another configuration read; each write reported 1 of 1 chunk complete. A separate read-only Python USB connection again found all 384 bytes equal to the pre-write snapshot except byte 230 bit 0, the firmware-owned flag. The C# Capture app itself has no USB connection path, so this result covers the binding only. |
| Swift binding `hil/swift-usb` on 2F31 | Read-only run passed dock handshake, battery, clock, Bluetooth module and 384-byte configuration read. Opt-in `--write` run passed `rtc_error_leds` toggle, write/read-back, restore and another configuration read; each write reported 1 of 1 chunk complete. A separate read-only Python USB connection found all 384 bytes equal to the pre-write snapshot except byte 230 bit 0, the firmware-owned flag. Swift Capture has no USB link, so this result covers the binding only. |
| Java binding `hilUsb` Gradle task on 2F31 | Read-only run passed dock identity, battery, clock, Bluetooth module and 384-byte configuration reads. Opt-in `--write` run passed `rtc_error_leds` toggle, read-back, restore and fresh configuration read; both writes reported complete. A separate fresh Java process repeated the read checks successfully after restoration. Java currently has no BLE transport, so this covers its USB DockProtocol. |
| Python BLE `hil/test_config.py` on both units, then BE69 repeat | `pytest hil/test_config.py --rig <macOS BLE rig> --transport ble`, then `--unit s3-be69`, with no known-issue skips: 2F31 passed 51.2, 256 and 512 Hz, each 5 s stream with 0 missing samples; the original 256 Hz was restored. BE69 completed all rate writes, streams and restoration in both runs, but failed the 1% stream-loss limit: first run 15 missing at 256 Hz (1.17%), repeat 374 missing at 512 Hz (14.58%). BE69 had 0 missing at 51.2 Hz in both runs, at 512 Hz in the first run, and at 256 Hz in the repeat. Fresh BLE connections confirmed both units at 256 Hz. The BE69 configuration write did not make it unresponsive in these two runs; the observed failure was variable stream loss. For field acceptance, the rate writes and restoration pass and the packet reception is accepted with a qualification: the [SwiftAPI BLE Throughput measurements](https://github.com/ShimmerResearch/SwiftAPI/wiki/BLE-Throughput) show widely varying Shimmer3 reception on macOS at 256 and 512 Hz. That page used different firmware, sensor configurations, packet sizes and Macs, so it is context rather than a matching baseline; the automated HIL verdict remains failed under its 1% rule. |
| Python BLE `hil/test_in_stream_overlap.py` on both units, then 2F31 repeat | BE69 passed three rounds of battery and status asked together during a 20 s stream: 5,134 samples, 1 missing (0.02%) near a reply, as the test permits for this firmware. 2F31 failed twice: in each run all three pairs of in-stream reads timed out after 2 s and STOP_STREAMING had no ACK within 2 s; the protocol failed. Afterward 2F31 reconnected at 256 Hz. BE69 was absent from one 15 s scan, appeared on the next 8 s scan, and then connected at 256 Hz. |
| Quick BLE smoke, Python and Swift (`smoke.quick`) on both units; then post-power-cycle retries | Initial Swift run: 2F31 missed STOP_STREAMING ACK; BE69 streamed cleanly (2,555 samples, 0 missing) but immediate reconnect missed GET_SHIMMER_VERSION. Python then reproduced the 2F31 timeout and got no BE69 response for 180 s. After a BE69 power cycle, Swift passed both: BE69 2,555 samples, 0 missing, 118 ms longest silence, 9.86 m/s² accel; 2F31 2,519 samples, 0 missing, 57 ms silence, 9.90 m/s² accel; both stopped and reconnected READY. Python retry: BE69 passed the same stream/stop/reconnect checks; 2F31 received 3,026 samples with no loss but again missed STOP_STREAMING ACK within 2 s. Reports: `hil/out/20261105-155920-python/report.json`, `hil/out/20261105-160920-python/report.json`, `hil/out/20261105-155352-swift/report.json`, `hil/out/20261105-160741-swift/report.json`, `hil/out/20261105-160820-swift/report.json`. |
| Python `hil/test_reconnect.py` and Swift `link.reconnect_loop` on 2F31; both repeated | Python first run: cycles 1–3 each streamed 5 s with 0 missing, cycle 4 failed STOP_STREAMING ACK; repeat failed on cycle 1. Swift first run failed STOP_STREAMING ACK on cycle 1; repeat completed cycle 1 with 1,237 samples, 0 missing, then failed on cycle 2. Every failure was a missing stop ACK within 2 s. Reports: `hil/out/20261105-1620-python-reconnect/report.json`, `hil/out/20261105-1625-python-reconnect-repeat/report.json`, `hil/out/20261105-161359-swift/report.json`, `hil/out/20261105-161435-swift/report.json`. |

**Not run:** physical Bluetooth Classic (out of scope on macOS), a Shimmer3 dock, C# Capture's USB UI and Swift Capture's USB link (not implemented), iOS/Android hardware, extended soak, or calibration/SD writes on a real unit. The USB protocol cannot stream. The original Chrome stop failure remains an observed failure despite the passing repeats; no production fix was made.

### Known gaps found by a run

- **2F31 BLE in-stream command timeouts:** `stream.in_stream_overlap` failed twice with no replies to three battery/status request pairs and no STOP_STREAMING ACK. The unit reconnected afterward at 256 Hz. [Physical checks](#macos-physical-checks-2026-11-05).
- **BE69 BLE rate-change stream loss (field-accepted with qualification):** physical `config.sampling_rate` failed the 1% missing-sample limit in two runs, at different rates (256 Hz: 15/1,283 missing; repeat at 512 Hz: 374/2,566 missing). All configuration writes completed and a fresh connection showed the original 256 Hz restored. The published [SwiftAPI BLE Throughput](https://github.com/ShimmerResearch/SwiftAPI/wiki/BLE-Throughput) results support accepting variable macOS BLE reception as a field performance characteristic, while the strict HIL test remains failed and the measurements are not directly comparable. [Physical checks](#macos-physical-checks-2026-11-05).
- **Intermittent physical BLE command failures at `e775604`:** 2F31 missed STOP_STREAMING ACKs in Chrome and Swift HIL, and Swift HIL’s data-rate test did not stop; BE69 once missed GET_INFOMEM@256 during a fresh Swift handshake. Later app checks passed. Cause open. [Physical checks](#macos-physical-checks-2026-11-05).
- **Intermittent quick BLE smoke failure on 2F31:** Python missed STOP_STREAMING ACK on both runs, even though the retried stream had 0 missing samples; Swift missed it once and then passed the complete smoke on retry. BE69 passed after a physical power cycle following its first reconnect handshake timeout. [Physical checks](#macos-physical-checks-2026-11-05).
- **2F31 reconnect-loop stop ACK:** Python, Swift and Dart failed repeated five-cycle reconnect HIL runs, but the failing cycle varied: Python cycle 4 then cycle 1; Swift cycle 1 then cycle 2; Dart cycle 1 then cycle 2. The completed streams had no missing samples. This isolates the observed failure to stopping/acknowledgement, not sample reception. [Physical checks](#macos-physical-checks-2026-11-05).
- **Python `Session.ble(BLEDevice)` across event loops:** passing a scan result from another loop failed on macOS; passing its UUID worked. [Physical checks](#macos-physical-checks-2026-11-05).

- **Fixed:** a Shimmer3 advertising its stock BLE name, `S3BLE-XXXX`, was not found by any binding's scanner ([run](test-runs/2026-11-05-macmini-m4-shimmer3-ble-name.md)). Every binding now applies `HOST.md`'s rule. It was seen working in Swift on a unit; the other bindings' tests pass, but none of them has met a unit ([run](test-runs/2026-11-05-macmini-m4-ble-scan-s3ble.md)).
- **Swift Capture's sampling rate chooser does not start at the device's rate** (51.2 Hz shown, 256 Hz set), and **the apps disagree on what the "Other" panel plots** (Swift: `Batt_Percentage`, `Event_Marker`; the web and React Native leave them out). [Run](test-runs/2026-11-05-macmini-m4-main-after-ble-fix.md).
- **A Shimmer3 (v1.01.009, RN4678) fails the handshake when reconnected straight after a session:** no ACK, or 0xFE for 0x25. Seen in Swift; the cause is open. [Run](test-runs/2026-11-05-macmini-m4-ble-scan-s3ble.md).
- **The Dart CI job fails** at `dart analyze` (the nested Flutter packages) and at ffigen (the binding has no dock yet). [Run](test-runs/2026-11-05-macmini-m4-macos-ci.md).

### Claimed, with no run here yet

These are in READMEs, PRs or Jira, from before this file. They are worth a run that records them:

- **Java:** the capture app, live on macOS (DEV-1134's description).
- **Python:** Shimmer3 and Shimmer3R over BLE (bleak) and Bluetooth Classic, on Windows (DEV-1134).
- **Android:** the capture app on a phone (DEV-1134).
- **C#:** BLE on Windows (WinRT, #70).
- **React Native:** the test mode on an Android 16 emulator, at C ABI 16 (`typescript/react-native/README.md`).
- **The web page:** its HIL over Web Bluetooth (`typescript/examples/capture/README.md`), and the Swift HIL over CoreBluetooth (`hil/README.md`).

## A run's file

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
