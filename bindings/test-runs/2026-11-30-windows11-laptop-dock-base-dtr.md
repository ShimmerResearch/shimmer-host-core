# Dock and base ports open with DTR as Consensys sets it: the bindings' USB links, no hardware

- **When:** 2026-11-30
- **Commit:** branch `DEV-1634_dock_base_dtr_as_consensys`, one commit on main at `c4b0cbe`
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 from `rust-toolchain.toml`, the GNU toolchain for the native library
  (this machine has no MSVC linker) and `wasm32-unknown-unknown`; Node 24.16.0 and TypeScript 5.9.3;
  Python 3.10.11; JDK 21
- **Units:** none.

## What changed

A port that speaks the dock protocol now opens with DTR set as Consensys sets it, from the port's
USB vendor:

| Port | DTR | Consensys |
|---|---|---|
| A Shimmer3's dock (FTDI FT2232, 0403:6010) | deasserted | `SerialPortCommJssc`'s default |
| A base's command port and Shimmer UART (FTDI FT4232H, 0403:6011) | deasserted | `SmartDockUart`'s `setParams`, and `SerialPortCommJssc`'s default |
| A Shimmer3R's USB-C port (0483:5710), or a port with no USB vendor | asserted | `BasicDock.initialiseDock`, `setDtrOnConnect` for a Shimmer3R |

RTS is asserted on all of them, as before.

Each binding before this change:
- **TypeScript:** `UsbSerialLink` asserted DTR unless the host passed `dataTerminalReady: false`. Now its default follows the port's `usbVendorId` (`dockDataTerminalReady`), and the option still wins.
- **Java:** `SerialLink.openUsb` always asserted it. It now clears DTR on an FTDI port.
- **Python capture example:** `UsbSerialLink` always asserted it. It now sets DTR before the port opens, from the port's vendor.
- **C#:** `SerialLink` is a Bluetooth Classic link only, so it is unchanged.

Bluetooth Classic serial ports are unchanged in every binding.

`bindings/HOST.md` says how each USB link sets DTR. The C ABI and the library are unchanged.

## The tests

| Suite | Command | Result |
|---|---|---|
| TypeScript | `npm run typecheck`, `npm run build`, `npm test` in `bindings/typescript` | Typecheck and build clean; 505 of 505 passed. One is new: `test/dock.test.ts`, "by default DTR follows the port's USB vendor", covering FTDI → off, 0483 → on, no vendor → on, and the option winning both ways |
| Python capture | `python -m pytest tests/test_capture.py`, the library from `target/release` | 60 of 60 passed. One is new: the USB link's DTR rule |
| Java | `gradlew compileSerialJava compileCaptureJava` | Compiled. The serial link has no tests of its own |

## Not run here, and why

| What | Why |
|---|---|
| Core (Rust), the C ABI and the trace replays | Nothing in the library changed |
| The rest of Python's and Java's tests, and C#'s | Their code is unchanged: only the serial links and their docs changed |
| React Native | It has no serial link |
| Swift, Dart | Not on this machine, and they have no USB link |
| **A dock and a base on the bench** | Not run yet. The open question is whether a Shimmer3 in a single dock answers with DTR deasserted, as Consensys opens it, or is held in reset, as another host's note says. The Base6's ports need the same check. Until a bench run says so, this change rests on Consensys's code |
