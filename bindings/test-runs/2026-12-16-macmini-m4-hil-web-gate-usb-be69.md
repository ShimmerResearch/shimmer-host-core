# HIL, web, the release gate at `web-v0.1.0`: Shimmer3-BE69 in its dock over USB in Chrome on a Mac

- **When:** 2026-12-16
- **Commit:** `a185b8fb8c3ecd1996318988897bad1c0cfe678c` (the tag `web-v0.1.0`), the checkout clean
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** the library 0.1.0 (ABI 39); Chrome 159.0.8154.59 (a new profile, the port picked
  in Chrome's chooser); Node v26.13.0; Rust 1.99.0
- **Units:** Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, MAC
  D8478F04BE69, in a Shimmer3 basic dock (Base1: an FTDI FT2232H) on the Mac's USB, on the dock's
  second port, the Shimmer's UART

| What | Result |
|---|---|
| `classic.idle_start` (web, USB) | not covered, 1 run(s): a Bluetooth Classic check |
| `config.sampling_rate` (web, USB) | not covered, 1 run(s): a Bluetooth write; over USB, usb.config_write (--write) |
| `link.data_rate` (web, USB) | not covered, 1 run(s): the data-rate test measures a Bluetooth link |
| `link.reconnect_loop` (web, USB) | not covered, 1 run(s): over USB the dock protocol cannot stream: run hil.mjs over BLE or Bluetooth Classic; a fresh link's handshake is usb.connect |
| `smoke.quick` (web, USB) | not covered, 1 run(s): over USB the dock protocol cannot stream: run hil.mjs over BLE or Bluetooth Classic |
| `stream.in_stream` (web, USB) | not covered, 1 run(s): over USB the dock protocol cannot stream: run hil.mjs over BLE or Bluetooth Classic |
| `stream.rest` (web, USB) | not covered, 1 run(s): over USB the dock protocol cannot stream: run hil.mjs over BLE or Bluetooth Classic |
| `usb.config_write` (web, USB) | not covered, 1 run(s): opt-in: run with --write |
| `usb.connect` (web, USB) | passed, 1 run(s): Shimmer_BE69: READY in 0.2 s; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, MAC D8478F04BE69, 51.2 Hz |
| `usb.greyed_out` (web, USB) | passed, 1 run(s): 22 of 22 controls greyed out, each saying why |
| `usb.reads` (web, USB) | passed, 1 run(s): battery 4.00 V, 86 %, charging; clock 16/12/2026, 14:27:46.090, −0.213 s (round trip 12 ms) from this computer's; Bluetooth module RN4678 V1.23 06/30/2021 (c)Microchip Technology Inc; configuration read, sensors on: accel_ln, gyro, mag, battery |

```
cd bindings/typescript && npm run build
node examples/capture/hil-serial.mjs --transport usb --allow --profile <a new profile>
node examples/capture/hil-serial.mjs --transport usb --unit Shimmer3-BE69 --profile <the same profile>
```

Both were started from Terminal (below).

**Not run:** not covered: `classic.idle_start`, `config.sampling_rate`, `link.data_rate`,
`link.reconnect_loop`, `smoke.quick`, `stream.in_stream`, `stream.rest`, `usb.config_write` (the
reasons are in the table)

- **`usb.config_write`:** it is opt-in (`--write`). The gate's quick group leaves it out, as the
  Windows gate run at the tag did.
- **The gate's status:** `hostcore-hil (web)` was not posted on the commit.

## Findings

Nothing failed.

## Notes

- **The unit was checked by hand.** At the tag the runner does not check `--unit` against the MAC
  it reads ([2026-12-15-macmini-m4-web-serial-runner.md](2026-12-15-macmini-m4-web-serial-runner.md)).
  `usb.connect` read MAC D8478F04BE69, which is BE69.
- **The port picked:** the dock's second port (`/dev/cu.usbserial-<serial>1`). Chrome's chooser
  lists both of the dock's ports under the same name, "SHIMMER USB READER", and only the port path
  tells them apart. Opening the first port holds a docked Shimmer3 stopped until it is undocked
  ([2026-12-16-macmini-m4-hil-usb-be69-dock.md](2026-12-16-macmini-m4-hil-usb-be69-dock.md)).
- **Chrome has to be started from Terminal on macOS.** Started from another app with no Bluetooth
  usage description, Chrome was killed by macOS as the chooser opened: Chrome's serial chooser
  also looks for Bluetooth serial ports, and macOS checks that against the app that started Chrome.
  Started from Terminal, it ran.
- **The first `--allow` timed out:** no port was picked in its 10 minutes. The second one, with
  a new Chrome, saved the pick.
- **The unit:** 4.00 V, 86 %, charging. Its clock was 0.213 s behind the Mac's (round trip 12 ms).

## What it means for the gate

- **macOS over USB, at `web-v0.1.0`:** the 3 items the dock protocol covers (`usb.connect`,
  `usb.reads`, `usb.greyed_out`) have now passed on a Shimmer3 in its dock and on a Shimmer3R
  ([2026-12-16-macmini-m4-hil-web-gate-usb-eb67.md](2026-12-16-macmini-m4-hil-web-gate-usb-eb67.md)).
  The other 8 are Bluetooth or streaming items, which USB doesn't run.
- **macOS over BLE, at the tag:** passed on both units
  ([2026-12-16-macmini-m4-hil-web-gate-be69.md](2026-12-16-macmini-m4-hil-web-gate-be69.md)).
- **Windows:** BLE, Classic and USB passed at the tag on 2026-12-10, USB on a Shimmer3R and a
  docked Shimmer3.
