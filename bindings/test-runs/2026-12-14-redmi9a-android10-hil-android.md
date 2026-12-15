# HIL, Android: the binding's first runs on a phone, and Shimmer3R units its scan stops hearing after a link, though they still connect

- **When:** 2026-12-14
- **Commit:** `29c91d3d5ca6ea7bbff0d84a61df12fb009e47ea` (`main`)
- **Where:** a Redmi 9A (M2006C3LVG), Android 10 (MIUI), over adb from a Windows 11 laptop
- **Toolchains:** the library 0.1.0 (ABI 40); the Capture app and its test APK built with Gradle 9.9.3,
  NDK 30.0.16248370, cargo-ndk 4.1.2 and Rust 1.99.0 (`rust-toolchain.toml`)
- **Units:** Shimmer3R-2F31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031; Shimmer3R-001C:
  Shimmer3R Bridge Amplifier+ (SR49-4-0), LogAndStream v1.01.031. Both on their batteries, 001C
  also on USB
- **Command:** `adb shell am instrument -w -r -e class com.shimmerresearch.hostcore.capture.HilTest
  -e hilUnit <unit> [-e hilItems <item>] -e hilCommit <commit> …`, then `hil/android/pull.sh`

A trial ahead of wave 3 (DEV-1713), not a release gate: this commit is not tagged. Until today the
Android binding had run on the emulator and in JVM tests only.

## The runs, in order

| # | Time | Unit | Items | Result |
|---|---|---|---|---|
| 1 | 15:25 | 2F31 | the quick group | **failed** 5 of 5: no device named Shimmer3R-2F31 advertising within 20 s |
| – | | 2F31 | | power cycled |
| 2 | 15:40 | 2F31 | the quick group | 4 of 5 passed: `smoke.quick`, `stream.rest`, `stream.in_stream`, `link.data_rate` (33.00 KiB/s, 33,902 packets, 0 missing, 0 dropped). **Failed** `link.reconnect_loop`, cycle 4 of 5: no ACK to STOP_STREAMING within 2000 ms |
| 3–5 | 15:41–15:42 | 2F31 | `link.reconnect_loop` | **failed** 3 of 3: not advertising within 20 s |
| – | | | | the phone's Bluetooth turned off and on |
| 6–8 | 15:48–15:49 | 2F31 | `link.reconnect_loop` | **failed** 3 of 3: not advertising within 20 s |
| – | | 2F31 | | power cycled |
| 9 | 15:52 | 2F31 | `link.reconnect_loop` | passed: 5 cycles connected, streamed 5 s and closed |
| 10 | 15:52 | 2F31 | `link.reconnect_loop` | **failed**: not advertising within 20 s |
| 11 | 15:54 | 001C | `smoke.quick` | passed: 0 missing, 51.200 Hz |
| 12–13 | 15:55 | 001C | `smoke.quick` | **failed** 2 of 2: not advertising within 20 s |

Before run 1 the phone had not connected to 2F31 that day; the laptop had, over BLE and Classic,
for the C# and Java HIL. Between runs 2 and 9, and after run 10, the laptop's C# runner scanned for
2F31 over BLE, found it in its 8 s scan and passed `smoke.quick` each time.

## Findings

- **After a link from this phone ends, the phone's scan no longer hears the unit, but the phone
  can still connect to it,** on two Shimmer3R units (2F31 and 001C, both v1.01.031), whether the
  link ended cleanly (runs 9, 11) or not (run 2). Turning the phone's Bluetooth off and on did not
  change that; power cycling the unit did. The laptop's scan found the unit by name throughout.
- **Two checks after run 13 settled scanning against connecting,** on 2F31 in that state, with
  the runner changed locally for them and the change not kept (the reports name the commit
  `debug`):
  - *Scanning:* a 20 s scan logging every result from 2F31's address heard nothing from it at
    all, not even a result without a name, among the usual ~1,200 advertisements. So it is not
    the match by name.
  - *Connecting:* a fresh run that skipped the scan and connected to 2F31's address connected at
    once (READY in 2.5 s), and `smoke.quick` passed: 0 missing, 51.200 Hz.

  So the unit stays connectable after a link and the phone's controller accepts its advertising
  for a connection, but the scan does not report it. One explanation that fits, not shown: after a
  link the unit advertises directed at the last device it was connected to, which a controller
  takes for a connection and does not pass to a scan. An HCI snoop log on the phone would show it.
- **Within one run it does not show:** the runner scans for a unit once and opens each later link
  to the `BluetoothDevice` that scan found.
- **What is not known:** whether the firmware, the phone's controller or the Android link's close
  causes it, and why run 1 failed before the phone had connected that day. Not tried: another
  phone, a Shimmer3, an earlier firmware, or an HCI snoop log.
- **The STOP_STREAMING ACK missed in run 2** is a separate fault, once in 11 reconnect cycles on
  this phone. 2F31 has missed one over BLE before, on a Mac (2026-11-05).

## Not run

- `classic.idle_start` (a Classic item), `config.sampling_rate`, `stream.rollover`,
  `stream.in_stream_overlap`, `link.start_on_connected` and `soak.config_sessions`: not in the
  Android runner.
