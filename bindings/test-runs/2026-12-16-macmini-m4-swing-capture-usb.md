# Java Shimmer Capture (Swing) over USB on macOS: Shimmer3R-EB67 on its USB-C port

The first time the Swing app has run against a unit on a Mac. This run used the app's own check
(`--check`, `bindings/CAPTURE.md`'s "Checked with no hardware", README "The check"). On a real unit
the check leaves out everything that changes it. It ran once against the recorded sensor on USB,
then against EB67.

- **When:** 2026-12-16
- **Commit:** `7059f46` (main)
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** the library 0.1.0 built with Rust 1.99.0 (`cargo build --release`); OpenJDK
  17.0.21 (Homebrew); jSerialComm 2.11.4, from the binding's Gradle build
- **Units:** Shimmer3R-EB67: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, MAC
  E7E04EC1EB67, on the Mac's USB-C as `/dev/cu.usbmodem…`

```
cargo build --release
cd bindings/java
./gradlew runCapture -PcaptureArgs="--check recorded-usb usb:/dev/cu.usbmodem<n>"
```

| Device | Result | Steps |
|---|---|---|
| The recorded sensor on USB (no hardware) | passed | 19 of 19 |
| Shimmer3R-EB67 over USB-C | passed | 12 of 12 |

On EB67:

- **Connected:** Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031.
- **No stream over USB:** the configuration's rate is 51.2 Hz, with no channels.
- **Refused with a reason:** the 14 commands the dock protocol does not have, such as streaming,
  status, logging, the LED and the event markers.
- **Battery:** 4.07 V, 91.6 %, with the charger status "bad battery" (Findings).
- **Clock:** read about 9,845 days behind the Mac's, because the unit's clock was never set (it
  read 2000-01-01 in the 2026-12-15 runs). Its drift over 3 samples gave a slope of -0.00098.
  The CSV was saved.
- **Bluetooth module:** CYW20820 app v01.04.16.16.
- **Configuration:** 37 settings and 15 sensors, no problems.
- **Names:** Shimmer3R, Shimmer3R, Shimmer, Shimmer Research Ltd.
- **Disconnected** with no errors.

The recorded sensor on USB logged one `ERROR` line at its configuration write, as expected: it keeps
no write, so its read-back differs. That step passed.

## Not run

- **The window itself.** A first try opened the window and drove its device list through macOS UI
  scripting. While someone was using the Mac, that took focus from their apps and sent a keystroke
  to another window. So the run went through the app's `--check` instead, which runs the same
  device code with no window. The window's tab views over USB were not looked at.
- **Writes to the unit:** the configuration and calibration writes, the names past their read,
  setting the clock, and the factory test. The check leaves these out on a unit by design, so
  this run changed nothing on EB67.
- **A Shimmer3 in its dock:** none was on the Mac.
- **Bluetooth Classic:** Shimmer serial ports on macOS open but don't connect. Classic is tested on
  Windows.

## Findings

1. **EB67's charger status byte read 0x00, "bad battery",** at 4.07 V, 91.6 %, after about a day on
   USB. On 2026-12-15 the web USB runs on the same unit read it as charging (0x80) at 3.52 V and
   then 3.74 V. Nothing failed here. The byte is the firmware's, passed on from the charger, and
   the library only names it. Worth checking on the unit if it comes up again.
