# HIL, web, the release gate at `web-v0.1.0`: Shimmer3R-EB67 over USB in Chrome on a Mac

- **When:** 2026-12-16
- **Commit:** `a185b8fb8c3ecd1996318988897bad1c0cfe678c` (the tag `web-v0.1.0`), the checkout clean
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** the library 0.1.0 (ABI 39); Chrome 159.0.8154.59 (the bench profile that allowed EB67's port on 2026-12-15); Node v26.13.0; Rust 1.99.0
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
| `usb.reads` (web, USB) | passed, 1 run(s): Shimmer3R-EB67 usb: battery 4.11 V, 95 %; clock 16/12/2026, 12:05:26.815, +0.018 s (round trip 1 ms) from this computer's; Bluetooth module CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1; configuration read, sensors on: accel_ln, gyro, mag, battery |

```
cd bindings/typescript && npm run build
node examples/capture/hil-serial.mjs --transport usb --unit Shimmer3R-EB67 \
  --profile <the bench profile from the 2026-12-15 run, which allowed EB67's port>
```

**Not run:** not covered: `classic.idle_start` (web), `config.sampling_rate` (web), `link.data_rate` (web), `link.reconnect_loop` (web), `smoke.quick` (web), `stream.in_stream` (web), `stream.rest` (web), `usb.config_write` (web) (the reasons are in the table)

- **A Shimmer3 in its dock:** the gate needs one Shimmer3 and one Shimmer3R on each link. No
  Shimmer3 dock was on this Mac's USB.
- **`usb.config_write`:** it is opt-in (`--write`). The gate's quick group leaves it out, as the
  Windows gate run at the tag did.
- **The gate's status:** `hostcore-hil (web)` was not posted on the commit.

## Findings

Nothing failed.

## Notes

- **The unit was checked by hand.** At the tag the runner does not check `--unit` against the MAC
  it reads; that check came after the tag
  ([2026-12-15-macmini-m4-web-serial-runner.md](2026-12-15-macmini-m4-web-serial-runner.md)).
  `usb.connect` read MAC E7E04EC1EB67, which is EB67.
- **No port chooser.** The profile already held EB67's port from 2026-12-15, so `--allow` was not
  run. At the tag, `--allow` saves its port count as `{}`; nothing reads that count back.
- **The unit:** 4.11 V, 95 %. Its clock was 0.018 s from the Mac's, set by the Java and C# USB
  writes this morning
  ([2026-12-16-macmini-m4-hil-java-usb-write.md](2026-12-16-macmini-m4-hil-java-usb-write.md)).

## What it means for the gate

- **macOS over USB, at `web-v0.1.0`:** the 3 items the dock protocol covers (`usb.connect`,
  `usb.reads`, `usb.greyed_out`) have passed on a Shimmer3R. They have not been run on a Shimmer3.
  The other 8 are Bluetooth or streaming items, which USB doesn't run.
- **macOS over BLE, at the tag:** passed on both units
  ([2026-12-16-macmini-m4-hil-web-gate-be69.md](2026-12-16-macmini-m4-hil-web-gate-be69.md)).
- **Windows:** BLE, Classic and USB passed at the tag on 2026-12-10, USB on a Shimmer3R and a
  docked Shimmer3.
