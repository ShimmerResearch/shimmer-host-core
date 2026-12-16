# HIL over USB on a Shimmer3 in its dock, from a Mac: Python, Java and C# configuration writes, and Swing Capture's check

- **When:** 2026-12-16
- **Commit:** `3b5c80e9` on `main`; the checkout clean
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** the library 0.1.0 (ABI 44), built in this checkout; Python 3.13.14; OpenJDK
  17.0.21 (Homebrew), jSerialComm 2.11.4; .NET SDK 10.0.403 (the runner targets net8.0); Rust 1.99.0
- **Units:** Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, MAC
  D8478F04BE69, RN4678 V1.23, in a Shimmer3 basic dock (an FTDI FT2232H) on the Mac's USB, on the
  dock's second port, `/dev/cu.usbserial-<serial>1`; charging (4.17 V, fully charged)

| What | Result |
|---|---|
| `usb.config_write` (python, USB): `python -m pytest hil -m writes_infomem -k usb --transport usb`, with a rig file naming BE69 on the dock's port | passed, 1 run: `rtc_error_leds` toggled 1 -> 0 -> 1, read back each time and on a fresh link |
| Swing Capture's check: `./gradlew runCapture -PcaptureArgs="--check usb:/dev/cu.usbserial-<serial>1"` in `bindings/java` | passed, 12 of 12 |
| `usb.reads` and `usb.config_write` (java, USB): `./gradlew hilUsb -PhilArgs="/dev/cu.usbserial-<serial>1 --write"` | passed, 2 of 2: `rtc_error_leds` toggled, read back, restored, and read again on a fresh link |
| `usb.reads` and `usb.config_write` (csharp, USB): `dotnet run --project hil/csharp-usb -c Release -- /dev/cu.usbserial-<serial>1 --write` | passed, 2 of 2: as Java's |

One runner at a time, each after the port showed no other process (`lsof`).

**Swing Capture's 12 steps:**
- connect over USB (the Shimmer3, its firmware and MAC);
- no channels and no stream over USB, the configuration's rate 51.2 Hz;
- the 14 commands the dock protocol can't do, each refused with its reason;
- read the battery: 4.17 V, 100 %, fully charged;
- read the clock: -0.041 s from the Mac's, round trip 19 ms;
- the Bluetooth module: RN4678 V1.23;
- the configuration: 36 settings, 15 sensors, no problems;
- the names;
- the clock drift, 3 samples;
- save the clock drift;
- no errors;
- disconnect.

**Not run:**

- **Swing Capture's writes:** the check leaves out everything that changes a unit, by design
  (`bindings/CAPTURE.md`).
- **The dock's first port:** never opened. It holds the Shimmer3 stopped until it is undocked
  ([2026-12-16-macmini-m4-hil-usb-be69-dock.md](2026-12-16-macmini-m4-hil-usb-be69-dock.md)).

## Findings

Nothing failed.

## Notes

- **First runs on a Shimmer3 in its dock:** Python's `usb.config_write`, Swing Capture's check,
  and Java's and C#'s `usb.config_write`. Each had run only on a Shimmer3R's USB-C port before.
- **Swing Capture's files** went to its usual folder, `Documents/Shimmer Capture/check/` in the
  user's home folder, outside the repository.
