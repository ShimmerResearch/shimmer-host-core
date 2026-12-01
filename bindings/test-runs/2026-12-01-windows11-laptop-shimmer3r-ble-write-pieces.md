# A Shimmer3R's BLE writes in pieces of at most 20 bytes

- **When:** 2026-12-01
- **Commit:** the commit that records this run, on `DEV-1645_ble_write_pieces_under_64` from main at
  `1282147`: every binding's BLE link cuts a write to a Shimmer3R into pieces of at most 20 bytes
  (`SHIMMER3R_MAX_WRITE`, bindings/HOST.md rule 2)
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200, its own
  Bluetooth adapter
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the GNU host: the library for Windows and
    for WebAssembly
  - Node 24.16.0, TypeScript 7.0.2; Python 3.10.11 with bleak; the .NET SDK with runtimes 9 and 10
    (the tests target .NET 8, rolling forward); JDK 21.0.13, Gradle 9.9.2 and the Android Gradle
    plugin 9.5.3 for the Android app's JVM tests; Chrome (headless, a fresh profile)
- **Units:** Shimmer3R-5307 (LogAndStream v1.01.029, IF820 module firmware v1.4.16.16).

## Why

The IF820's module firmware v1.4.16.16, which every Shimmer3R shipped runs, never answers a single
BLE write of 64 bytes or more. Measured earlier the same day with a 132-byte `SET_INFOMEM` on two
such units, a fresh connection for each attempt: one write, and pieces of 128, 100 or 64 bytes,
failed every time; pieces of 20 to 63 bytes were acknowledged every time. On this unit the
acknowledged data characteristic (CA101), written with response, did the same: 132 bytes in one
write was never answered (the write itself timed out after 9.6 s), 20-byte pieces were acknowledged
in 0.31 s. Units on module firmware v1.4.18.18 test builds took every size. Every binding sent a
configuration write's 132-byte command in one write wherever the MTU allowed it: on Web Bluetooth,
which gives no figure, always.

## No hardware

| Suite | Command | Result |
|---|---|---|
| TypeScript | `npm test` in `bindings/typescript` (the core for WebAssembly built first) | 544 of 544, `gattWrite.test.ts`'s 6 among them |
| TypeScript | `npm run typecheck` | clean |
| Python | `python -m pytest tests`, `SHIMMER_LOGANDSTREAM_LIBRARY` set to this tree's build | 613 of 613, `test_ble.py`'s 4 new cases among them |
| C# | `dotnet test --filter FullyQualifiedName~BleTests` | 12 of 12, the 4 new among them |
| Android app's JVM tests | `gradlew :capture:testDebugUnitTest -PnativeDir=<this tree>/target/release -x :cargoNdk` | 103 of 103, `GattLinkWriteTest`'s 4 among them |
| `tools/ble-device-test` | `cargo check --release` with the GNU host | builds |

## Hardware: a configuration write to 5307

Each run opens a new link, flips bit 7 of configuration byte 122 (`derivedChannels7`, host-side
flags the firmware does not act on), writes the configuration, then writes the configuration as it
was before the run. Page 0 differs, so each write sends one 132-byte `SET_INFOMEM`. A control run
does the same with the Shimmer3R's limit taken out of the binding, as main sends it. The unit's
configuration was saved first, and read back at the end: no byte differed.

| Binding and link | Writes | Result |
|---|---|---|
| Python, `Session.ble` (bleak, MTU 517) | the limit taken out: one 132-byte write | 1 of 1 not acknowledged within 2000 ms |
| Python, `Session.ble` | 20, 20, 20, 20, 20, 20 and 12 bytes | 3 of 3 acknowledged and read back, in 0.44 to 0.67 s; each write back acknowledged too |
| TypeScript, `BleLink` and `ShimmerSession` in a test page (headless Chrome, Web Bluetooth; not the Capture page) | the limit taken out (`SHIMMER3R_GATT.maxWrite` cleared): one 132-byte `writeValueWithoutResponse` | 1 of 1 not acknowledged within 2000 ms |
| TypeScript, the same | 20, 20, 20, 20, 20, 20 and 12 bytes | 2 of 2 complete, in 444 and 545 ms; each write back complete too |

The configuration a session holds after a write differs from the bytes it wrote outside page 0:
writing a configuration sets the device's clock first, which changes the time stored with it. So each
write back sent two pages. That is the session's behaviour, and nothing to do with the write's size.

## Not run here, and why

| What | Why |
|---|---|
| Dart and the Flutter BLE link (`bindings/dart`, `bindings/dart/ble`) | No Dart or Flutter SDK on this machine: written, with `test/gatt_write_test.dart`, and not run |
| Swift (`BleLink.swift`, `GattWriteTests.swift`) | Needs macOS: written, not compiled or run |
| React Native | Its link is `gatt.ts`'s `GattLink`, run above in the TypeScript tests; its own package tests not run |
| Android: the library's instrumented `LiveDeviceTest` | No phone or emulator. Its link now cuts writes the same way; `gradlew :compileDebugAndroidTestJavaWithJavac -x :cargoNdk` compiles it |
| The core's `cargo test --release` | The core did not change |
| C#: every test but `BleTests` | Nothing else it builds changed |
| A unit on module firmware v1.4.18.18 | Not needed to show the fix: 20-byte pieces are what any link carries |
