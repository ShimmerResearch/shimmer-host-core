# An SD abort waits while the window drains: cargo, WebAssembly, Python, and a Shimmer3R over BLE

- **When:** 2026-12-09
- **Commit:** this change, on C ABI 39 (`main` at `b68a27a3`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust from `rust-toolchain.toml` (MSVC); Node for the WebAssembly replay; Python 3.10.11 with pytest, bleak and pyserial
- **Hardware:** s3r-2f31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, Bluetooth module CYW20820 v01.04.16.16, undocked, on its battery, its card holding an 86,856-byte logged file

What changed:

- **The defect.** `sd.abort` failed on this unit over BLE, 4 of 4 runs earlier the same day
  (`2026-12-09-windows11-laptop-hil-python-rerun.md`). A Shimmer3R keeps its Bluetooth TX ring
  (32 KB) full during a window, and queues the window's HOST_ABORT frame and the abort's ACK
  behind what the ring holds. Over a slow link that takes more than 2 s to drain. The download
  ended at its fixed wait, 2 s from the abort, with the window's frames still coming, and the next
  command took one of the file's bytes for its reply (`expected response 0x8A to GET_STATUS, got
  0x70`).
- **The fix** (`src/sd_transfer.rs`). An abort's wait, `ABORT_WAIT_MS` (2 s), now counts from the
  abort or from the window's last data frame after it, whichever is later, at most `ABORT_MAX_MS`
  (20 s) from the abort. The wait for an ACK still owed once the window's frame has come counts
  the same way. Nothing else changed: the C ABI is still 39, and no binding has a new call.
- **Traces.** Two new (`sd_download_abort_drains_slowly`, `sd_download_abort_wait_capped`), and one
  changed: `sd_download_abort_crosses_the_end`, whose window's frames after the abort move only
  its deadlines. 394 traces.
- **The HIL item** waits up to 21 s for the abort's result, the library's longest wait and a
  second, where it waited 3 s.

## Tests

| Run | Result |
|---|---|
| `cargo test --release` | 1,989 passed in 118 binaries; the two new tests of `tests/sd_transfer.rs` among them |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| `cargo build --release`, and `--target wasm32-unknown-unknown` | built |
| WebAssembly, `node conformance/run_traces.mjs` | 394 of 394 traces and 9 of 9 Verisense vector files replayed identically (ABI 39) |
| Python 3.10.11, `python -m pytest -q` in `bindings/python` | 679 passed, 7 skipped |
| HIL, `sd.abort` on s3r-2f31 over BLE, 3 runs | passed, 3 of 3: 6 aborts each |
| HIL, `sd.abort` on s3r-2f31 over Classic, 1 run | passed: 4 aborts, 2 downloads complete before the abort could be sent |

Before the fix, `an_abort_waits_while_the_window_drains` failed on unchanged code: the download
ended 2 s after the abort, with the window's last frame, its HOST_ABORT frame and the ACK still to
come.

## On the unit

The three HIL runs came while the link was fast (41 KiB/s by `link.data_rate`), and each
mid-window abort ended in 0.5 to 0.7 s, inside the old wait. So the link's rate was measured
around an abort itself, by a script outside the repository that timed each notification as it
reached the host, with main's library and with this one:

| Library | Rate before the abort | Bytes after the abort | Result, after the abort |
|---|---|---|---|
| main (`b68a27a3`) | 21.1 KiB/s | 34,644 | 1,203 ms, aborted at byte 75,264, READY |
| this change | 16.3 KiB/s | 34,766 | 1,813 ms, aborted at byte 75,264, READY |
| main | 15.4 KiB/s | 34,730 | 1,844 ms, aborted at byte 75,264, READY |
| this change | 11.7 KiB/s | 34,585 | **2,562 ms**, aborted at byte 75,264, READY |
| this change | 8.9 KiB/s | 35,150 | **2,453 ms**, aborted at byte 75,776, READY |

- **No backlog on the host.** None of the bytes were waiting on the host when the abort was sent.
  The unit sent 34.6 to 35.2 KB after it each time: its ring, and what was on its way.
- **The link's rate moved from 8.9 to 21 KiB/s between runs minutes apart,** at the same 15 ms
  connection interval. Below about 17 KiB/s the drain takes over 2 s.
- **Twice the unit took over 2 s to drain,** and this change waited and ended on the window's frame
  and the ACK, READY, with nothing left over. Main, with the same item between these runs, failed
  once more: `aborted by the host at byte 68608, 2000 ms after the abort`, then `expected response
  0x8A to GET_STATUS, got 0x64`.
- **About 7.5 s after each abort the unit pushes its status** (6 bytes). It came as a STATUS event,
  nothing to do with the download.

## Not run

- **The other bindings** (TypeScript, React Native, Java, C#, Android, Dart, Flutter, Swift): no binding
  code changed, and they take the library as it is; the WebAssembly replay covers every trace.
- **The rest of the Python HIL quick group:** nothing outside the SD download changed. The wave 1
  gate is run again on main once this is merged.
