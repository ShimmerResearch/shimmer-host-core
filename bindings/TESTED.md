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
| | Windows, Linux | Windows: passed, 2026-11-06, at C ABI 20 ([run](test-runs/2026-11-06-windows11-laptop-c-abi-20.md)); earlier at C ABI 19, 2026-11-05 ([run](test-runs/2026-11-05-windows11-laptop-c-abi-19.md)). Linux: passed, CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)) | n/a | n/a | n/a |
| Java | macOS | CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)). Not run 2026-11-05: no JDK | – | – | – |
| | Windows, Linux | Windows: passed, 2026-11-06, at C ABI 20 ([run](test-runs/2026-11-06-windows11-laptop-c-abi-20.md)); earlier at C ABI 19, 2026-11-05 ([run](test-runs/2026-11-05-windows11-laptop-c-abi-19.md)). Linux: CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)) | – | – | – |
| C# and Shimmer Capture (Avalonia) | macOS | passed on .NET 10, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)) | n/a: the BLE link is Windows-only | – | – |
| | Windows, Linux | Windows: passed, 2026-11-06, at C ABI 20 ([run](test-runs/2026-11-06-windows11-laptop-c-abi-20.md)); earlier at C ABI 19, 2026-11-05 ([run](test-runs/2026-11-05-windows11-laptop-c-abi-19.md)), Capture's tests and its UI test with it. Linux: – | – | – | – |
| Python and LogAndStream Capture | macOS | passed, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)) | – | – | – |
| | Windows, Linux | Windows: passed, 2026-11-06, at C ABI 20 ([run](test-runs/2026-11-06-windows11-laptop-c-abi-20.md)); earlier at C ABI 19, 2026-11-05 ([run](test-runs/2026-11-05-windows11-laptop-c-abi-19.md)), Capture's tests with it. Linux: CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)) | – | – | – |
| Swift and Shimmer Capture (SwiftUI) | macOS | **failed**, 2026-11-05: the ABI test still asserts 16; passes once fixed ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)). Capture's check on the recorded sensor, 38 of 38, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-swift-capture.md)) | Capture's check on Shimmer3R-2F31 (v1.01.025, 256 Hz), 20 of 20, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-swift-capture.md)). On Shimmer3-BE69 (v1.01.009), once it was found by its stock BLE name: 19 of 20, a reconnection's handshake failing, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-ble-scan-s3ble.md)). On main (`a7ae467`), the window: BE69 listed, connected (MTU 160) and streamed at 256 Hz, 0 missing, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-main-after-ble-fix.md)) | – | – |
| | iOS | the binding's tests on the Simulator, passed, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)) | – | n/a | n/a |
| Dart | macOS | tests passed, 2026-11-05; the CI job **fails** (analyze, ffigen) ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)) | n/a | n/a | n/a |
| Flutter: the BLE link and Shimmer Capture | macOS | passed, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-macos-ci.md)) | – | n/a | n/a |
| | Linux, Windows, iOS, Android | – | – | n/a | n/a |
| TypeScript, WebAssembly | Linux (Node) | CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)) | n/a | n/a | n/a |
| | Windows (Node) | passed, 2026-11-06, at C ABI 20: the tests and every trace replayed ([run](test-runs/2026-11-06-windows11-laptop-c-abi-20.md)); earlier at C ABI 19, 2026-11-05 ([run](test-runs/2026-11-05-windows11-laptop-c-abi-19.md)) | n/a | n/a | n/a |
| Shimmer Capture (Rust), the web page | Linux (Chrome) | CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)) | – | – | – |
| | macOS (Chrome) | – | – | – | – |
| React Native and Shimmer Capture | iOS (Simulator) | passed, 305 of 305, 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-react-native.md)) | n/a: no Bluetooth there | n/a | n/a |
| | macOS ("Designed for iPad") | – | one unit, most likely Shimmer3R-2F31 (not written down): scan, connect, stream, the delay flat; 2026-11-05 ([run](test-runs/2026-11-05-macmini-m4-react-native.md)) | n/a | n/a |
| | iOS (a device), Android | – | – | n/a | – |
| | Windows (Node, the package's tests) | **failed**, 22 of 23, 2026-11-06, at C ABI 20, as at C ABI 19 on 2026-11-05 ([run](test-runs/2026-11-06-windows11-laptop-c-abi-20.md)): the generated-file check sees the checkout's CRLF line endings; generating from the committed header gives the committed file ([run](test-runs/2026-11-05-windows11-laptop-c-abi-19.md)) | n/a | n/a | n/a |
| Android (the AAR) and LogAndStream Capture | Android (emulator) | CI 2026-11-03 ([run](test-runs/2026-11-03-github-ci-main.md)) | – | – | – |

### Known gaps found by a run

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
