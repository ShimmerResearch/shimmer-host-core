# HIL, python: config.sampling_rate on Shimmer3R-EB67 over BLE from a Mac, with the first command held

- **When:** 2026-12-15
- **Commit:** `a5bd99848999fbd98db6acfb956385322713783a`
- **Where:** macmini-m4, macOS-26.6.2
- **Toolchains:** the library 0.1.0 (ABI 40); Python 3.13.14, bleak 3.1.0, Rust 1.99.0; run from Terminal.app
- **Units:** s3r-eb67: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23

| What | Result |
|---|---|
| `config.sampling_rate` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: write 51.2 Hz: sampling rate 51.2 Hz: already the device's; nothing written; fresh verify 51.2 Hz: 51.2 Hz; write 256 Hz: sampling rate 256 Hz: 1 configuration chunk(s) written and read back; fresh verify 256 Hz: 256 Hz; write 512 Hz: sampling rate 512 Hz: 1 configuration chunk(s) written and read back; fresh verify 512 Hz: 512 Hz; restore 51.2 Hz: sampling rate 51.2 Hz: 1 configuration chunk(s) written and read back; fresh verify 51.2 Hz |

**Not run:** Other items: this sitting ran config.sampling_rate alone

## Findings

Nothing failed.

## Notes

- **The same item failed on this unit, firmware and Mac on 2026-12-14**
  ([2026-12-14-macmini-m4-hil-python-config.md](2026-12-14-macmini-m4-hil-python-config.md)). Then
  the library held only a stream's start for the link's quiet spell; here it holds the first command
  after the handshake, whatever it is (#246). Each rate write was acknowledged and read back on a
  fresh link, and 51.2 Hz was restored and read back.
- **bluetoothd's log:** on each of the three links that wrote a rate, macOS read the GAP Device Name
  2.00 s after the handshake's last write, with the unit idle, and the write went 0.50 s after the
  read. On 2026-12-14 the write went first and the read came 1.9 s after it, while the unit was
  storing the configuration, and the unit then answered no link for about 3 min. The six links that
  only shook hands and closed had no read at all: they closed within 2 s.
- **So the wider wait avoids this stall:** one pass here against one failure the day before, on the
  same unit. Why the unit stayed silent on new links too, rather than only on the link whose read
  went unanswered, is not known.
- **It does not avoid the logging start's:** on 2026-12-14, with the read answered while the unit was
  idle, a logging start was still followed by minutes of silence
  ([2026-12-14-macmini-m4-first-command-wait.md](2026-12-14-macmini-m4-first-command-wait.md)).

