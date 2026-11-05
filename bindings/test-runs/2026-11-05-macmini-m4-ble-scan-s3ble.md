# Finding a Shimmer3 by its stock BLE name: the fix in every binding, and on a unit

- **When:** 2026-11-05
- **Commit:** the change that adds this file, on `6b4b3a3`
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:**
  - Rust 1.99.0, Xcode 26.6 (Swift 6.3.3)
  - .NET 10.0.403, run with `DOTNET_ROLL_FORWARD=Major` (CI uses 8.0)
  - Python 3.13.14
  - Dart 3.13.7, Flutter 3.47.9, Node 26.13.0
- **Units:**
  - `Shimmer3-BE69`: ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.009, RN4678 V1.23. It advertises `S3BLE-BE69`; its device name is `Shimmer3-BE69`.
  - `Shimmer3R-86F8-BLE` was seen advertising, but not connected.

The rule, now in `bindings/HOST.md` ("Finding a Shimmer over BLE"):
- **A device is a Shimmer** if either of its names starts with `Shimmer` or `S3BLE`, or if it advertises the Shimmer3R's serial service.
- **A scan lists it** under its device name, else under its advertised name.
- **A link asked for a name** matches either name.

## The bindings' tests

| Binding | Command | Result |
|---|---|---|
| Swift | `swift test` | 33 passed, 5 of them new (`ShimmerLogAndStreamBLETests`) |
| Swift Capture | `swift build -c release --product shimmer-capture` | builds |
| C# | `dotnet test tests/ShimmerResearch.LogAndStream.Tests` | 264 passed, 5 of them new (`ShimmerNamesTests`) |
| C# | `dotnet build src/ShimmerResearch.LogAndStream.Ble -f net8.0-windows10.0.22621.0` (`WinRtBle`) | builds. It was not run: that needs Windows |
| C# Capture | `dotnet test examples/Capture/ShimmerCapture.Tests` | 14 passed |
| Python | `pytest -q` | 317 passed, 5 of them new |
| Python Capture | `examples/capture --self-test`, off-screen | passed |
| Dart | `dart analyze --fatal-infos lib test hook tool`, `dart test` | no issues; 233 passed, 5 of them new (`shimmer_names_test.dart`) |
| Flutter | the BLE link: `flutter analyze`. Shimmer Capture: `flutter analyze`, `flutter test` | no issues; passed |
| TypeScript | `npm test`, `npm run build` | 286 passed; builds |
| React Native | `npm test`; the example's `tsc` | 23 passed, 1 of them new; typechecks |
| Java and Android | `ShimmerNames` and `ShimmerNamesTest`, and Capture's scan | **not run:** this Mac has no JDK |

## On the unit: Swift Capture's check (`build-app.sh --check Shimmer3-BE69`)

| Run | Result |
|---|---|
| 1 | **failed:** "timed out waiting for a device named Shimmer3-BE69". A 15 s scan straight after it found the unit advertising, under both names. At the time, an older Swift Capture window, built without the fix, was also running. The cause is not established |
| 2, after quitting that window | **19 of 20 passed.** The failure was the last step, below |
| 3 | **failed:** the link opened (the unit was found), but the handshake got "expected response 0x25 to GET_SHIMMER_VERSION, got 0xFE" |

Run 2's 19 passing steps:
- **connect and handshake:** passed
- **battery and status:** read
- **the stream:** 10 s at 256 Hz, 2,534 samples, 0 missing, reception 100 %. Recorded to CSV and checked
- **the configuration:** 37 settings, 15 sensors, no problems
- **the calibrations:** 10, all the unit's own
- **the names:** read, `Shimmer3`, `S3BLE`, `Shimmer`, `Shimmer Research Ltd.`
- **the SD card:** correctly refused ("a Shimmer3 has no SD file transfer")
- **the data-rate test:** 4.83 KiB/s, 4,960 packets, 0 missing
- **the Bluetooth module:** RN4678 V1.23
- **the MAC:** read
- **the clock:** read
- **the clock drift:** 3 samples, saved
- **errors:** none
- **disconnect:** passed

The one failure was **connect again:** "no ACK to GET_SHIMMER_VERSION within 2000 ms".

## Findings

1. **Discovery is fixed.** Before this change, no run found the unit. After it, the link found it twice (runs 2 and 3), under the name `Shimmer3-BE69`, as SwiftAPI does.
2. **Reconnecting this Shimmer3 straight after a session fails its handshake.** It gives either no ACK, or 0xFE where 0x25 is due. This is not the naming fix, and it is not taken up here. It may be what DEV-1179 records (an unasked NACK on connect). A power-cycle between sessions is untested.
