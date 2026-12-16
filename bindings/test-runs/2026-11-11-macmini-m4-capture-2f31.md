# Each binding's Shimmer Capture streaming Shimmer3R-2F31 over BLE, on macOS

Every Capture app this Mac can run, one after another on the same unit: scan, connect, start the
stream, a screenshot after about 15 s, then stop and disconnect. Driven by hand, through the apps'
own windows. The screenshots were kept locally, not committed.

- **When:** 2026-11-11. Written that day but left unpushed; committed 2026-12-16, unchanged.
- **Commit:** `2b0c105` (main)
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:**
  - Rust 1.99.0, Xcode 26.6 (Swift 6.3.3)
  - Flutter 3.47.9 (the Debug build: this install has no Release engine for macOS)
  - Node 26.13.0, React Native 0.88.1 (the iOS app as "Designed for iPad", run from Xcode, with
    Metro)
  - Chrome 157 (Web Bluetooth)
  - Python 3.13.14, PySide6 6.12.0, bleak, started from Terminal (which has macOS's Bluetooth
    permission)
- **Units:** Shimmer3R-2F31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.025, 256 Hz, on USB
  power. Shimmer3R-86F8 advertised nearby and was left alone.

| App | How it was built and run | Streaming, at the screenshot | At the end |
|---|---|---|---|
| Swift Capture (SwiftUI) | `build-app.sh` | STREAMING, BLE MTU 515, 257 samples/s, 3,764 samples, 0 missing, 100.00 % | Stopped and disconnected: 6,152 samples, 0 missing, 0 errors |
| Flutter Capture (Dart) | `flutter build macos --debug` | STREAMING, BLE MTU 515, 259 samples/s, 3,794 samples, 0 missing, 100.00 % | Stopped and disconnected: 5,699 samples, 0 missing, 0 errors |
| React Native Capture | Xcode, My Mac (Designed for iPad), Debug, with Metro | STREAMING, BLE MTU 515, 256.7 samples/s, 4,071 samples, 0 missing, 100.00 % | Stopped and disconnected: 6,428 samples, 0 missing, 0 errors |
| Shimmer Capture (Rust), the web page (TypeScript) | `npm run example:capture`, Chrome | 3,827 samples, 254.1 Hz against 256 expected, 100.0 % received, 0 discarded | Stopped and disconnected; the stop's acknowledgement was not looked for |
| LogAndStream Capture (Python) | `python examples/capture`, from Terminal | STREAMING, BLE MTU 515, 254.1 samples/s, 3,649 samples, 0 missing, 100.0 % | Stop acknowledged (READY), then disconnected: 5,883 samples, 0 missing, 0 errors |

**Not run:**
- **C# (Avalonia):** its BLE link is Windows-only.
- **Android (LogAndStream Capture):** no phone here.
- **Java:** no Capture app in this repo; no JDK on this Mac.
- **Shimmer3-BE69, Bluetooth Classic and USB:** only 2F31 over BLE was asked for.
- **Anything beyond connect, stream, stop and disconnect:** no other command.

## Findings

1. **2F31 acknowledged every stop it was checked for** (Swift, Flutter, React Native, Python): the
   STOP_STREAMING ACK that the HIL runs have missed on it intermittently did not go missing in these
   four.
2. **Flutter Capture's Release build fails on this Mac:** `flutter build macos --release` cannot
   find `gen_snapshot_arm64` in this Flutter install's engine artifacts, a toolchain gap, not the
   app's. The Debug build ran.
3. **A Bluetooth prompt per build:** the Flutter app built in a new worktree asked for macOS's
   Bluetooth permission again (a different signature). Python started from a non-terminal process
   still cannot use Bluetooth; from Terminal it can.
