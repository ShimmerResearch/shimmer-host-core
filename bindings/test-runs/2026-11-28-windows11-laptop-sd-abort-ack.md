# An SD download takes every ACK it is owed, the abort's included: the core and the bindings, no hardware

- **When:** 2026-11-28
- **Commit:** `79fce37`, the change on its branch from main at `cc3a17c` (the commit before the one that records this run)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the GNU host (`x86_64-pc-windows-gnu`; this machine's Visual Studio has no C++ workload, so no MSVC linker) and WinLibs gcc
  - Node 24.16.0
  - .NET SDK 8
  - JDK 21.0.13
  - Python 3.10.11
- **Units:** none.

What changed: `SdDownload` (`src/sd_transfer.rs`) now counts the ACKs owed to the commands it sends itself. Those are each read after the first, and SD_TRANSFER_ABORT. With its result known and an ACK still owed, it keeps the link, and ends once the ACK has come, or `ABORT_WAIT_MS` after its last command.

Before, the abort's ACK could come after the window's closing frame, and the next command took it as its own reply. A GET_STATUS then failed on `ff f4` and the protocol went FAILED. Two more changes came with it:
- A second abort while one is pending sends nothing.
- While aborting, a frame that fails its check is not asked for again.

The C ABI is unchanged. No existing trace changed, and six were added:
- `sd_download_aborted_ack_first`
- `sd_download_aborted_ack_last`
- `sd_download_abort_unacknowledged`
- `sd_download_abort_crosses_the_end`
- `sd_download_bad_frame_while_aborting`
- `sd_download_read_ack_after_the_window`

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release` | 108 suites, 1,783 passed, 0 failed. `sd_transfer` 34 of 34. `abi`, `abi_recorded` and `sd_transfer` were run again after the header's comment changed: 43, 4 and 34 passed |
| The new tests against the old core | the same, `--test sd_transfer`, with `src/` back at `cc3a17c` and the new tests kept | 28 passed, 6 failed: each new test, at its check that the download is not over before the ACK, or that no read follows the abort |
| WebAssembly | `cargo +1.99.0-x86_64-pc-windows-gnu build --release --target wasm32-unknown-unknown`, `node conformance/run_traces.mjs` | 342 of 342 traces and 9 of 9 Verisense vector files replayed identically (ABI 25) |
| TypeScript | `npm ci`, `npm run typecheck`, `npm test` | typecheck clean, 477 of 477 |
| Java | `gradlew test checkJar` | 454 of 454; `checkJar` passed |
| Java Shimmer Capture | `gradlew captureTest` | 61 of 61, its check against the recorded sensor among them |
| C# | `dotnet test tests/ShimmerResearch.LogAndStream.Tests --configuration Release` | 431 of 431 |
| C# Shimmer Capture | `dotnet test examples/Capture/ShimmerCapture.Tests` and `examples/Capture/ShimmerCapture.UiTests`, `--configuration Release` | 29 of 29; UI 4 of 4 |
| Python | `python -m pytest -q` (in `bindings/python`) | 552 passed, on 3.10 |
| The offline HIL | `python -m pytest hil -q`, with no rig file and `HIL_RIG` unset | 67 passed, 8 skipped (they need a rig), 4 deselected |

Java, C# and Python loaded the library from `target/release` through `SHIMMER_LOGANDSTREAM_LIBRARY`.

**Not run:**

| What | Why |
|---|---|
| Swift, Dart, Android | no Swift, Dart or Android toolchain on this machine. They replay the same traces, and their only change is `sd_abort`'s doc comment (Swift) or none |
| The web page's recorded-sensor check | the Capture apps' recorded sensors answer from a fixed list of traces, none of them new or changed |
| Any unit | not in this run. The defect was found against a mock sensor, not a unit. Shimmer3R-10E0 was run the next day ([run](2026-11-29-windows11-laptop-hil-sd-abort-10e0.md)): 20 of 20 over BLE and over Classic with this core, against 2 and 3 of 20 with main's |

## The review's fix: an ACK told from a 0xFF that is not one

- **When:** 2026-11-30
- **Commit:** the commit that adds this section, on `0036e68`
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 with the MSVC host (`x86_64-pc-windows-msvc`, Visual Studio Build Tools 18), built in a new, empty target directory
  - Node 24.16.0
  - .NET SDK 8
  - JDK 21.0.4
  - Python 3.10.5
- **Units:** none.

What was wrong: `SdDownload` took any 0xFF, with the link's checksum bytes after it, for an ACK owed to it, without checking them. Two kinds of 0xFF could pay off the abort's ACK early. The download then went READY, and the real ACK, coming after, failed the next command: a GET_STATUS failed on `expected response 0x8A to GET_STATUS, got 0xF4`, and the protocol went FAILED, the failure this change set out to fix. The two:
- a 0xFF among the bytes of a frame that failed its CRC while aborting, which the download passes over a byte at a time (a file's bytes have 0xFF in them);
- the ACK prefix of a status the device pushes (docked, on USB) between the window's closing frame and the abort's ACK. The firmware sends it `ff 8a 71 <status> <checksum>`, as it prefixes in-stream replies unless told not to, and the library never tells it.

A third came from before this change: with the link's checksum on, a status pushed during any download was lost, its 0xFF and 0x8A taken for an ACK and its checksum, and the rest dropped. The mock card hid it, as it pushed the docked status without the prefix.

What changed (`src/sd_transfer.rs`, where the download takes an ACK):
- `ff 8a 71` is a pushed status's prefix: the 0xFF is passed over, not counted, and the status is reported. A 0xFF, or `ff 8a`, at the end of the bytes so far waits for the next byte.
- With the link's checksum on, a 0xFF is an ACK only with the ACK's own checksum after it, as the framer takes one. Otherwise one byte is dropped and the rest read on.
- The module's comment, and the header's on `sd_download`, no longer say the device may ACK a read after its window's frames: on current firmware a read's ACK comes first. The library still takes one that comes after.

**Known limit:** with the link's checksum off, nothing tells an ACK from another 0xFF. A 0xFF in a damaged frame while an ACK is owed is still taken for it, and so is a lone 0xFF at the end of the bytes so far (a pushed status cut after its first byte). The checksum is off only once a host turns it off (`set_crc_mode(0)`); the handshake turns it on.

The C ABI is unchanged. One trace changed, and none was added: `sd_download_docked`, whose mock card now pushes the docked status as the firmware does, with its ACK prefix. Only that `receive` call's bytes changed, `8a7125005f` to `ff8a7125008c`; what the core gave is the same.

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release --no-fail-fast` | 108 suites, 1,787 passed, 0 failed. `sd_transfer` 38 of 38 |
| The new tests against the core before the fix | the same, `--test sd_transfer`, with `src/` at `0036e68` and the changed tests | 33 passed, 5 failed: `a_0xff_in_a_bad_frame_is_not_the_aborts_ack` (ended before the abort's ACK), `a_0xff_in_a_bad_frame_leaves_the_next_command_its_own_reply` (`expected response 0x8A to GET_STATUS, got 0xF4`), `a_status_pushed_while_aborting_is_not_the_aborts_ack` (the push taken for the ACK), `a_status_pushed_mid_download_is_reported` (no status; 4 bytes dropped), and `a_device_docked_mid_download_loses_the_card` (no status, its push now prefixed) |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, `node conformance/run_traces.mjs` | 342 of 342 traces and 9 of 9 Verisense vector files replayed identically (ABI 25) |
| TypeScript, the traces | `node --test test/traces.test.ts`, with `SHIMMER_LOGANDSTREAM_WASM` naming the module above | 344 of 344 |
| Java, the traces | `gradlew test --tests '*TraceReplayTest'` | 342 of 342 |
| C#, the traces | `dotnet test tests/ShimmerResearch.LogAndStream.Tests --configuration Release --filter FullyQualifiedName~TraceReplay` | 343 of 343 |
| Python, the traces | `python -m pytest -q tests/test_traces.py` (in `bindings/python`) | 343 passed, on 3.10 |

Java, C# and Python loaded the library built above through `SHIMMER_LOGANDSTREAM_LIBRARY`.

**Not run:**

| What | Why |
|---|---|
| The bindings' other tests, and the offline HIL | no binding changed; only the trace above did, which each replays |
| Swift, Dart, Android | no Swift, Dart or Android toolchain on this machine. They replay the same traces |
| Any unit | not in this run. The two early ACKs need a damaged frame, or a status pushed, at one moment of an abort, and were shown against the mock card only |
