# HIL, csharp: usb.config_write and usb.reads on Shimmer3R-EB67 over USB-C, from a Mac

- **When:** 2026-12-16
- **Commit:** `a56e60eaf83f029f0423eaf71c5506b3ad9c9b19`
- **Where:** macmini-m4, macOS 26.6.2
- **Toolchains:** the library 0.1.0 (ABI 43); the .NET 10.0.403 SDK (runtime 10.0.14; the runner targets net8.0), Rust 1.99.0; EB67 on the Mac's USB-C
- **Units:** Shimmer3R-EB67 on `/dev/cu.usbmodem2068326031432`: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, MAC E7E04EC1EB67

| What | Result |
|---|---|
| `usb.config_write` (csharp, USB) | passed, 1 run(s): /dev/cu.usbmodem2068326031432 usb: rtc_error_leds toggled, read back, restored, and read again on a fresh link |
| `usb.reads` (csharp, USB) | passed, 1 run(s): /dev/cu.usbmodem2068326031432 usb: battery, clock, Bluetooth module and configuration read |

```
cargo build --release
dotnet run --project hil/csharp-usb/CSharpUsbHil.csproj -- /dev/cu.usbmodem<n> --write
```

**Not run:** a Shimmer3 in its dock: none was on the Mac.

## Findings

Nothing failed.

## Notes

- **The first `usb.config_write` from the C# runner on a Mac.** On 2026-12-14 it ran `usb.reads`
  alone on this unit ([2026-12-14-macmini-m4-hil-csharp-java.md](2026-12-14-macmini-m4-hil-csharp-java.md)).
  A configuration write through the C# binding was last checked on this Mac by hand, on
  Shimmer3R-2F31, on 2026-11-05 ([2026-11-05-macmini-m4-hil-physical.md](2026-11-05-macmini-m4-hil-physical.md)).
  The Java runner's write passed on the same unit ten minutes before
  ([2026-12-16-macmini-m4-hil-java-usb-write.md](2026-12-16-macmini-m4-hil-java-usb-write.md)).
- **The clock read 2026-12-16** before the write, where on 2026-12-15 it read 2000-01-01: the Java
  run's configuration write had set it, as the dock protocol does before each write. This run's
  write set it again.
- **The charger status still read "bad battery"** (status byte 0x00), at 4.09 V and 93.8 %.
