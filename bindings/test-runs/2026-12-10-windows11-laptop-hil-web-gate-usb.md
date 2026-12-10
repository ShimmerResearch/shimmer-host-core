# HIL, web, the wave 1 gate over USB at `a185b8fb`: a Shimmer3R on its USB-C port and a Shimmer3 in its dock

- **When:** 2026-12-10
- **Commit:** `a185b8fb8c3ecd1996318988897bad1c0cfe678c`
- **Where:** windows11-laptop, Windows_NT 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 39); Chrome/158.0.8127.108
- **Units:** Shimmer3R-2F31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, MAC E747AA7D2F31; E8EB1B713E36: Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.015, MAC E8EB1B713E36

| What | Result |
|---|---|
| `classic.idle_start` (web, USB) | not covered, 1 run(s): Shimmer3R-2F31 usb: a Bluetooth Classic check |
| `config.sampling_rate` (web, USB) | not covered, 1 run(s): Shimmer3R-2F31 usb: a Bluetooth write; over USB, usb.config_write (--write) |
| `link.data_rate` (web, USB) | not covered, 1 run(s): Shimmer3R-2F31 usb: the data-rate test measures a Bluetooth link |
| `link.reconnect_loop` (web, USB) | not covered, 1 run(s): Shimmer3R-2F31 usb: over USB the dock protocol cannot stream: run hil.mjs over BLE or Bluetooth Classic; a fresh link's handshake is usb.connect |
| `smoke.quick` (web, USB) | not covered, 1 run(s): Shimmer3R-2F31 usb: over USB the dock protocol cannot stream: run hil.mjs over BLE or Bluetooth Classic |
| `stream.in_stream` (web, USB) | not covered, 1 run(s): Shimmer3R-2F31 usb: over USB the dock protocol cannot stream: run hil.mjs over BLE or Bluetooth Classic |
| `stream.rest` (web, USB) | not covered, 1 run(s): Shimmer3R-2F31 usb: over USB the dock protocol cannot stream: run hil.mjs over BLE or Bluetooth Classic |
| `usb.config_write` (web, USB) | not covered, 1 run(s): Shimmer3R-2F31 usb: opt-in: run with --write |
| `usb.connect` (web, USB) | passed, 1 run(s): Shimmer3R-2F31 usb: Shimmer_2F31: READY in 0.1 s; Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, MAC E747AA7D2F31, 51.2 Hz |
| `usb.greyed_out` (web, USB) | passed, 1 run(s): Shimmer3R-2F31 usb: 22 of 22 controls greyed out, each saying why |
| `usb.reads` (web, USB) | passed, 1 run(s): Shimmer3R-2F31 usb: battery 4.00 V, 85 %, charging; clock 10/12/2026, 10:12:28.122, −0.004 s (round trip 1 ms) from this computer's; Bluetooth module CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1; configuration read, sensors on: accel_wr |
| `classic.idle_start` (web, USB) | not covered, 1 run(s): E8EB1B713E36 usb: a Bluetooth Classic check |
| `config.sampling_rate` (web, USB) | not covered, 1 run(s): E8EB1B713E36 usb: a Bluetooth write; over USB, usb.config_write (--write) |
| `link.data_rate` (web, USB) | not covered, 1 run(s): E8EB1B713E36 usb: the data-rate test measures a Bluetooth link |
| `link.reconnect_loop` (web, USB) | not covered, 1 run(s): E8EB1B713E36 usb: over USB the dock protocol cannot stream: run hil.mjs over BLE or Bluetooth Classic; a fresh link's handshake is usb.connect |
| `smoke.quick` (web, USB) | not covered, 1 run(s): E8EB1B713E36 usb: over USB the dock protocol cannot stream: run hil.mjs over BLE or Bluetooth Classic |
| `stream.in_stream` (web, USB) | not covered, 1 run(s): E8EB1B713E36 usb: over USB the dock protocol cannot stream: run hil.mjs over BLE or Bluetooth Classic |
| `stream.rest` (web, USB) | not covered, 1 run(s): E8EB1B713E36 usb: over USB the dock protocol cannot stream: run hil.mjs over BLE or Bluetooth Classic |
| `usb.config_write` (web, USB) | not covered, 1 run(s): E8EB1B713E36 usb: opt-in: run with --write |
| `usb.connect` (web, USB) | passed, 1 run(s): E8EB1B713E36 usb: Shimmer_3E36: READY in 0.3 s; Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.015, MAC E8EB1B713E36, 102.4 Hz |
| `usb.greyed_out` (web, USB) | passed, 1 run(s): E8EB1B713E36 usb: 22 of 22 controls greyed out, each saying why |
| `usb.reads` (web, USB) | passed, 1 run(s): E8EB1B713E36 usb: battery 3.94 V, 78 %, charging; clock 10/12/2026, 10:13:45.207, −0.042 s (round trip 15 ms) from this computer's; Bluetooth module RN4678 V1.00.5 11/15/2016 (c)Microchip Technology Inc; configuration read, sensors on: int_exp_adc_a13, gsr |

**Not run:** not covered: `classic.idle_start` (web), `config.sampling_rate` (web), `link.data_rate` (web), `link.reconnect_loop` (web), `smoke.quick` (web), `stream.in_stream` (web), `stream.rest` (web), `usb.config_write` (web), `classic.idle_start` (web), `config.sampling_rate` (web), `link.data_rate` (web), `link.reconnect_loop` (web), `smoke.quick` (web), `stream.in_stream` (web), `stream.rest` (web), `usb.config_write` (web) (the reasons are in the table)

## Findings

Nothing failed.

## What it means

- **Both units passed `usb.connect`, `usb.reads` and `usb.greyed_out`.** The Shimmer3R was READY in 0.1 s, the Shimmer3 in 0.3 s through its dock's second FTDI channel. Each clock read within 0.05 s of the computer's.
- **The configuration write was not run:** it is opt-in (`--write`), and the routine HIL writes nothing to a unit.
- **The other items are for Bluetooth links**, as the table says: the dock protocol cannot stream.
- **The Shimmer3 reports its Bluetooth module as RN4678 V1.00.5.**
