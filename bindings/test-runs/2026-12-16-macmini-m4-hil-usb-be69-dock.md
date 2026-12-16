# HIL, Swift, C# and Java over USB: Shimmer3-BE69 in a Shimmer3 basic dock, from a Mac

- **When:** 2026-12-16
- **Commit:** `e5d9da69f4f0259f7dd6e0e37290da68274224b3`, the checkout clean
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** the library 0.1.0 (ABI 43); Apple Swift 6.3.3; .NET 10.0.403; OpenJDK 17.0.21
  (Homebrew); Rust 1.99.0
- **Units:** Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, MAC
  D8478F04BE69, in a Shimmer3 basic dock (Base1: an FTDI FT2232H, 0403:6010) on the Mac's USB.
  The dock gives two ports, `/dev/cu.usbserial-<serial>0` and `…1`; every run here used `…1`,
  the Shimmer's UART

| What | Result |
|---|---|
| `usb.reads` (swift, USB) | passed, 1 run: battery, clock, Bluetooth module and configuration read |
| `usb.reads` (csharp, USB) | passed, 1 run: battery, clock, Bluetooth module and configuration read |
| `usb.reads` (java, USB) | **failed**, 3 runs of 3: `connect: no reply to READ MAIN_PROCESSOR MAC within 500 ms` |

```
bindings/swift/build-xcframework.sh
swift run -c release --package-path hil/swift-usb SwiftUsbHIL /dev/cu.usbserial-<serial>1
dotnet run --project hil/csharp-usb -c Release -- /dev/cu.usbserial-<serial>1
cd bindings/java && ./gradlew hilUsb -PhilArgs="/dev/cu.usbserial-<serial>1"
```

**Not run:**

- **`usb.config_write`, in every binding:** it is opt-in (`--write`, or `-m write` in Python), and
  no configuration write was asked for.
- **Python:** its one USB item is `usb.config_write`, so with no write there was nothing to run.
  `python -m pytest hil` with a rig file naming the dock's port gave 70 passed, 9 skipped and
  4 deselected, none of them on the unit.
- **The Capture apps:** Swift's and the Avalonia app have no USB link.

## Findings

- **Java's USB runner talks to a Shimmer3's dock at 9600 baud, not 115200, on macOS.**
  `JavaUsbHil` doesn't open the port through the binding's `SerialLink`. It runs
  `stty -f <port> 115200 raw -echo` and then opens the device as plain files. macOS puts a
  serial port back to its defaults when the last handle closes, so the setting goes with `stty`'s
  handle: `stty -f <port> speed` straight after reads 9600. The runner then writes at 9600 and the
  dock never answers. Opened through jSerialComm, the library under the binding's
  `SerialLink`, the same port answered every time. A Shimmer3R's USB-C port is CDC-ACM, which ignores the baud
  rate, so the runner passes on a Shimmer3R
  ([2026-12-16-macmini-m4-hil-java-usb-write.md](2026-12-16-macmini-m4-hil-java-usb-write.md)).
  The defect is in the HIL runner, not the binding. The fix is for the runner to open the port
  with `SerialLink`, or set the port up on its own open handle. Linux keeps a port's settings
  across closes, so the runner may pass there; it hasn't been tried.

## Notes

- **The dock's first port is not to be opened.** Opening `…0` (with RTS asserted, as any of the
  bindings would) held BE69 stopped: its Bluetooth went quiet and its LED stayed solid blue until
  the unit was taken out of the dock, when it went through its boot sequence. No power cycle was
  needed. The first port is probably the bootloader's, its control lines wired to the MSP430's
  reset and bootloader pins: `bindings/HOST.md` says so of the SR9 Span, the same FT2232H, which
  the Java driver names for both. Two Java runs on `…0` failed
  that way. They are left out of the table because the runs pointed at the wrong port, not
  because of a binding.
- **Two earlier runs on `…1` failed while BE69 was held,** before it was undocked: C#'s
  `usb.reads` and one Java run, both with the same `no reply` error. After the undock, C# passed
  on its first run. These two are left out of the table too.
- **Nothing else held the port.** Consensys was closed, and `lsof` showed nothing on either port
  before each run. Consensys on macOS sees the docked unit through the same dock.
- **The dock's reply:** checked by hand with pyserial, jSerialComm and .NET's `SerialPort` on `…1`:
  the 13-byte reply to `READ MAIN_PROCESSOR MAC` came about 18 ms after the request, with DTR
  asserted and with it deasserted.
- **C#'s `SerialLink` asserts DTR on every port.** `bindings/HOST.md` says each binding's USB
  link leaves DTR deasserted on an FTDI port (a Shimmer3's dock) as Consensys does. C#'s
  doesn't; the dock answered either way, so the difference did not fail anything here.
- **The unit:** charging in the dock, 3.86 to 4.00 V. The web page's run on the same dock passed
  at `web-v0.1.0`
  ([2026-12-16-macmini-m4-hil-web-gate-usb-be69.md](2026-12-16-macmini-m4-hil-web-gate-usb-be69.md)).
