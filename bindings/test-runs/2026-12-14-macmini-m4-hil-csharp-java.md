# HIL, csharp, java: usb.reads

- **When:** 2026-12-14
- **Commit:** `d4efad089fadf049a806b33af89d1ead4837d6e9`
- **Where:** macmini-m4, Mac OS X 26.6.2, macOS 26.6.2
- **Toolchains:** the library 0.1.0 at C ABI 40 (the Java runner wrote no ABI in its report; see below); OpenJDK 21.0.13.1 (Homebrew), .NET SDK 10.0.403, Rust 1.99.0; EB67 docked over USB-C
- **Units:** Shimmer3R-EB67, docked, at /dev/cu.usbmodem2068326031432: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, MAC E7E04EC1EB67

| What | Result |
|---|---|
| `usb.reads` (java, USB) | passed, 1 run(s): /dev/cu.usbmodem2068326031432 usb: battery, clock, Bluetooth module and configuration read |
| `usb.reads` (csharp, USB) | passed, 1 run(s): /dev/cu.usbmodem2068326031432 usb: battery, clock, Bluetooth module and configuration read |

**Not run:** usb.config_write: in the opt-in writes group, not asked for; A Shimmer3: BE69 was flat

## Findings

Nothing failed.

## The Java runner's report had no ABI

`JavaUsbHil` wrote `"abi": null` in every report: the value was written as a literal. It now reads
the library's ABI as the Classic runner does (`JavaClassicHil.abiVersion()`). Run again with that
change, on the same unit a minute later, `usb.reads` passed and the report said ABI 40; that run's
commit is `d4efad08` with the change uncommitted (`+dirty`), so the result above is the clean run's.

