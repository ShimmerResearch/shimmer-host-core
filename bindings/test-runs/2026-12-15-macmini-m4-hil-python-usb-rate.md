# HIL, python: configuration writes over USB on a Mac, to narrow the BLE rate-write stall

- **When:** 2026-12-15
- **Commit:** `8ddd2795ab11880ff4fbd748cd47eb35578687c0`
- **Where:** macmini-m4, macOS-26.6.2
- **Toolchains:** the library 0.1.0 (ABI 40); the library 0.1.0 (ABI 40); Python 3.13.14, pyserial 3.5, Rust 1.99.0
- **Units:** s3r-eb67: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, MAC E7E04EC1EB67

| What | Result |
|---|---|
| `usb.config_write` (python, USB) | passed, 1 run(s): s3r-eb67 usb: rtc_error_leds toggled 1 -> 0 -> 1, read back each time and on a fresh link |

**Not run:** config.sampling_rate over USB: the item is Bluetooth-only, and over USB a Shimmer3R speaks the dock protocol, not LogAndStream; the rate write by script below instead

## Findings

Nothing failed.

## Notes

- **Why:** on 2026-12-14, over BLE from this Mac, a sampling-rate write to this unit took effect
  without an ACK, and the unit then answered no link for 2 to 3 min
  ([2026-12-14-macmini-m4-hil-python-config.md](2026-12-14-macmini-m4-hil-python-config.md)). A
  logging start and stop did the same
  ([2026-12-14-macmini-m4-first-command-wait.md](2026-12-14-macmini-m4-first-command-wait.md)).
  These runs ask whether a stored-configuration write is followed by silence when no radio is in
  the path. EB67 was docked, on its USB-C port.
- **The rate write, by script (not a HIL item, so not in the table):** the Capture example's USB
  session (`bindings/python/examples/capture`), over the dock protocol at the same commit. The
  configuration was edited with `Configuration.set_sampling_rate` and written whole:
  - 51.2 to 256 Hz: written and read back in 0.27 s.
  - Three fresh links straight after: each READY in 0.32 to 0.33 s, reading 256 Hz.
  - 51.2 Hz restored, the same way, in 0.27 s; a fresh link READY in 0.33 s, reading 51.2 Hz.
- **So over USB neither write was followed by any silence.** That points the stall at the radio
  path: LogAndStream's SET_INFOMEM over BLE, or the Mac, or the unit's Bluetooth module. It does
  not settle it. The dock protocol is a different command path in the firmware from SET_INFOMEM,
  and a docked unit is not sensing. Still to try: the same BLE rate write on Windows (and with
  `ble_short_interval = false`), and on another Shimmer3R from this Mac.

