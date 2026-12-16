# HIL, web: classic.idle_start, config.sampling_rate, link.data_rate, link.reconnect_loop, smoke.quick, stream.in_stream, stream.rest, usb.config_write, usb.connect, usb.greyed_out, usb.reads

- **When:** 2026-12-15
- **Commit:** `23b1a965a76940cad99f8a907778d3ab4783d2dc`
- **Where:** macmini-m4, Darwin 25.6.0
- **Toolchains:** the library 0.1.0 (ABI 40); Chrome/159.0.8154.59; Node v26.13.0
- **Units:** Shimmer3R-EB67: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, MAC E7E04EC1EB67

| What | Result |
|---|---|
| `classic.idle_start` (web, USB) | not covered, 1 run(s): Shimmer3R-EB67 usb: a Bluetooth Classic check |
| `config.sampling_rate` (web, USB) | not covered, 1 run(s): Shimmer3R-EB67 usb: a Bluetooth write; over USB, usb.config_write (--write) |
| `link.data_rate` (web, USB) | not covered, 1 run(s): Shimmer3R-EB67 usb: the data-rate test measures a Bluetooth link |
| `link.reconnect_loop` (web, USB) | not covered, 1 run(s): Shimmer3R-EB67 usb: over USB the dock protocol cannot stream: run hil.mjs over BLE or Bluetooth Classic; a fresh link's handshake is usb.connect |
| `smoke.quick` (web, USB) | not covered, 1 run(s): Shimmer3R-EB67 usb: over USB the dock protocol cannot stream: run hil.mjs over BLE or Bluetooth Classic |
| `stream.in_stream` (web, USB) | not covered, 1 run(s): Shimmer3R-EB67 usb: over USB the dock protocol cannot stream: run hil.mjs over BLE or Bluetooth Classic |
| `stream.rest` (web, USB) | not covered, 1 run(s): Shimmer3R-EB67 usb: over USB the dock protocol cannot stream: run hil.mjs over BLE or Bluetooth Classic |
| `usb.config_write` (web, USB) | not covered, 1 run(s): Shimmer3R-EB67 usb: opt-in: run with --write |
| `usb.connect` (web, USB) | passed, 1 run(s): Shimmer3R-EB67 usb: Shimmer_EB67: READY in 0.1 s; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, MAC E7E04EC1EB67, 51.2 Hz |
| `usb.greyed_out` (web, USB) | passed, 1 run(s): Shimmer3R-EB67 usb: 22 of 22 controls greyed out, each saying why |
| `usb.reads` (web, USB) | passed, 1 run(s): Shimmer3R-EB67 usb: battery 3.52 V, 0 %, charging; clock 01/01/2000, 08:04:25.785, −9845 d 11:03:27.041 (round trip 1 ms) from this computer's; Bluetooth module CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1; configuration read, sensors on: accel_ln, gyro, mag, battery |

**Not run:** not covered: `classic.idle_start` (web), `config.sampling_rate` (web), `link.data_rate` (web), `link.reconnect_loop` (web), `smoke.quick` (web), `stream.in_stream` (web), `stream.rest` (web), `usb.config_write` (web) (the reasons are in the table); usb.config_write: opt-in, and the routine HIL writes nothing to a unit; A Shimmer3 in its dock: none was on USB

## Findings

Nothing failed.

## What it means

- **Over USB, the web page passed the 3 items the dock protocol covers** (`usb.connect`,
  `usb.reads`, `usb.greyed_out`) on a Shimmer3R through its USB-C port, in Chrome over Web Serial.
  The other 8 are Bluetooth or streaming items, which a USB link cannot run. This is the first web
  run over USB from a Mac since 2026-11-05.
- **The unit had been flat:** it read 3.52 V and 0 %, charging, and its clock read 2000-01-01, so
  its real-time clock had been lost. The reads passed as the items define them.
- **The run before this one was the same pass under the wrong name.** It was started with
  `--unit Shimmer3R-3B67`, and its report named the unit that way though the MAC is EB67's: over
  USB, `--unit` only labels the report, and the runner does not check it against the MAC that
  `usb.connect` reads. It was rerun with the right name 17 s later, and this file is that run.
- **The port had to be allowed from Terminal.** Chrome's serial-port chooser also lists Bluetooth
  ports, so it asks for Bluetooth. A bench Chrome started from a process macOS has not let use
  Bluetooth is stopped by macOS (a TCC privacy abort) as the chooser opens. Started from Terminal,
  which may use Bluetooth, the chooser opened and the port was allowed. Later runs need no chooser.
