# HIL, Java over USB with the runner on SerialLink: a Shimmer3 in its dock and a Shimmer3R, from a Mac

- **When:** 2026-12-16
- **Commit:** `061df06c` on `DEV-1134_java_usb_runner_serial_link`, the runner's fix, on `main` at
  `e9eb4f6` (the restructure by product family); the checkout clean
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** the library 0.1.0 (ABI 44), built in this checkout; OpenJDK 17.0.21 (Homebrew);
  jSerialComm 2.11.4; Rust 1.99.0
- **Units:**
  - Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, MAC D8478F04BE69, in a
    Shimmer3 basic dock (an FTDI FT2232H) on the Mac's USB, on the dock's second port
  - Shimmer3R-EB67: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, MAC E7E04EC1EB67, on
    the Mac's USB-C

| What | Result |
|---|---|
| `hilTest` (the runners' offline tests) | passed: 28 |
| `usb.reads` (java, USB), BE69 in its dock, `/dev/cu.usbserial-<serial>1` | passed, 1 run: battery, clock, Bluetooth module and configuration read |
| `usb.reads` (java, USB), EB67, `/dev/cu.usbmodem2068326031432` | passed, 1 run: battery, clock, Bluetooth module and configuration read |

```
cd bindings/java
./gradlew hilTest
./gradlew hilUsb -PhilArgs="/dev/cu.usbserial-<serial>1"
./gradlew hilUsb -PhilArgs="/dev/cu.usbmodem2068326031432"
```

**Not run:**

- **`usb.config_write` (`--write`):** it is opt-in, and no configuration write was asked for. Its
  writes go through the same `SerialLink.write` as the reads'.
- **Linux and Windows:** the runner no longer needs `stty` and no longer refuses Windows, but it
  has run only on this Mac.

## Findings

Nothing failed.

## Notes

- **What changed:** the runner set the port up with `stty -f <port> 115200 raw -echo` and opened
  it as a file. macOS puts a serial port back to 9600 baud when `stty` closes it, so on BE69's dock
  it failed 3 of 3 earlier today
  ([2026-12-16-macmini-m4-hil-usb-be69-dock.md](2026-12-16-macmini-m4-hil-usb-be69-dock.md)). It
  now opens the port with the binding's `SerialLink.openUsb`, as Java Shimmer Capture does: 115200
  baud, 8N1, RTS asserted, and DTR from the port's USB vendor, so deasserted on the dock's FTDI port
  and asserted on EB67's. The settings are made on the handle it keeps open.
- **Earlier runs, the same result:** the two runs passed on the uncommitted change, and again at
  `061df06` with the library loaded from another checkout of `e9eb4f6`. Their reports have no ABI,
  because the runner looks the library up by name in this checkout's `target/release`. The table's
  runs used this checkout's own build, and their reports say ABI 44.
