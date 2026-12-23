# C ABI 49 on units: the calibrations a host gives, over a dock, on a Shimmer3R and a Shimmer3 (DEV-1801)

- **When:** 2026-12-22
- **Commit:** `9236b9ee`, DEV-1801's branch with `main` at `94b844ac` merged in, C ABI 49; the
  checkout clean
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (GNU), the core built with `cargo build --release`; Python 3.10.11,
  pyserial 3.5
- **Units:**
  - Shimmer3R-3D0A (SR31-11-1, LogAndStream v1.01.032) over its USB-C, on a hub whose ports can be
    switched off
  - Shimmer3-A615 (SR49-3-1, LogAndStream v1.01.016) in slot 1 of a Base6

A script used the Python binding for every step: the configuration read and written with
`DockProtocol`, and `Configuration`'s `apply_calibration_dump`, `set_calibration_for_range` and
`calibration_dump`. After each write and each undock, a second reader that shares no code with the
library (log-and-stream-common's `Test/hil` dock code) read the configuration bytes back: they were
the bytes written, and after each undock the library's own read matched it. The script is not in the repository.

To undock, the Shimmer3R's hub port was switched off (it has a battery), and the Shimmer3 was
lifted out of the base by hand. Neither was connected over Bluetooth during the run.

## What ran

| Unit, step | Result |
|---|---|
| Shimmer3R: change | 17 of 17 checks passed |
| Shimmer3R: the file not written back | 6 of 6 |
| Shimmer3R: put back | 6 of 6 |
| Shimmer3: change | 16 of 17; the one that failed is the first finding below |
| Shimmer3: put back | 6 of 6 |

**Change.** The card's `calib_<XXXX>` was given a gyro calibration for range setting 3
(setting 1 was in use) that could not be mistaken for a default, then:

1. The file was read off the card and given to the library. With no file given, changing the
   gyro to setting 3 writes that range's default. With it, the change writes the planted calibration.
2. A calibration was typed for the wide-range accelerometer's setting 2, which was not in use. No
   byte changed until the range did, and then the block took it.
3. The configuration was written over the dock, then `calibration_dump()` to the card.
4. The unit was undocked, docked again and read. Both ranges and both calibration blocks were as
   set, and so was every other byte. The card's file held both calibrations, the typed one dated by
   the host's clock.

**The file not written back** (Shimmer3R only). A calibration was typed for the low-noise
accelerometer's range in use, and only the configuration was written. The unit held it while docked,
and the undock set the block back from the file, as
[docs/SHIMMER3_CONFIGURATION.md](../../docs/SHIMMER3_CONFIGURATION.md) says.

**Put back.** Each unit's own file and ranges were written back the same way. After another undock,
the card's file was the one from before the run, byte for byte. So were the configuration bytes,
except the Shimmer3's byte 230, a flag any undock clears once it has written `sdlog.cfg`.

## Findings

- **The Shimmer3 did not leave the file as the library wrote it:** 571 bytes against 340. The
  library's dump had left out the LSM303 mag's ranges 1 to 7, and at undock the firmware put them
  back as defaults (`ShimCalib_repairLsm303MagDefaults`). Nothing was lost, because they were
  defaults before. A calibration of the unit's own for one of those ranges would have come back as
  the default.
- **A Shimmer3's alternative accelerometer and mag calibrations are lost from the card.** The file
  was also given dated calibrations for sensors 33 and 34. `calibration_dump()` leaves both out, and
  after the undock the card's file held neither. The firmware puts back only the LSM303 mag's.
- **The Shimmer3R's file lost sensor 41's four records** (538 bytes against 670). This board has no
  LIS3MDL, and all four held defaults.

**Since the run:** the three are the library's rule, not a fault in the write. The dump holds only
the sensors and ranges the configuration has a calibration for, as the dump Consensys writes does.
[docs/SHIMMER3_CONFIGURATION.md](../../docs/SHIMMER3_CONFIGURATION.md) now says so, and what the
unit does with each gap. Keeping the records is DEV-1852.

## Not run

- **The LSM303DLHC mag's rules** (the block filed under the range set): neither unit has that part.
- **The Capture apps' Calibration file…** on a unit. The script made the library's calls itself.
- **The other bindings** on a unit.
