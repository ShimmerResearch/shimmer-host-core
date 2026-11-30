# The hub PPG's signed values and its pre-v2.02.000 warning (DEV-1619): the core and the bindings, no hardware

- **When:** 2026-11-29 to 2026-11-30, across midnight
- **Commit:** branch `DEV-1593_hub_ppg_channels` at `9770ceb` (the hub PPG's two layouts), the
  DEV-1619 change uncommitted while these ran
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
