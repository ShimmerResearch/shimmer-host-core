# HIL, python: config.sampling_rate on a Mac, over BLE

- **When:** 2026-12-14
- **Commit:** `93755d4aff90677b6b82b204944c2dfe28ed9103`
- **Where:** macmini-m4, macOS-26.6.2
- **Toolchains:** the library 0.1.0 (ABI 40); Python 3.13.14, bleak 3.1.0, Rust 1.99.0; run from Terminal.app
- **Units:** s3r-eb67: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 256 Hz, packet size 23

| What | Result |
|---|---|
| `config.sampling_rate` (python, BLE) | failed, 1 run(s): s3r-eb67 ble: host.HostError: the protocol failed: no ACK to SET_INFOMEM@0 within 2000 ms; write 51.2 Hz: sampling rate 51.2 Hz: already the device's; nothing written; fresh verify 51.2 Hz: 51.2 Hz; the unit did not answer for 187 s after config.sampling_rate over ble; run again once it did |

**Not run:** Other items: this sitting ran config.sampling_rate alone

## Findings

- `config.sampling_rate` (python): s3r-eb67 ble: host.HostError: the protocol failed: no ACK to SET_INFOMEM@0 within 2000 ms; write 51.2 Hz: sampling rate 51.2 Hz: already the device's; nothing written; fresh verify 51.2 Hz: 51.2 Hz; the unit did not answer for 187 s after config.sampling_rate over ble; run again once it did

## Notes

- **Each rate write took effect, but got no ACK, and the unit then answered nothing for 2 to 3
  minutes, on any new link.** Lined up with macOS's Bluetooth log (`log show`, process
  `bluetoothd`), on the HIL's clock:
  - 16:05:42.5, SET_INFOMEM with 256 Hz is written; no ACK within 2 s.
  - 16:05:44.4, macOS reads the unit's GAP name, 1.9 s after the write: after the ACK was already
    late, so the read did not cause it.
  - 16:05:45 to 16:08:41, eleven new links: each one's first GET_SHIMMER_VERSION went unanswered
    before that link's name read. So the unit itself was silent, not the Mac holding the writes.
  - 16:08:42, the unit answered again, at 256 Hz. The item's restore to 51.2 Hz then got no ACK
    either, and the item ended.
- **The restore had taken effect too.** A script then reconnected every 16 s: no answer for 2
  minutes, then READY at 51.2 Hz, and a fresh link read 51.2 Hz. The unit is back at its own rate.
- **The same item passed on Windows the same day,** on the same firmware but another board:
  Shimmer3R-2F31, a GSR+, over BLE and Classic
  (`2026-12-14-windows11-laptop-hil-csharp-write.md`). EB67 is an ECG/EMG/Resp unit.
- **Cause not known.** Silence on every new link, recovering on its own, points at the unit rather
  than the Mac holding writes (the fault of `2026-12-14-macmini-m4-hil-python-sd-abort.md`). But
  which part of the unit, the MCU's firmware or the radio module, is not shown: the Mac's log says
  only that bluetoothd sent the writes, not what crossed the air.
- **Two known faults look alike.** DEV-1246 (Shimmer3, RN4678): a status string from the radio
  module, sent when the host changes the connection interval, half-lost while a SET_INFOMEM's
  flash write ran with interrupts off; the command parser then fell out of step, across
  reconnects. A firmware fault whose trigger is the host's link timing, so one host can show it
  and another not. DEV-1276 (Shimmer3R, IF820): links that connect while the unit answers nothing
  for 1 to 2 minutes, then recovers.
- **Which differs, the Mac or the board, is a run away:**
  - EB67 on Windows, the same item. Fails: it is the unit, reproducible on Windows. Passes: the
    host's timing is in the trigger.
  - Then EB67 on Windows with `ble_short_interval = false` in its rig entry (added with this
    record): the link then keeps Windows' own interval, with no early change of it, as on a Mac,
    whose link stays at 30 ms.
  - Shimmer3R-2F31 on this Mac: separates the board from the Mac.

- **Later, 2026-12-15:** the same item passed on this unit over BLE from this Mac once the library
  held the first command after the handshake, so that macOS's name read came, and was answered,
  before the rate write ([2026-12-15-macmini-m4-hil-python-config-eb67.md](2026-12-15-macmini-m4-hil-python-config-eb67.md)).
  It also passed on Shimmer3R-2F31, and a rate write over USB was followed by no silence.
