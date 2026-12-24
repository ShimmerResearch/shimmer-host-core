# C ABI 53: a Verisense session's operations for production and service, and its firmware update (DEV-1888)

- **When:** 2026-12-24
- **Commit:** this change, C ABI 53, on DEV-1842's branch at `cb9dfd3d`
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 on the GNU host (`x86_64-pc-windows-gnu`, GCC as the linker), the
  core built with `cargo build --release` and for `wasm32-unknown-unknown`; Node 24.16.0; Python
  3.10; Temurin JDK 21.0.13; .NET SDK 10 (the tests on net8.0); Dart 3.13.7; the Android SDK,
  without the NDK build; Chrome 159.0.8154.113
- **Hardware:** two second-generation Verisense units, docked on USB power:
  - Verisense-00-26011401CB9F, an SR61-6 (IMU), no passkey, bootloader v3. Firmware v2.01.006 at the
    start and at the end, v2.02.000 in between
  - Verisense-01-26090302D727, an SR68-10 (Pulse+), firmware v2.02.000, paired with this laptop

## No hardware

| What | Result |
|---|---|
| `cargo test --profile test-release` | 2,440 passed in 10 binaries |
| `cargo clippy --all-targets` | clean |
| The WebAssembly build: `node conformance/run_traces.mjs` | 425 of 425 traces, 16 of 16 staged traces and 9 of 9 Verisense vector files replayed identically, at ABI 53 |
| TypeScript: `npm run typecheck`, the tests in three groups | clean; 877 passed |
| React Native: `node scripts/generate-core.mjs --check`, `npm test` | the generated core is what the header makes; 80 passed |
| Python: `pytest` | 826 passed |
| C#: `dotnet test` | the binding's 592, Capture's 62 and its headless window's 7 passed |
| Java: `gradlew test captureTest` | `test` 612, `captureTest` 106 |
| Android: `gradlew :capture:testDebugUnitTest -x :cargoNdk`, the library built for Windows | 144 passed. The AAR and the Capture APK were not built: no NDK build here |
| Dart: `dart test`, `dart analyze`, the core built with the GNU host | 605 passed; no issues |
| Swift | not run here: no Swift. In CI, below |
| `python tools/check_docs.py` | no errors |

