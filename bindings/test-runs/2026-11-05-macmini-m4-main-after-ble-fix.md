# main after the BLE naming fix: every binding's tests, and Swift Capture's window on a Shimmer3

- **When:** 2026-11-05
- **Commit:** `a7ae467` (main, #84 merged)
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:**
  - Rust 1.99.0, Xcode 26.6 (Swift 6.3.3)
  - .NET 10.0.403, run with `DOTNET_ROLL_FORWARD=Major`
  - Python 3.13.14
  - Dart 3.13.7, Node 26.13.0
- **Units:** `Shimmer3-BE69` (ECG/EMG/Resp SR47-5-1, LogAndStream v1.01.009, RN4678). `Shimmer3R-86F8-BLE` was also in range.

## The tests

These ran on the branch that was merged; its tree is the same as `a7ae467`'s.

| Suite | Result |
|---|---|
| Core, `cargo test --release` | 1,355 passed |
| Swift, `swift test` | 33 passed |
| TypeScript, `npm test` | 286 passed |
| React Native, `npm test` | 23 passed |
| C#, `dotnet test tests/ShimmerResearch.LogAndStream.Tests` | 264 passed |
| Dart, `dart test` | 233 passed |
| Python, `pytest -q` | 317 passed |
| Java and Android | **not run:** no JDK |

## Swift Capture's window, by hand

The app was built with `build-app.sh`, and run against the unit by hand.

| What | Result |
|---|---|
| Scan BLE | "2 Shimmer(s) found": `Shimmer3-BE69` and `Shimmer3R-86F8-BLE`. Before #84, BE69 was not listed |
| Connect `Shimmer3-BE69` | READY over BLE, MTU 160 |
| Stream at 256 Hz, plotted | 8,576 samples, 0 missing, reception 100.00 %, PRR 100.0, delay 9 ms now and 111 ms at worst. The plot drew the low-noise accelerometer |

**Not done here:**
- connecting a second time after a power-cycle, which the previous run left open;
- the writes;
- two devices at once.

## Findings

Neither of these is from #84.

1. **The sampling rate chooser does not start at the device's rate.** It showed 51.2 Hz while the unit was at 256 Hz, so Write without a look would set 51.2 Hz.
2. **The apps disagree on what the "Other" panel plots.** Swift's plots `Batt_Percentage` and `Event_Marker`, which `CAPTURE.md`'s table allows ("the rest, but the timestamps and the reception figures"). The web's and React Native's plots leave them out, as not signals. The spec should settle which is right.
