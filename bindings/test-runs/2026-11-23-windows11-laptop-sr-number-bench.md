# The SR number (DEV-1493, C ABI 24) on a Shimmer3R: written over BLE and over its dock, read back, kept across restarts

- **When:** 2026-11-23
- **Commit:** `d18b7cb` (`DEV-1493_sr_number_programming`, PR #119), the library built from it with `cargo build --release`
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200, its own Bluetooth radio
- **Toolchains:**
  - Rust 1.99.0 (MSVC), the `rust-toolchain.toml` channel
  - Python 3.11.9 in a scratch virtual environment, with `bleak` and `pyserial` 3.5; the binding loaded from the branch's `bindings/python/src`, the library from `target/release`
- **Units:** Shimmer3R-5A9A, hardware 10, LogAndStream v1.01.027, SR47-8-1 (ECG/EMG/Resp) when the sitting began and again when it ended. Over the dock the unit is not named: the one that answered reported hardware 10, v1.01.027 and SR47-8-1, which is 5A9A as it stood.
- **The dock:** one USB cable to an FTDI FT2232H (0403:6010), which shows two serial ports. The dock protocol answered on the second, channel B, and not at all on the first. 115200 8N1, RTS asserted, DTR deasserted.

What was run: `write_expansion_board` from short scripts, one over BLE with `LogAndStreamProtocol` and `BleLink`, one over the dock's serial port with `DockProtocol`. Each wrote a different valid board, SR48-8-1 (the same revision and special revision as the unit's own), after reading what the unit held, and each restored the original. The unit was power-cycled by hand between a write and its next read. Nothing else was written to it.

## BLE

| Step | Result |
|---|---|
| 1. Read the unit's SR number | SR47-8-1 |
| 2. `write_expansion_board(48, 8, 1)` | `COMMAND_RESULT`: "SR number: SR48-8-1 written and read back; the device keeps what it decided from its board at boot until it restarts". The identity read in the same session was SR48-8-1 |
| 3. Power-cycled, read | SR48-8-1 |
| 4. `write_expansion_board(47, 8, 1)`, the original | written and read back, SR47-8-1 |
| 5. Power-cycled, read | SR47-8-1 |

## Dock

| Step | Result |
|---|---|
| 1. Read | SR47-8-1 |
| 2. `write_expansion_board(48, 8, 1)` | outcome `COMPLETE`: "16 byte(s) written at offset 0; the board reads back as SR48-8.1"; the identity then read SR48-8-1 |
| 3. Power-cycled, read | SR48-8-1, once the unit answered (see the stall below) |
| 4. `write_expansion_board(47, 8, 1)`, the original | outcome `COMPLETE`, read back as SR47-8-1 |
| 5. Power-cycled, read | SR47-8-1 |

## What was seen that the steps do not say

- **After the dock write's restart the unit did not answer for a while.** The first read on the dock port got "no reply to READ MAIN_PROCESSOR MAC within 500 ms" on both of the FTDI's ports; the unit was not found advertising over BLE (a 12 s scan found no Shimmer), and opening its Bluetooth Classic port timed out. Its LED stayed solid blue. It answered on the dock again once it had been powered off, taken out of the dock and docked again. The restart after the BLE write had come up normally, with the same board, so the board alone does not explain it, and the cause was not found. The final restart, after the restore, came up at once.
- **The dock result's text writes the board as `SR48-8.1`**, a dot before the special revision, where the BLE result and the rest of the library write `SR48-8-1`. The string is `src/dock.rs` (the `WriteExpansionBoardId` text), which this PR does not change.

## Not run

| What | Why |
|---|---|
| `cargo test --release` and the bindings' tests | not part of this sitting; the PR's own record has them |
| A Shimmer3 | none on the bench in this sitting |
| Bluetooth Classic | the one attempt, after the stall above, did not open the port; no Classic write was made |
| The write refused while logging to the SD card, and an SR number of 0 or 255 | not tried on the unit |
| A read-back that disagrees with the write | the unit always agreed, so the failure path ran only in the traces |
| What the new board changes in the unit after the restart (its sensors, ExG) | only the identity was read; the board is the unit's own again |
| The Capture apps | no app offers the SR number yet |