**CI, at `688d169c`:** [every job passed](https://github.com/ShimmerResearch/shimmer-host-core/actions/runs/51565338375). Among them are what this laptop can't run: Swift (the binding's 130 tests, 425 of 425 traces and 9 of 9 Verisense vector files among them, its iOS and
Simulator builds, and Capture's 38), the traces on an Android emulator, Flutter, and the core, Java, C# and Python on
macOS and Linux.

## On the units

One-off scripts over the built TypeScript package, `VerisenseConnection` and `updateVerisenseFirmware`:
over USB in Node, on a small bridge to the serial port, and over Bluetooth in headless Chrome.

| Unit, firmware | Link | Connected in | Six queries | Throughput test, 5 s |
|---|---|---|---|---|
| SR61-6, v2.01.006 | USB | 0.25 s | answered | 330 KB/s |
| SR68-10, v2.02.000 | USB | 0.28 s | answered | 326 KB/s |
| SR61-6, v2.01.006 and v2.02.000 | BLE | 0.7 to 0.9 s, 4 of 4 | answered | 126 to 127 KB/s |
| SR68-10, v2.02.000 | BLE | 0.7 s | answered | 125 KB/s |

The queries were the second status, the pending events, the record buffers, the wake-up schedule, the
flash's lookup table (49,156 bytes, in 0.5 s over BLE), and the event log over USB or the BLE link's
parameters over BLE. Reading the event log empties it: 105 entries on one unit, 1,023 on the other.

### The firmware update

Application-only packages, on the SR61-6. Its settings were the same after every one.

| Link | From, to | Packets | Result |
|---|---|---|---|
| USB | v2.01.006, v2.02.000 | – | Complete at the first attempt: 372,560 bytes in 20.2 s |
| BLE | v2.02.000, v2.01.006 | 20 bytes, what a browser is given | Complete at the first attempt: 356,272 bytes in 311 s |
| BLE | v2.01.006, v2.02.000 | 244 bytes, the link ended by the computer half way | Complete at the third attempt, in 70.5 s |
| BLE | v2.02.000, v2.01.006 | 244 bytes | Complete at the first attempt, in 43.2 s |

- **After a lost link the image starts again.** The bootloader still held the init packet, and none of the
  image. It reloads its settings page when a link ends, and does not keep the image's progress there
  (`nrf_dfu_settings_reinit()`, `NRF_DFU_SAVE_PROGRESS_IN_FLASH` 0). The docs said that it went on from
  where it was, and are corrected.
- **The second attempt of that run failed.** The link was ended behind the library's back, so its next
  connection joined the one Windows was still ending, and was dropped with it 3 s later.
- **Into the bootloader over BLE** took 5.8 to 6.0 s, 3 of 3. **Before the fix it failed, 3 of 3:** it
  is a second connection made right after the first was closed, and Windows keeps a closed link for about
  3 s. A connection made after a link was closed now waits for that one's end.
- **The unit was back** 9 to 16 s after the image was sent, over BLE.

**The same update from an application,** a browser page over the built package, later that day on the SR61-6:

| Link | From, to | Result |
|---|---|---|
| USB | v2.01.006, v2.02.000 | Complete at the first attempt, in 24.4 s |
| USB | v2.02.000, v2.01.006 | Complete at the first attempt, in 23.3 s |
| BLE, 10 ms between packets | v2.01.006, v2.02.000 | Complete at the first attempt, in 71.7 s |

- **Its settings were the same after each.** Its clock was not: the update restarts it from 0, so a host has to set it.
- **Over USB the unit's own port** came back about 18 s after the image was sent.

### Logged data

Recorded for 12 s and transferred over BLE, by the same application, on the SR61-6 with v2.01.006. 118,257 bytes in 4
payloads, their CRCs good and their numbers in order by the firmware's own test parser. A second transfer found
nothing.

### The rest

| What | Unit | Result |
|---|---|---|
| The operational configuration erased, the unit connected without one, and the configuration written back, over USB | SR61-6, v2.02.000 | Connected in 0.16 s, `operational` null; the query says that it is erased; written back, and the same as before |
| Both configurations' queries | the same | 56 and 92 bytes, the second as the connection read it |
| The payload CRC check | SR61-6, no payloads | 15 ms |
| | SR68-10, 7 payloads | 77 ms, none failing: about 9 ms a payload, so some 2.5 minutes with the flash full. It was waited for 60 s, and is for 5 minutes now |
| The factory test report, stopped after 3 s | SR61-6, both firmware versions, USB and BLE | Over 35 s after the stop. The next request was answered in 8 and 13 ms |
| | SR68-10, USB | Over 8 s after the stop |
| The port closed while the report was stopping, and a new session 42 s later | SR61-6, v2.01.006, USB | Connected in 3.8 to 4.1 s, 3 of 3. What the unit had not sent comes out first, so the first request times out and the second try connects |
| A single hardware test | SR61-6, v2.02.000 | USB power and EEPROM passed; the battery's failed, there being none |

- **The factory test's flash test erases a block of logged data.** The SR68-10 held 7 payloads. The report
  was stopped before that test, and all 7 were still there, their CRCs good. Do not run it on a unit whose
  data is wanted.
- **A single test of a part the board does not have** restarts the unit on v2.02.000: test 0x05, the
  LIS2DW12, on the SR61-6, 4 of 4. It is the firmware's fault (DEV-1891).
- **On v2.01.006 the SR61-6 stopped answering** at a single hardware test, 0x04 or 0x07, until its watchdog
  restarted it 5 minutes later. v2.02.000 answers both.

## Not run

- **The algorithm hub's firmware upload.** It erases the hub's application first.
- **The production configuration written or erased, the bonds deleted, all the logged data erased,** and the
  other debug commands, the CRC check and the operational configuration's erase apart.
- **An update of the SR68-10,** of a unit on bootloader v2, or over a link lost by the unit going out of range.
- **Any other browser or operating system.**
