# HIL, swift: usb.reads

- **When:** 2026-12-14
- **Commit:** `d4d25d9cb30fe995b7c87801493db4ba5a5d0222`
- **Where:** macmini-m4, macOS Version 26.6.2 (Build 25G83)
- **Toolchains:** the library 0.1.0 (ABI 40); Swift 6.3.3, Xcode 26.6, Rust 1.99.0; EB67 docked over USB-C
- **Units:** /dev/cu.usbmodem2068326031432: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, MAC E7E04EC1EB67

| What | Result |
|---|---|
| `usb.reads` (swift, USB) | passed, 1 run(s): /dev/cu.usbmodem2068326031432 usb: battery, clock, Bluetooth module and configuration read |

**Not run:** usb.config_write: in the opt-in writes group, not asked for; A Shimmer3: BE69 was flat

## Findings

Nothing failed.
