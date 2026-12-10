# HIL, python: sd.abort, run again after the wave 1 gate

- **When:** 2026-12-09
- **Commit:** `86953532a66e4aee7ee4183b9f8c8fc7d495225b`
- **Where:** windows11-laptop, Windows-10
- **Toolchains:** the library 0.1.0 (ABI 39); Python 3.10.11 with pytest, bleak and pyserial; Rust from rust-toolchain.toml, the library built with cargo build --release
- **Units:** s3r-2f31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 11

| What | Result |
|---|---|
| `sd.abort` (python, BLE) | passed, 1 run(s): s3r-2f31 ble: data/em2d_1795144859/Shimmer_2F31-000/000, 86856 bytes; 6 aborts: the closing frame first in 4, an ACK first in 2 |
| `sd.abort` (python, BLE) | passed, 1 run(s): s3r-2f31 ble: data/em2d_1795144859/Shimmer_2F31-000/000, 86856 bytes; 6 aborts: the closing frame first in 4, an ACK first in 2 |
| `sd.abort` (python, BLE) | passed, 1 run(s): s3r-2f31 ble: data/em2d_1795144859/Shimmer_2F31-000/000, 86856 bytes; 6 aborts: the closing frame first in 4, an ACK first in 2 |

**Not run:** Every other item: this rerun is of sd.abort alone, after the gate's run

## Findings

Nothing failed.

## What it means

`sd.abort` alone on 2F31 over BLE, at the gate's commit, straight after the gate's run
(`2026-12-09-windows11-laptop-hil-python-gate.md`), whose `sd.abort` over BLE failed on a lost link.
**3 of 3 passed, 6 aborts each.**

- **The mid-window aborts** ended 1.5 to 1.6 s after the abort in the first two runs.
- **In the third run both took 3.5 s** (3,578 and 3,469 ms) to drain: the 32 KB ring over a slow
  link. Before DEV-1714 these would have ended at 2 s with the window's frames still coming, as on
  `b68a27a3` earlier that day. Each ended on the window's frame and the ACK, and the status read
  after it was answered.
- **The link was not lost** in any of the three.
