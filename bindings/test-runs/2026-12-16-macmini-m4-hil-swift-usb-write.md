# HIL, Swift over USB with the configuration write: a Shimmer3 in its dock and a Shimmer3R, from a Mac

- **When:** 2026-12-16
- **Commit:** `7f464f9d` on `main`; the checkout clean
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** the library 0.1.0 (ABI 44), built in this checkout, and the XCFramework built from
  it (`bindings/swift/build-xcframework.sh`); Xcode 26.6 (Swift 6.3.3); Rust 1.99.0
- **Units:**
  - Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, MAC D8478F04BE69, in a
    Shimmer3 basic dock (an FTDI FT2232H) on the Mac's USB, on the dock's second port
  - Shimmer3R-EB67: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, MAC E7E04EC1EB67, on
    the Mac's USB-C

| What | Result |
|---|---|
| `usb.reads` (swift, USB), BE69 in its dock, `/dev/cu.usbserial-<serial>1` | passed, 1 run: battery, clock, Bluetooth module and configuration read |
| `usb.config_write` (swift, USB), BE69 in its dock | passed, 1 run: `rtc_error_leds` toggled, read back, restored, and read again on a fresh link |
| `usb.reads` (swift, USB), EB67, `/dev/cu.usbmodem2068326031432` | passed, 1 run: as BE69's |
| `usb.config_write` (swift, USB), EB67 | passed, 1 run: as BE69's |

```
swift run -c release --package-path hil/swift-usb SwiftUsbHIL /dev/cu.usbserial-<serial>1 --write
swift run -c release --package-path hil/swift-usb SwiftUsbHIL /dev/cu.usbmodem2068326031432 --write
```

One unit at a time, each after the port showed no other process (`lsof`).

**Not run:** the dock's first port. It is never opened, because it holds the Shimmer3 stopped until
it is undocked
([2026-12-16-macmini-m4-hil-usb-be69-dock.md](2026-12-16-macmini-m4-hil-usb-be69-dock.md)).

## Findings

Nothing failed.

## Notes

- **The Swift runner's first `usb.config_write` on a unit.** It had run only `usb.reads` before.
  Python, Java, C# and Swift have now each passed the configuration write over USB on macOS, on
  both units. The web page's Web Serial runner has not: its `usb.config_write` is opt-in
  (`--write`), and each macOS run so far left it out.
