# An SD download aborted on a real Shimmer3R, then a status read: the fixed core and main's, over BLE and Classic

- **When:** 2026-11-29, 07:37 to 07:49
- **Commits:**
  - **The fix:** `79fce37`, the core whose download takes every ACK it is owed ([run](2026-11-28-windows11-laptop-sd-abort-ack.md))
  - **Main's core:** `cc3a17c`, built from main at the commit that change branched from, for comparison
  - **The rest:** the Python binding and `hil/host.py` from `79fce37` in both. The binding's only change there is a docstring.
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 with the GNU host
  - Python 3.10.11, bleak and pyserial
- **Unit:** Shimmer3R-10E0, LogAndStream v1.01.029 (read in the handshake), its Bluetooth module IF820 v1.4.18.18 test_251 (as the bench file names it).
  - The link checksum was one byte, as the handshake leaves it.
  - It was undocked by switching off its port on the bench's managed USB hub, which leaves it on battery. Its status read `docked=False, usb_plugged_in=False`, not logging, card in.
  - It was docked again when the run ended, and enumerated on the hub.
- **Links:**
  - BLE through the package's `BleLink`, with a 15 ms connection interval.
  - Bluetooth Classic through the serial port Windows makes for the paired unit.

## What each run did

The script drove the protocol through `hil/host.py`'s loop. It is not part of the HIL suite, so it is not in the repository.

1. Download `data/.../000` from byte 0. The file is 622,592 bytes, five 128 KiB windows.
2. Send `sd_abort` once the bytes held pass a point. The points cycle through three aims:
   - **random:** a byte anywhere in the file;
   - **window_end:** 256 to 6,144 bytes short of a window's end;
   - **file_end:** 256 to 6,144 bytes short of the end of the file.
3. Wait for the download's result and READY.
4. Send a second `sd_abort`, then read the status at once.

Every byte received was kept and parsed into frames, to record what came after the abort, and in what order: the abort's ACK, the window's closing frame (SD_FILE_STATUS), and data frames already in flight. The ACK and reply that end each record are the status read's own.

Each core ran 20 times on each link, with the same seed, so both cores aimed at the same points. A run whose protocol failed reconnected for the next one, after the bench's 8 s rest.

## Results

| Core | Link | Passed | Failed | Abort's ACK came first | Closing frame came first |
|---|---|---|---|---|---|
| Fixed, `79fce37` | BLE | 20 of 20 | 0 | 2 | 18 |
| Fixed, `79fce37` | Classic | 20 of 20 | 0 | 4 (2 of them a window read's ACK and the abort's) | 16 |
| Main, `cc3a17c` | BLE | 2 of 20 | 18 | the 2 passes | – |
| Main, `cc3a17c` | Classic | 3 of 20 | 17 | the 3 passes | – |

**Main's core failed the same way every time.** Its protocol went FAILED with `expected response 0x8A to GET_STATUS, got 0xF4`: the status read took the abort's late ACK frame, `ff f4`, as its own. It passed only in the runs where the abort's ACK came before the window's closing frame. It failed:
- every run aimed near the file's end, 6 of 6 on each link;
- every run aimed near a window's end over BLE, and 6 of 7 over Classic;
- 5 of 7 random ones on each link.

**The fixed core passed every run, whichever came first.** In every run:
- the second abort sent nothing;
- the status read got its own reply.

Its result came 0 to 281 ms after the abort over BLE (median 47 ms), and 47 to 312 ms over Classic (median 63 ms). The longest were the runs whose ACK came first and whose closing frame came after it.

**On this firmware, the closing frame usually comes first.** It came before the abort's ACK in 34 of the fixed core's 40 runs: 18 of 20 over BLE, 16 of 20 over Classic.
- **Every time, the order came down to whether the abort reached a device still sending.**
  - **ACK first:** the device was mid-window. Its closing frame was HOST_ABORT, 63 to 312 ms after the abort. In the two 63 ms runs, the abort followed the next window's read, and both ACKs came first.
  - **Closing frame first:** the frame was WINDOW_COMPLETE or EOF. The device had sent the whole window before the abort reached it, and, idle by then, only ACKed the abort.
- **Much of a window was often in flight.** Up to 73 data frames, about 37 KB, came after the abort was sent (66 over BLE). An abort sent 21.5 KB before a window's end still met that window's WINDOW_COMPLETE frame. So most aborts cross the end of a window.
- **The end of the file was crossed 14 times.** In each, the EOF frame came first, and the download ended complete (622,592 bytes in 5 windows) on the ACK that followed.

So on hardware the race is the common case, not a mock's quirk.

**Not run:**

| What | Why |
|---|---|
| Other bindings' links | the core decides when the download ends, and every binding drives the same core. The other bindings replay the same traces ([run](2026-11-28-windows11-laptop-sd-abort-ack.md)) |
| A Shimmer3 | it has no SD transfer |
| A bad frame while aborting | the bench cannot damage a frame on demand. The core's test and trace cover it |

Two earlier starts were stopped by hand before their first abort. The first was moved out of a tool's time limit. The second had chosen the card's largest file, 63 MB, which made each run take minutes.
