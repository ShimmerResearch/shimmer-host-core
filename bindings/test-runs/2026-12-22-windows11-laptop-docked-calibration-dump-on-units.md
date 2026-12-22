# The calibration a docked unit holds in RAM, read and cleared on a Shimmer3 and a Shimmer3R (DEV-1827)

- **When:** 2026-12-22
- **Commit:** `06604af9` (`DEV-1827_dock_calib_dump`), which reports C ABI 48; the checkout clean
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (GNU), the core built with `cargo build --release`; Python 3.10.11,
  pyserial 3.5
- **Units,** both in a Base6, batteries full, an SD card in each:
  - Shimmer3-A615 (LogAndStream v1.01.016, RN4678)
  - Shimmer3R-10E0 (LogAndStream v1.01.031, IF820)
- **Firmware with the dock property:** no release has it, so each unit was also run on a test build
  of log-and-stream-common `b21d288`, DEV-1826's branch. The merged change (`e6cc7ce`) has the same
  calibration and dock code. The builds report v1.01.016 and v1.01.032.

A script made every request under test through the Python binding's `DockProtocol`. What it answered
was checked against code that shares nothing with the library: log-and-stream-common's `Test/hil`
dock and Bluetooth modules, and the card's own file, read through the base's card reader. The
calibrations written over Bluetooth were the low-noise accelerometer's, with one offset moved by 1
or 2. The script is not in the repository.

## What ran

| What | Shimmer3 | Shimmer3R |
|---|---|---|
| On the release: the flags, the image and the clear are each refused as BAD_COMMAND, "not supported", with the dock READY; a battery read then completes | passed | passed |
| The configuration read while connecting is what the firmware's own reader gives | passed | passed |
| The flags alone: clear, no bytes | passed | passed |
| The image read whole: the bytes, flags and count the firmware's own reader gives, and the bytes Bluetooth's GET_CALIB_DUMP gives | passed, 637 bytes | passed, 670 bytes |
| A calibration written over Bluetooth sets the flag and moves the count; the image holds it | passed | passed |
| A Bluetooth write between two pages: one DISCARDED, read again, complete, and the image is the new one | passed | passed |
| A Bluetooth write during each of three reads: CHANGED_DURING_READ, no image, the dock READY | passed | passed |
| **Undocked with the flag set:** the card's file is then the image that was in RAM, byte for byte, and the flag is clear | passed | passed |
| Another Bluetooth write, then the first file put back on the card and `clear_calibration_flag`: complete, the flag clear, the RAM image still the newer one | passed | passed |
| **Undocked with the flag cleared:** the unit's image is then the card's file, byte for byte, and Bluetooth reads that file's calibration | passed | passed |

The rows are 20 checks on each unit, and all of them passed. Both units were lifted out of the base by
hand, twice, and were out for at least 10 seconds each time.

The script's other five checks were of the units being left as found. The Shimmer3's two passed and
the Shimmer3R's three failed, which is the first finding.

## Findings

- **Flashing a Shimmer3R through a base erases its configuration.** The Shimmer3R's configuration
  bytes and its card's `sdlog.cfg` were not as found after the run. It keeps both its configuration
  and its calibration in the STM32's internal flash (`hal_Infomem.c`), and flashing through the
  base's bootloader lines erases all of that. The unit started on the firmware's defaults, and the
  first undock wrote them to `sdlog.cfg`. It is not the library's doing: the library wrote no
  configuration in this run. The configuration and `sdlog.cfg` were put back afterwards from the
  script's backups. The configuration bytes held through a reset, apart from bit 0 of byte 230, the
  flag that a configuration write sets and the next undock clears. Every calibration value in RAM was
  the card file's.
- **A clear flag does not mean that the image and the card's file are the same.** After it started
  docked, the Shimmer3's image was 637 bytes with the flag clear, and its card's file 571. A unit
  that starts docked cannot read its card, so it makes its image from its defaults and stored configuration. The flag
  still says what undocking will do: it loaded the 571-byte file.
- **An undock does not reset the count.** Writing the image to the card left it alone, and loading the
  card's file moved it on by one, on both units.

## Not run

- **A single dock.** Both units were in a Base6.
- **USB-C.** The flag never sets there; the firmware's own runs cover it (DEV-1829).
- **The flow in [bindings/HOST.md](../HOST.md#the-calibration-a-docked-unit-holds-in-ram) as a
  whole.** Giving the image to the configuration is not in this branch (DEV-1828).
- **The other bindings** on a unit.
