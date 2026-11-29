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
