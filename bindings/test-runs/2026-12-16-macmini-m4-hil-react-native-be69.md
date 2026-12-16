# HIL, React Native over BLE on Shimmer3-BE69, from a Mac (Designed for iPad)

- **When:** 2026-12-16
- **Commit:** `57de9bbf7bfb3ad2567b041031fd4523fb843a1b`
- **Where:** a Mac mini (Apple M4), macOS 26.6.2, the iOS app run as "Designed for iPad"
- **Toolchains:** the library 0.1.0 (ABI 43); Xcode 26.6 (iOS 26.5 SDK), a debug build run by Xcode on My Mac (Designed for iPad), served by Metro; React Native 0.88.1; Node v26.13.0; Rust 1.99.0
- **Units:** Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23, MAC D8478F04BE69; found as S3BLE-BE69. Battery 3.84 V, 61 %

| What | Result |
|---|---|
| `classic.idle_start` (react-native, BLE) | not covered, 1 run(s): Shimmer3-BE69 ble: React Native has no Bluetooth Classic link here (iOS has none; Android needs a native module of its own) |
| `config.sampling_rate` (react-native, BLE) | not covered, 1 run(s): Shimmer3-BE69 ble: opt-in: it writes the configuration (--write) |
| `link.data_rate` (react-native, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 24333 bytes in 5002 ms, 4.75 KiB/s: 4866 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (react-native, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (react-native, BLE) | not covered, 1 run(s): Shimmer3-BE69 ble: not yet in the React Native runner |
| `smoke.quick` (react-native, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 3.84 V; stream 1: 248 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 149 ms, accel 9.88 m/s^2; stop returned READY; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 3.84 V; stream 2: 248 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 148 ms, accel 9.88 m/s^2; stop returned READY |
| `soak.config_sessions` (react-native, BLE) | not covered, 1 run(s): Shimmer3-BE69 ble: the opt-in soak is the Python suite's (-m soak) |
| `stream.in_stream` (react-native, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 505 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 151 ms, accel 9.87 m/s^2; battery 3.84 V, 61 % |
| `stream.in_stream_overlap` (react-native, BLE) | not covered, 1 run(s): Shimmer3-BE69 ble: not yet in the React Native runner |
| `stream.rest` (react-native, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 1016 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 179 ms, accel 9.88 m/s^2 |
| `stream.rollover` (react-native, BLE) | not covered, 1 run(s): Shimmer3-BE69 ble: opt-in: a 10-minute stream (--long) |

```
cd bindings/typescript/react-native && npm run build:core -- ios
cd example && npm ci && node scripts/bundle-conformance.mjs && (cd ios && LANG=en_US.UTF-8 pod install)
npx react-native start                           # Metro
# Xcode: the workspace, scheme HostCoreReactNativeExample, My Mac (Designed for iPad), Run
open -b shimmerresearch.hostcorereactnative.example "hostcore://hil?unit=Shimmer3-BE69"
/usr/bin/log show --predicate 'eventMessage CONTAINS "SHIMMER-HIL "'   # the report line
```

**Not run:** not covered: `classic.idle_start` (react-native), `config.sampling_rate` (react-native), `link.start_on_connected` (react-native), `soak.config_sessions` (react-native), `stream.in_stream_overlap` (react-native), `stream.rollover` (react-native) (the reasons are in the table)

## Findings

Nothing failed.

## Notes

- **The first Shimmer3 run of this binding on a Mac.** Its macOS BLE cell had passed on a
  Shimmer3R only (Shimmer3R-EB67, 10 of 10 in two runs, 2026-12-10).
- **How the report was taken:** on a Mac no script reads the app's log, as `hil-android.mjs` does
  on Android. The `SHIMMER-HIL` line was read from the unified log and written to
  `hil/out/<time>-react-native/report.json` with that script's own `finish()`, so the report has
  this checkout's commit and the same keys.
- **The checkout:** at `57de9bb`, with two local changes left out of the commit: the signing
  team in the Xcode project, and `Podfile.lock` as `pod install` rewrote it. The app's code and
  the core were unchanged. `src/conformance.generated.json` is generated and git-ignored.
- **Samples missing:** 0 in every count the report holds. `link.reconnect_loop`'s note gives only
  its 5 cycles; the app's own log showed each cycle with 248 samples and 0 missing.
- **The unit's dock:** BE69 was left in its dock after this morning's runs; this runner does not
  read the dock status.
- **A full disk failed the first builds** with "internal error in Code Signing subsystem" while
  signing `React.framework`. Freeing space fixed it; nothing in the project changed.
