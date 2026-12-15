# HIL, python: sd.abort on a Mac, over BLE

- **When:** 2026-12-14
- **Commit:** `29c91d3d5ca6ea7bbff0d84a61df12fb009e47ea`
- **Where:** macmini-m4, macOS-26.6.2
- **Toolchains:** the library 0.1.0 (ABI 40); Python 3.13.14, bleak 3.1.0, Rust 1.99.0; run from Terminal.app
- **Units:** s3r-eb67: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23

| What | Result |
|---|---|
| `sd.abort` (python, BLE) | failed, 1 run(s): s3r-eb67 ble: AssertionError: aborted mid-window (byte 40960): no status reply within 6 s of the abort's result; aborted short of a window's end (byte 129024): the download did not reach byte 129024: SD download of data/DefaultTrial_1796802653/Shimmer_EB67-000/000: not finished; no ACK to SD_FILE_READ within 5000 ms; data/DefaultTrial_1796802653/Shimmer_EB67-000/000, 821806 bytes; 1 aborts: the closing frame first in 1, an ACK first in 0 |
| `sd.abort` (python, BLE) | failed, 1 run(s): s3r-eb67 ble: AssertionError: aborted short of a window's end (byte 129024): no status reply within 6 s of the abort's result; aborted short of the file's end (byte 813614): the download did not reach byte 813614: SD download of data/DefaultTrial_1796802653/Shimmer_EB67-000/000: not finished; no ACK to SD_FILE_READ within 5000 ms; data/DefaultTrial_1796802653/Shimmer_EB67-000/000, 821806 bytes; 2 aborts: the closing frame first in 1, an ACK first in 1 |
| `sd.abort` (python, BLE) | failed, 1 run(s): s3r-eb67 ble: AssertionError: aborted mid-window (byte 40960): no status reply within 6 s of the abort's result; aborted short of a window's end (byte 129024): the download did not reach byte 129024: SD download of data/DefaultTrial_1796802653/Shimmer_EB67-000/000: not finished; no ACK to SD_FILE_READ within 5000 ms; data/DefaultTrial_1796802653/Shimmer_EB67-000/000, 821806 bytes; 1 aborts: the closing frame first in 1, an ACK first in 0 |

**Not run:** Other items: this sitting ran sd.abort alone; A Shimmer3: sd.abort needs a Shimmer3R's card

## Findings

- `sd.abort` (python): s3r-eb67 ble: AssertionError: aborted mid-window (byte 40960): no status reply within 6 s of the abort's result; aborted short of a window's end (byte 129024): the download did not reach byte 129024: SD download of data/DefaultTrial_1796802653/Shimmer_EB67-000/000: not finished; no ACK to SD_FILE_READ within 5000 ms; data/DefaultTrial_1796802653/Shimmer_EB67-000/000, 821806 bytes; 1 aborts: the closing frame first in 1, an ACK first in 0
- `sd.abort` (python): s3r-eb67 ble: AssertionError: aborted short of a window's end (byte 129024): no status reply within 6 s of the abort's result; aborted short of the file's end (byte 813614): the download did not reach byte 813614: SD download of data/DefaultTrial_1796802653/Shimmer_EB67-000/000: not finished; no ACK to SD_FILE_READ within 5000 ms; data/DefaultTrial_1796802653/Shimmer_EB67-000/000, 821806 bytes; 2 aborts: the closing frame first in 1, an ACK first in 1
- `sd.abort` (python): s3r-eb67 ble: AssertionError: aborted mid-window (byte 40960): no status reply within 6 s of the abort's result; aborted short of a window's end (byte 129024): the download did not reach byte 129024: SD download of data/DefaultTrial_1796802653/Shimmer_EB67-000/000: not finished; no ACK to SD_FILE_READ within 5000 ms; data/DefaultTrial_1796802653/Shimmer_EB67-000/000, 821806 bytes; 1 aborts: the closing frame first in 1, an ACK first in 0

