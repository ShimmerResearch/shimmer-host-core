# A Shimmer3 over BLE on macOS: found by SwiftAPI, not by host-core's Swift link

- **When:** 2026-11-05
- **Commit:** `5a8de3e` (main). SwiftAPI (`ShimmerResearch/SwiftAPI`) at `afe1df9`.
- **Where:** a Mac mini (Apple M4), macOS 26.6.2, Xcode 26.6
- **Units:** a Shimmer3, `Shimmer3-BE69`, with an RN4678 module and the LogAndStream protocol (2-byte CRC). Its firmware version was not read.

| What | Result |
|---|---|
| SwiftAPI's ShimmerExamplePlot (macOS, Debug): scan, connect, stream | found as `Shimmer3-BE69`, connected, streamed, PRR 100 % |
| Swift Capture's check (`build-app.sh --check Shimmer3-BE69`), right after SwiftAPI disconnected and was quit | **failed:** "timed out waiting for a device named Shimmer3-BE69" |
| A 15 s CoreBluetooth scan printing both names for each device | BE69 advertises the local name **`S3BLE-BE69`**, while `peripheral.name` is **`Shimmer3-BE69`**. It advertises no service UUIDs. `Shimmer3R-86F8-BLE`, for comparison, advertises the same name both ways and the service `65333333-A115-11E2-9E9A-0800200CA100` |

## Why

- **`S3BLE` is a Shimmer3's stock BLE name** (`src/names.rs`, `stock_names`, from the firmware's `BRAND_DEFAULT_*`). So a Shimmer3 advertises `S3BLE-XXXX` over BLE, and `Shimmer3-XXXX` is its Classic name, which macOS reports as `peripheral.name`.
- **SwiftAPI matches on `peripheral.name`.**
- **Host-core's Swift `BleLink` and `BleScanner` take the advertised name first,** and accept only names that start with "Shimmer".

## The same choice in the other bindings

From reading the code; none of these were run against this unit.

| Binding | The name it reads | The prefix |
|---|---|---|
| Swift: `BleLink`, `BleScanner` | the advertised name, then `peripheral.name` | Shimmer |
| C#: `WinRtBle` | the advertised name only | Shimmer |
| Python: `examples/capture/links.py` | the advertised name, then the device's | Shimmer3 |
| Android: `CaptureActivity` | the scan record's name, then the device's | Shimmer |
| Dart: `shimmer_logandstream_ble` | the device's name, under a scan filter on the name's prefix | Shimmer |
| Web: `requestShimmer` | the browser's filter on the name | Shimmer3 |
| React Native: `scanForShimmers` | ble-plx's `name` (the peripheral's), then `localName` | Shimmer3 |

**A unit renamed through the names view is never found.** A BLE name prefix such as `AcmeBLE` no longer starts with "Shimmer", so no binding's scanner would find the unit after the rename.

**`bindings/CAPTURE.md` is wrong here too.** It says the scan finds Shimmers "by their advertised names (`Shimmer3-XXXX`, `Shimmer3R-XXXX-BLE`)", which is not what this Shimmer3 advertises.

Not fixed by this run.
