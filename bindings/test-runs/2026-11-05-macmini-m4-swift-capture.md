# Swift Shimmer Capture on macOS: its check, on the recorded sensor and on units over BLE

- **When:** 2026-11-05
- **Commit:** `5a8de3e` (main)
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** Swift 6.3.3 (Xcode 26.6), Rust 1.99.0
- **Units:**
  - the recorded sensor;
  - `Shimmer3R-2F31` (GSR+ SR48-8-1, LogAndStream v1.01.025, 256 Hz);
  - a Shimmer3, `Shimmer3-BE69`, whose firmware and Bluetooth module are not known.

The command:

```
bindings/swift/examples/Capture/build-app.sh --check recorded Shimmer3R-2F31-BLE Shimmer3R-BE69-BLE
```

On a real unit, the check leaves out whatever changes the unit (`swift/examples/Capture/README.md`).

| Unit | Result |
|---|---|
| The recorded sensor | **38 of 38 passed.** That's every command, including the writes, the names, the SD card download and delete, the factory test, the clock drift, and the module's update with a reconnection |
| Shimmer3R-2F31, over BLE | **20 of 20 passed.** See below |
| Shimmer3-BE69 | **Not found:** "timed out waiting for a device named Shimmer3R-BE69-BLE". Two causes: |

Shimmer3-BE69 was not found for two reasons:
- **The wrong name was asked for.** A Shimmer3 advertises as `Shimmer3-XXXX`, not `Shimmer3R-XXXX-BLE`.
- **It did not appear at all.** Pressing Scan in the window, which lists any name starting with "Shimmer", did not show it either. It is not paired with this Mac.

  A Shimmer3 has BLE only with an RN4678 module; one with an RN42 has Bluetooth Classic alone. Which module it has is not known yet.

Shimmer3R-2F31's steps:
- **connect and handshake:** passed
- **battery and status:** read
- **the stream:** 10 s at 256 Hz, 2,525 samples, 0 missing, reception 100 %. Recorded to CSV and checked, 2,525 rows
- **the configuration:** 26 settings, 13 sensors, no problems
- **the calibrations:** 15, all the unit's own
- **the names:** read, the stock names
- **the SD card:** 7.18 GB free, 7 entries at its root
- **the data-rate test:** 5 s, 29.94 KiB/s, 30,661 packets, 0 missing, 0 bytes dropped
- **the Bluetooth module:** CYW20820 app v01.04.16.16
- **the MAC:** read
- **the clock:** 0.051 s behind this host's
- **the clock drift:** 3 samples, saved
- **errors:** none
- **disconnect, and connect again:** passed

**Not done:**
- **the window, by hand:** opened, but not yet looked through with a unit.
- **two units at once.**
- **2F31's writes:** left out by the check's own rule.
