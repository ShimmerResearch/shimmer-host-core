# HIL, swift: link.data_rate, link.reconnect_loop, link.start_on_connected, smoke.quick, stream.in_stream, stream.rest

- **When:** 2026-12-10
- **Commit:** `a83f7daaeaf8f77483199249a2884eff32f56312`, with the three compile fixes of the change that adds this file (below)
- **Where:** macmini-m4, macOS Version 26.6.2 (Build 25G83)
- **Toolchains:** the library 0.1.0 (ABI 39); Rust 1.99.0, Xcode 26.6 (Swift 6.3.3)
- **Units:** Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; Shimmer3R-EB67: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 256 Hz, packet size 9

| What | Result |
|---|---|
| `smoke.quick` (swift, BLE) | failed, 2 run(s): Shimmer3-BE69 ble: battery 3.35 V; stream 2: 248 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 150 ms, accel 11.64 m/s^2; stop returned READY; Shimmer3R-EB67 ble: the protocol failed: no ACK to STOP_STREAMING within 2000 ms |
| `link.data_rate` (swift, BLE) | failed, 2 run(s): Shimmer3-BE69 ble: 24647 bytes in 5000 ms, 4.81 KiB/s: 4929 packets, 0 missing, 0 bytes dropped; Shimmer3R-EB67 ble: the protocol failed: the device did not stop the data-rate test within 2000 ms |
| `link.reconnect_loop` (swift, BLE) | failed, 2 run(s): Shimmer3-BE69 ble: cycle 1: accel at rest is 11.65 m/s^2, more than 1 from 9.81; cycle 2: accel at rest is 11.65 m/s^2, more than 1 from 9.81; cycle 3: accel at rest is 11.65 m/s^2, more than 1 from 9.81; cycle 4: accel at rest is 11.65 m/s^2, more than 1 from 9.81; cycle 5: accel at rest is 11.65 m/s^2, more than 1 from 9.81; Shimmer3R-EB67 ble: cycle 1 of 5: the protocol failed: no ACK to STOP_STREAMING within 2000 ms |
| `link.start_on_connected` (swift, BLE) | failed, 2 run(s): Shimmer3-BE69 ble: accel at rest is 11.64 m/s^2, more than 1 from 9.81; Shimmer3R-EB67 ble: started on READY (17 channels, 256.0 Hz known); 2532 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 30 ms, accel 9.63 m/s^2 |
| `smoke.quick` (swift, BLE) | failed, 2 run(s): Shimmer3-BE69 ble: battery 3.34 V; stream 2: 248 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 150 ms, accel 11.65 m/s^2; stop returned READY; Shimmer3R-EB67 ble: the protocol failed: no ACK to STOP_STREAMING within 2000 ms |
| `stream.in_stream` (swift, BLE) | failed, 2 run(s): Shimmer3-BE69 ble: accel at rest is 11.65 m/s^2, more than 1 from 9.81; Shimmer3R-EB67 ble: status: sensing, RTC set, streaming, SD card present, USB not plugged in |
| `stream.rest` (swift, BLE) | failed, 2 run(s): Shimmer3-BE69 ble: accel at rest is 11.64 m/s^2, more than 1 from 9.81; Shimmer3R-EB67 ble: the protocol failed: no ACK to STOP_STREAMING within 2000 ms |
| `link.data_rate` (swift, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 25118 bytes in 5001 ms, 4.90 KiB/s: 5023 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (swift, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (swift, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: started on READY (31 channels, 51.2 Hz known); 505 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 149 ms, accel 11.65 m/s^2 |
| `smoke.quick` (swift, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: battery 3.26 V; stream 2: 248 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 150 ms, accel 11.65 m/s^2; stop returned READY |
| `stream.in_stream` (swift, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: status: sensing, RTC set, streaming, SD card present |
| `stream.rest` (swift, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 1016 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 150 ms, accel 11.64 m/s^2 |

## In short

- **Shimmer3-BE69 (Shimmer3, v1.01.015): 6 of 6 passed,** in the third run, named `Shimmer3-BE69:2`.
  Its failures in the second run are the runner's default accel tolerance: the unit holds only its
  default calibration and reads 11.64 m/s^2 at rest, which the `:2` tolerance is for.
- **Shimmer3R-EB67 (Shimmer3R, v1.01.031): failed every item that stops a stream:** no ACK to
  STOP_STREAMING within 2000 ms (`smoke.quick`, `stream.rest`, `link.reconnect_loop`), and the
  data-rate test not stopped within 2000 ms (`link.data_rate`). `link.start_on_connected` and
  `stream.in_stream` passed, and no stream lost a sample. This is what Shimmer3R-2F31 did on
  v1.01.025 on 2026-11-06, so it is not one unit's or one firmware's. It is DEV-1622 (below).

## The missed stop on Shimmer3R-EB67, looked into

With temporary logging in the BLE link and experiment items in the runner (neither kept), on fresh
links to Shimmer3R-EB67 at 256 Hz:

- **The stop never leaves the Mac.** On a failing link, CoreBluetooth takes the STOP_STREAMING
  write, then `canSendWriteWithoutResponse` is false for the rest of the link and
  `peripheralIsReady(toSendWriteWithoutResponse:)` never comes. The unit keeps streaming at full
  rate, with no samples lost: after one stop, 56 kB arrived over the next 20 s.
- **Nothing the host writes afterwards gets through:** 79 more stop bytes over 20 s, held for
  `canSend` or written regardless of it, changed nothing.
- **The module signals no flow control:** CYSPP's RX flow characteristic indicated once, 0x00, at
  subscribe, and not again.
- **It depends on how early in the link the stream runs:**

  | Stream started | Stop written, after the link opened | Stops that failed |
  |---|---|---|
  | at once | 3.6 s | 2 of 8 |
  | at once | 5.1 s | 5 of 24 |
  | at once | 6.6 s | 3 of 8 |
  | after 8 s idle | 13.0 s | 0 of 8 |
  | at once, then five more 5 s streams on the same link | 10 to 30 s | 0 of 5 |

  So the host-to-device direction dies on about one link in four when a stream is running in the
  link's first seconds, and shows at the next write, whenever that is. A link idle for its first
  8 s was not affected.
- **The cause is known, and is the unit's: DEV-1622.** macOS reads the unit's GAP Device Name by
  itself a few seconds after every connection. A Shimmer3R streaming at 256 Hz on macOS's 30 ms
  connection interval often never answers that read, and ATT allows one request awaiting its
  response per link, so the host holds every later write behind it. A stream started after the
  read has been answered is not affected, which is the 8 s of idle here. That ticket has the HCI
  captures and the same fault reproduced from Windows; this run was not captured, so the match is
  by the symptoms. It adds that LogAndStream v1.01.031 does not change it. Shimmer3-BE69 (RN4678)
  passed every item, at 51.2 Hz.

### The same through the Python binding

The same experiment through the Python binding and bleak (Python 3.13, started from Terminal), on
fresh links to Shimmer3R-EB67, the library's timeout not fired after the stop and the link watched
for 12 s:

| Stream started | Stop written, after the link opened | Stops that failed |
|---|---|---|
| at once | 5.4 s | 9 of 16 |
| after 8 s idle | 14 s | 0 of 8 |

Each failure is the same: the unit streams on (33.8 kB in the 12 s after the stop), and RX flow
indicated once. So it is not the Swift link's: two host libraries over macOS's Bluetooth stack do
the same, and the 8 s of idle clears it in both, as DEV-1622 has it.

## The Swift binding at C ABI 39, with no hardware

The first build of the Swift binding on a Mac since C ABI 21.

| What | Command | Result |
|---|---|---|
| The binding | `swift build` in `bindings/swift` | builds |
| The binding's tests | `swift test` | did not compile at `a83f7da`; after the fix, 85 passed |
| Swift Capture's tests | `swift test` in `examples/Capture` | did not compile at `a83f7da`; after the fixes, 31 passed |
| Swift Capture | `swift build -c release --product shimmer-capture` | builds, after the fixes |
| The HIL runners | `swift build -c release` in `hil/swift-ble`, `swift-usb`, `swift-classic` | all build |
| `hil/swift-classic`'s tests | `swift test` | 18 passed |

What did not compile, and the fix:
1. `VerisenseVectorTests.swift`: two string literals held a tab character itself, which Swift
   refuses in source. Now `\t`.
2. `CaptureKit/DeviceSession.swift` called `sdDataPathForCompanion(_:)`; the binding's is
   `sdDataPath(forCompanion:)`.
3. `CaptureKit/SdCard.swift`: `open()` returned `list("/")`'s result where it returns a message.
   Now its message.

Not run: the binding's tests on the iOS Simulator, the iOS builds, and Capture from Xcode.

**Not run:** Swift USB and Bluetooth Classic runners: built only, no unit on USB and Classic ports on macOS open but do not connect; config.sampling_rate (a write) and stream.rollover (10 minutes): not asked for

## Findings

- `smoke.quick` (swift): Shimmer3-BE69 ble: battery 3.35 V; stream 2: 248 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 150 ms, accel 11.64 m/s^2; stop returned READY; Shimmer3R-EB67 ble: the protocol failed: no ACK to STOP_STREAMING within 2000 ms
- `link.data_rate` (swift): Shimmer3-BE69 ble: 24647 bytes in 5000 ms, 4.81 KiB/s: 4929 packets, 0 missing, 0 bytes dropped; Shimmer3R-EB67 ble: the protocol failed: the device did not stop the data-rate test within 2000 ms
- `link.reconnect_loop` (swift): Shimmer3-BE69 ble: cycle 1: accel at rest is 11.65 m/s^2, more than 1 from 9.81; cycle 2: accel at rest is 11.65 m/s^2, more than 1 from 9.81; cycle 3: accel at rest is 11.65 m/s^2, more than 1 from 9.81; cycle 4: accel at rest is 11.65 m/s^2, more than 1 from 9.81; cycle 5: accel at rest is 11.65 m/s^2, more than 1 from 9.81; Shimmer3R-EB67 ble: cycle 1 of 5: the protocol failed: no ACK to STOP_STREAMING within 2000 ms
- `link.start_on_connected` (swift): Shimmer3-BE69 ble: accel at rest is 11.64 m/s^2, more than 1 from 9.81; Shimmer3R-EB67 ble: started on READY (17 channels, 256.0 Hz known); 2532 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 30 ms, accel 9.63 m/s^2
- `smoke.quick` (swift): Shimmer3-BE69 ble: battery 3.34 V; stream 2: 248 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 150 ms, accel 11.65 m/s^2; stop returned READY; Shimmer3R-EB67 ble: the protocol failed: no ACK to STOP_STREAMING within 2000 ms
- `stream.in_stream` (swift): Shimmer3-BE69 ble: accel at rest is 11.65 m/s^2, more than 1 from 9.81; Shimmer3R-EB67 ble: status: sensing, RTC set, streaming, SD card present, USB not plugged in
- `stream.rest` (swift): Shimmer3-BE69 ble: accel at rest is 11.64 m/s^2, more than 1 from 9.81; Shimmer3R-EB67 ble: the protocol failed: no ACK to STOP_STREAMING within 2000 ms
