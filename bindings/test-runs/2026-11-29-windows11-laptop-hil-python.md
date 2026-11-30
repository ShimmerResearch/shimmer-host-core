# HIL, python: sd.abort

- **When:** 2026-11-29, 12:15 to 12:17
- **Commit:** `d675a44ad81f7e69999fc4e34b3c8f31c49d0dfe`
- **Where:** windows11-laptop, Windows 11 Pro 10.0.26200 (the report says `Windows-10`, Python 3.10's name for it)
- **Toolchains:** the library 0.1.0 (ABI 25); Python 3.10.11, bleak and pyserial; Rust 1.99.0 with the GNU host
- **Units:** s3r-10e0: Shimmer3R IMU (SR31-11-1), LogAndStream v1.01.029, 51.2 Hz, packet size 23
  - Its Bluetooth module is IF820 v1.4.18.18 test_251, and its link checksum one byte.
  - It was undocked by switching off its port on the bench's managed USB hub, which leaves it on battery, and docked again after the run.
  - Nothing else was connected to it.

| What | Result |
|---|---|
| `sd.abort` (python, BLE, Bluetooth Classic) | passed, 2 run(s): s3r-10e0 ble: `data/<trial>/<session>/000`, 622592 bytes; 6 aborts: the closing frame first in 4, an ACK first in 2; s3r-10e0 classic: the same file; 6 aborts: the closing frame first in 3, an ACK first in 3 |

Every abort's result came 15 to 297 ms after it. The 7 whose closing frame came first each ended on the ACK that followed it, well inside the 2 s wait. All 4 aborted near the file's end crossed it, and ended complete: 622,592 bytes in 5 windows.

The offline HIL at this commit, `python -m pytest hil -q` with no rig: 68 passed, 9 skipped (they need a rig), 4 deselected. That includes the check on the frames' order, in `test_checks.py`.

**Not run:** The other runners: sd.abort is the Python runner's only; A Shimmer3: it has no SD file transfer

## Findings

Nothing failed.

## Main's core, for comparison

The same item, from this commit's `hil/`, was run straight after with main's core and Python binding at `cc3a17c` (`--checkout`). It failed on both links, each time at the first abort whose closing frame came before the ACK:

- **BLE:** the second abort, 2 KiB short of the first window's end.
- **Classic:** the third, 8 KiB short of the file's end. Its two earlier aborts had their ACK first, and passed.

Both failed with `expected response 0x8A to GET_STATUS, got 0xF4`: the status read took the abort's late ACK as its reply. So the item catches the defect wherever the late ACK falls.

## An earlier attempt, at `21ecc05`

At 12:12, with the item's first version. Two things kept it from being a clean run:

- **Another host held the unit over BLE until 12:13:20.** The BLE run's link opened only on a retry, after that. Its six aborts then passed.
- **The item failed over Classic, on its own fault.** At the third abort, 2 KiB short of the file's end, the file's last bytes and its EOF frame came in one serial read. The download was complete before the item could send its abort, and the item took that as the download ending early.
  - Its first two aborts had passed.
  - `d675a44` fixes the item. It notes such a download rather than failing it, fails only if no download was still under way to abort, and aims 8 KiB short of the file's end.

Main's core failed in that attempt as well, on both links. Each failure was at the abort 2 KiB short of the first window's end, with the closing frame first, and `got 0xF4`.
