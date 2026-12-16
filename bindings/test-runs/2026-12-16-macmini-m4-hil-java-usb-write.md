# HIL, java: usb.config_write and usb.reads on Shimmer3R-EB67 over USB-C, from a Mac

- **When:** 2026-12-16
- **Commit:** `40d891c30b258e7f1bf85a7f5d33fbdc4611055b`
- **Where:** macmini-m4, Mac OS X 26.6.2
- **Toolchains:** the library 0.1.0 (ABI 43); OpenJDK 17.0.21 (Homebrew), Rust 1.99.0; EB67 on the Mac's USB-C
- **Units:** Shimmer3R-EB67 on `/dev/cu.usbmodem2068326031432`: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, MAC E7E04EC1EB67

| What | Result |
|---|---|
| `usb.config_write` (java, USB) | passed, 1 run(s): /dev/cu.usbmodem2068326031432 usb: rtc_error_leds toggled, read back, restored, and read again on a fresh link |
| `usb.reads` (java, USB) | passed, 1 run(s): /dev/cu.usbmodem2068326031432 usb: battery, clock, Bluetooth module and configuration read |

```
cargo build --release
cd bindings/java
./gradlew hilUsb -PhilArgs="/dev/cu.usbmodem<n> --write"
```

**Not run:**
- **A Shimmer3 in its dock:** none was on the Mac.
- **C#'s USB configuration write on the Mac:** only the Java runner was asked for.

## Findings

Nothing failed.

## Notes

- **The first `usb.config_write` from the Java runner on a Mac.** On 2026-12-14 the same runner ran
  `usb.reads` alone on this unit ([2026-12-14-macmini-m4-hil-csharp-java.md](2026-12-14-macmini-m4-hil-csharp-java.md)).
  A configuration write through the Java binding's `DockProtocol` was last checked on this Mac by
  hand, on Shimmer3R-2F31, on 2026-11-05
  ([2026-11-05-macmini-m4-hil-physical.md](2026-11-05-macmini-m4-hil-physical.md)).
- **The write sets the unit's clock:** before each configuration write the dock protocol sets the
  clock to the computer's ("the clock set to the wall clock"). EB67's clock read 2000-01-01 before
  this run, as on 2026-12-15, and now holds the Mac's time.
- **The charger status still read "bad battery"** (status byte 0x00), at 4.08 V and 92.8 %, as in
  the Swing Capture check an hour before
  ([2026-12-16-macmini-m4-swing-capture-usb.md](2026-12-16-macmini-m4-swing-capture-usb.md)).
