# The hub PPG's signed values and its pre-v2.02.000 warning: the core and the bindings, no hardware

- **When:** 2026-11-29 to 2026-11-30, across midnight
- **Commit:** branch `DEV-1593_hub_ppg_channels` at `9770ceb` (the hub PPG's two layouts), the
  signed-values change uncommitted while these ran
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 from `rust-toolchain.toml`, with the GNU toolchain (this machine has no
  MSVC linker), and `wasm32-unknown-unknown`; Node 24.16.0; Python 3.10; JDK 21 (Gradle 8.14.3 for
  the Java reference's driver build)
- **Units:** none.

What changed: from firmware v2.02.000 each hub PPG value is a signed 24-bit integer, its sign in
bit 23. Before it the values are unchanged (unsigned), and a file's reader warns once a run, with a
new problem kind, HUB_PPG_COLUMNS, that the "IR" and "red" columns hold other measurements; a
stream's host asks `hub_ppg_columns_warning` in Rust. `data_blocks.vectors` and `data_files.vectors`
were regenerated (`SHIMMER_UPDATE_TRACES=1`), and `tests/data/java_verisense_files.txt` by its
exporter. The C ABI is unchanged at 25; only doc comments changed in the header and the bindings.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release --no-fail-fast` | 108 suites, 1,787 passed, 0 failed |
| WebAssembly | `node conformance/run_traces.mjs` | 336 of 336 traces and 9 of 9 Verisense vector files replayed identically |
| TypeScript | `node --test test/*.test.ts examples/capture/hil-serial.test.mjs` | 471 passed, 0 failed, `data_blocks` and `data_files` among them; the React Native generator's `--check` clean after the header's doc comment changed |
| Python | `python -m pytest`, the library from `target/release` | 546 passed |
| Java | `gradlew cleanTest test` | 448 passed, 0 failed; `VerisenseVectorsTest` 9 of 9 |

## Not run here, and why

| What | Why |
|---|---|
| C# | it replays only the `utilities` vectors, which did not change, and the C ABI is unchanged |
| Dart, Swift, Android, React Native | not runnable on this machine; Swift's change is a doc comment |
| A unit | none in this sitting |

## Again with the review's text changes, 2026-11-30

- **Commit:** the same branch, the commit that records this section
- **Toolchains:** Rust 1.99.0 with the MSVC host (`x86_64-pc-windows-msvc`, Visual Studio Build Tools), the WebAssembly built with it; Node 24.16.0
- **Units:** none.

What changed: comments, docs and this branch's run records only. They describe the firmware's behaviour instead of naming its internals, drop ticket keys, and say where the v2.02.000 boundary is defined (`HUB_PPG_COUNTED`, `ppg_rate_hz`) and in the README that the counted, signed layout and the 200 Hz rate are keyed to v2.02.000, the release that is to carry them, so that a build that writes them but reports an older version is read with the older layout. No code, vector or reference data changed.

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release --no-fail-fast` | 108 suites, 1,787 passed, 0 failed |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs <the .wasm>` | 336 of 336 traces and 9 of 9 Verisense vector files replayed identically (ABI 25) |

**Not run:** the bindings. Nothing they build or read changed.

## Again with main (C ABI 28) merged

On 2026-11-30, with main at C ABI 28 and the photodiode correction merged in, the MSVC toolchain, in
a new target directory:

| Suite | Result |
|---|---|
| Core (Rust) and the C ABI | 111 suites, 1,837 passed, 0 failed |
| WebAssembly | 356 of 356 traces and 9 of 9 Verisense vector files replayed identically (ABI 28) |
| TypeScript | typecheck and build clean; 504 passed |
| Python, the Verisense tests (`test_verisense.py`, `test_verisense_vectors.py`) | 15 passed, on 3.10 |