## Notes

- **The first `sd.abort` runs on a Mac.** It has passed only on Windows: on Shimmer3R-10E0 (v1.01.029)
  over BLE and Classic, and on Shimmer3R-2F31 (v1.01.031) over BLE.
- **Both runs failed the same way.** One abort ended as it should (the closing frame first in one run,
  the ACK first in the other). Then, at the next abort's result, nothing more came back: no
  status reply within 6 s, and the following download got no ACK to `SD_FILE_READ`. Between the runs
  the unit answered a new connection normally, with no power cycle.
- **The same sitting saw the unit miss single commands at other changes of state,** all over BLE from
  this Mac, at `d4efad0`:
  - A logging start (START_LOGGING) was acknowledged, the status read that followed within a second
    got no reply, and two reconnections a minute later got no ACK to GET_SHIMMER_VERSION, until a
    power cycle. That log wrote nothing to the card.
  - Right after a log stopped by the unit's button, a connection's first `SD_LIST_DIR` got no ACK
    within 5 s. The next run's did.
- **A third run, at 15:42, failed the same way,** and macOS's own Bluetooth log (`log show`, process
  `bluetoothd`; PacketLogger captured nothing on this macOS without Apple's logging profile) shows why
  it is likely the Mac. Its clock is the HIL's, so the two line up:
  - 15:42:10.489, the last of the download's writes; the window ends.
  - 15:42:12.029, bluetoothd reads the unit's GAP Device Name, a read the host did not ask for.
  - 15:42:12.501, the abort is written. No ACK comes, and no reply to the three status reads after it.
  - 15:42:30.736, the host disconnects. Until then the link was up: no supervision timeout.
- **Every failure on this link today followed such a read; the one abort with none before it passed:**

  | When | What | The name read |
  |---|---|---|
  | 14:53 to 14:57, the quick group's connections | all passed | about 2.0 s after each connection's last write, the unit idle |
  | 15:05, a logging start | the status read after it unanswered | 1.8 s after the last write |
  | 15:17, after a log stopped by the button | `SD_LIST_DIR` unanswered | 1.7 s after the last write |
  | 15:33, run 1's first abort | failed | 0.27 s before the abort |
  | 15:34, run 2's first abort | passed, the ACK first | none before it |
  | 15:34, run 2's second abort | failed | 3.1 s before the abort, after the first abort |
  | 15:42, run 3's first abort | failed | 0.47 s before the abort |

  So the read alone does no harm to an idle unit. It goes wrong when it lands just after a logging
  start, a log's stop or an SD window, while the unit is busy. As `set_first_stream_quiet`'s doc
  says of the same read at a stream start: a busy Shimmer3R often never answers it, and macOS then
  holds every later write behind it. That fits the link staying up and a new link working: the
  abort and the status reads most likely never left the Mac. That is DEV-1622's fault on macOS,
  which the first stream's wait works round only at a stream start. Windows makes no such read, and
  `sd.abort` passed there on the same firmware. Not yet shown: which side drops the reply (the radio
  module or the MCU), which needs the unit's own debug output or its UART.
- Earlier the same day `sd.abort` was not covered twice: with USB plugged in (the card unavailable),
  and with no file of 64 KiB to 1 MiB under `data/` (before the button log).

- **An experiment after these runs, at 16:52, not a gate run:** `sd.abort` at `430af68` with one
  local change, a 3 s pause with no host write after READY, before the first SD listing (the report
  names the commit `430af68+dirty`; the change was not committed). Same unit, firmware, file and
  link. **Passed:** six aborts, the closing frame first in 4 and an ACK first in 2. bluetoothd's
  log: the handshake's last write at 16:52:28.790, the name read at 16:52:30.791, inside the pause
  with the unit idle, and no other name read on the link through all six downloads and aborts. So
  answering the read before the unit is first made busy is enough, which is why the wait was
  widened to hold the first command after the handshake, whichever it is.
