# Python: the serial links in the package, Session.serial and DockSession (DEV-1753)

- **When:** 2026-12-16
- **Commit:** this change (`DEV-1753_serial_link`), on `main` at `ac166da2`, C ABI 44
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 44), built by `cargo build --release` from `ac166da2` with Rust 1.99.0
  (GNU host); Python 3.10.11 with pytest 9.2.0 and pyserial 3.5
- **Hardware:**
  - Shimmer3R-7A62: Shimmer3R IMU (SR31-11-1), LogAndStream v1.01.031, over Classic (COM45) and over USB-C
    (COM87).
  - Shimmer3R-3D0A: Shimmer3R IMU (SR31-11-1), LogAndStream v1.01.031, over USB-C (COM85).
  - Shimmer3R-F3F8: Shimmer3R ECG/EMG/Resp (SR47-7-1), LogAndStream v1.01.030, over USB-C (COM84).

The Bluetooth Classic and USB serial links move from the capture example into the package
(`shimmer_host_core.serial`, through pyserial). `Session.serial(port)` runs a session over Classic, and
`DockSession` runs the dock protocol on a port from ordinary code (`DockSession.usb(port)`). The capture
example's links, and so the HIL's, are now subclasses of the package's.

| What | Result |
|---|---|
| `python -m pytest`, in `bindings/python` | passed, 731; 7 skipped (no PySide6 in the environment). `tests/test_serial.py` 8 of 8 and `tests/test_dock_session.py` 17 of 17 among them |
| `python -m pytest hil` (no rig file, so no unit is tested) | passed, 70; 9 skipped |
| `DockSession.usb("COM87")`, Shimmer3R-7A62: identity, battery, clock, clock set time, Bluetooth module version, configuration and names read | passed: READY in 0.39 s; 4.16 V; its clock within 1 s of this computer's; `CYW20820 app=v01.04.18.18, ..., build=test_254`; 256 Hz; 384 configuration bytes; a valid name record. DTR and RTS asserted (an ST port) |
| The same on COM85, Shimmer3R-3D0A | passed: READY in 0.39 s; 4.19 V; the same module build; 256 Hz; a valid name record |
| The same on COM84, Shimmer3R-F3F8 | passed: READY in 0.42 s; 1.46 V, 0 % (that unit runs with no battery); `app=v01.04.16.16`; 512 Hz; a valid name record |
| `Session.serial("COM45")`, Shimmer3R-7A62: the handshake, the battery, a 3 s stream | passed: READY in 3.0 s, `Classic, COM45`; 4.16 V; 740 samples at 256 Hz; READY again after the stop |
| `DockSession.usb("COM5")`, the single dock (an FTDI port, so DTR left down) | not answered: the device's MAC read went unanswered in 500 ms. Nobody checked whether a unit was in the dock |
| `python tools/check_docs.py` on the changed docs | 0 errors, 0 warnings |

**Not run:**

- **Any write on a device:** the clock, a configuration, the names, the expansion board and the factory test
  ran only against the dock traces.
- **A Shimmer3 in its dock:** the single dock gave no answer (above).
- **Classic on a Shimmer3**, and Classic on macOS and Linux: the link is the one the capture example and the HIL
  have used there, but not through the package.
- **Counting the samples lost on Classic:** the stream ran to show that the link carries one, not to measure it.
  The HIL's `stream.*` items measure that, over the same link.

## Findings

- **`SerialLink` keeps a READY link awake** (`keep_alive` True), as `Session` already did for a link that says
  nothing. **`UsbSerialLink` does not** (`keep_alive` False), because `DockProtocol` has no keep-alive.
