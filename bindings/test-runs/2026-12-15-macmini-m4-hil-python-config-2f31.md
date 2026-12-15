# HIL, python: config.sampling_rate on a second Shimmer3R, over BLE from a Mac

- **When:** 2026-12-15
- **Commit:** `a5bd99848999fbd98db6acfb956385322713783a`
- **Where:** macmini-m4, macOS-26.6.2
- **Toolchains:** the library 0.1.0 (ABI 40); Python 3.13.14, bleak 3.1.0, Rust 1.99.0; run from Terminal.app
- **Units:** s3r-2f31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23

| What | Result |
|---|---|
| `config.sampling_rate` (python, BLE) | passed, 1 run(s): s3r-2f31 ble: write 51.2 Hz: sampling rate 51.2 Hz: already the device's; nothing written; fresh verify 51.2 Hz: 51.2 Hz; write 256 Hz: sampling rate 256 Hz: 1 configuration chunk(s) written and read back; fresh verify 256 Hz: 256 Hz; write 512 Hz: sampling rate 512 Hz: 1 configuration chunk(s) written and read back; fresh verify 512 Hz: 512 Hz; restore 51.2 Hz: sampling rate 51.2 Hz: 1 configuration chunk(s) written and read back; fresh verify 51.2 Hz |

**Not run:** Other items: this sitting ran config.sampling_rate alone

## Findings

Nothing failed.

## Notes

- **Why:** on 2026-12-14, over BLE from this Mac, the same item failed on Shimmer3R-EB67 (ECG/EMG/
  Resp, the same firmware): each rate write took effect with no ACK, and the unit then answered no
  link for 2 to 3 min
  ([2026-12-14-macmini-m4-hil-python-config.md](2026-12-14-macmini-m4-hil-python-config.md)).
  Over USB the next day, EB67 took the same rate write through the dock protocol with no silence
  ([2026-12-15-macmini-m4-hil-python-usb-rate.md](2026-12-15-macmini-m4-hil-python-usb-rate.md)).
- **Here, on 2F31 (GSR+), every write was acknowledged:** 256 Hz, 512 Hz and 51.2 Hz restored, each
  read back on a fresh link about 3 s later. Its battery read 15 to 20 %.
- **Two things differ from EB67's failing run, not one:** the unit, and the library. This ran with
  the first command after the handshake held for the link's quiet spell (#246); EB67's ran when only
  a stream's start was held. So this does not yet say whether the stall is EB67's, its expansion
  board's, or something the wider wait avoids. EB67's own rate write over BLE at this commit, run
  next, passed
  ([2026-12-15-macmini-m4-hil-python-config-eb67.md](2026-12-15-macmini-m4-hil-python-config-eb67.md)).

