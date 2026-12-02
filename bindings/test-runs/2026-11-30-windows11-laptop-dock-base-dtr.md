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
| **A dock and a base on the bench** | Run later: a single dock 2026-12-01 and a Base6 2026-12-02, in the bench sections below |

## On the bench: a Shimmer3 in a single dock, 2026-12-01

- **Commit:** this branch with main at `45b7787` merged, the library built from it (MSVC host)
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Business 10.0.26200; Python
  3.10.5 with pyserial
- **Unit:** a Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.013, in a single dock: an FTDI FT2232
  (`0403:6010`), its two ports COM29 (A) and COM30 (B)
- **What ran:** a script through the Python binding's `DockProtocol`, the port opened as this
  branch's `UsbSerialLink` opens it (built unopened, RTS asserted, DTR set, then opened). Three
  passes on each port: DTR as the rule gives it for the port's vendor (deasserted), then asserted,
  then deasserted again. Each pass: the dock handshake (MAC, versions, the ID page, the
  configuration, the Bluetooth module's version, the battery, the clock), then a battery read and a
  clock read. Nothing written to the unit.

| Port | DTR deasserted | DTR asserted | DTR deasserted again |
|---|---|---|---|
| COM30 (B) | READY in 0.36 s: MAC, identity (SR48-4-2, v1.01.013), configuration 384 bytes, battery 4.19 V, clock | READY in 0.39 s, the same | READY in 0.38 s, the same |
| COM29 (A) | no reply to READ MAC (asked twice) | no reply | no reply |

Port B is the Shimmer's UART: the unit answers with DTR deasserted, as Consensys opens it, and as
well with it asserted. Its clock read kept counting across the three passes, so the line changing
did not reset it. Port A does not answer the dock protocol in either state.

So a Shimmer3 in a single dock is not held in reset by DTR deasserted, on its UART port. The other
host's note that it is was not borne out here.

**Still owed then:** the Base6's command port and Shimmer UART with DTR deasserted; no base was connected (run the next day, below).

## On the bench: a Base6, 2026-12-02

- **Commit:** main at `1282147` (C ABI 33, this change merged), the library built from it (MSVC
  host)
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Business 10.0.26200; Python
  3.10.5 with pyserial 3.5
- **Base:** a Base6 (hardware 2, firmware 0.1.0), an FTDI FT4232H (`0403:6011`): its command port on
  channel B (COM44) and the Shimmer's UART on channel D (COM46), as `bindings/HOST.md` says
- **Unit:** slot 6, the same Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.013; the other five slots
  empty
- **What ran:** `hil/base_hil.py --command-port COM44 --uart-port COM46`, which opens both ports as
  this change does (RTS asserted, DTR deasserted), through a wrapper that left out
  `base.select_sd`: that item routes the slot's SD card to the PC as a drive, which this check did
  not need. No `--write`. 27 s.

| Item | Result |
|---|---|
| `base.connect` | pass: the Base6's version (`SDV$`), 6 slots; its occupancy (`SDQ$`), slot 6 holds a Shimmer |
| `base.active_slot` | pass: slot 6 routed with its SD card, as the base was left before the run |
| `base.select` | pass: slot 6 without its SD card, settled in 2.0 s; the Shimmer's dock handshake on its UART (SR48-4-2, v1.01.013), battery 4.18 V, configuration 384 bytes; released |
| `base.resend` | pass: `SDQ$` and `SDP,06$` with their first byte cut refused (`E`) and answered on try 2; `SDP$` short its `$` unanswered and answered on the next try |
| `base.release` | pass: every slot released, none routed |
| `base.select_sd` | not run (see above) |

Both of the base's ports answer with DTR deasserted, as Consensys opens them (`SmartDockUart`'s
`setParams`, and `SerialPortCommJssc`'s default for the Shimmer's UART). The run ended with every
slot released, where it had found slot 6 routed with its SD card.
