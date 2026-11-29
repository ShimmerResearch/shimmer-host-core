# The hub PPG's two layouts and its rate (DEV-1593, DEV-1613): the core and the bindings, no hardware

- **When:** 2026-11-29
- **Commit:** branch `DEV-1593_hub_ppg_channels` on main at `cc3a17c`, the change uncommitted
  while these ran
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 from `rust-toolchain.toml`, with the GNU toolchain (this machine has no
  MSVC linker), and `wasm32-unknown-unknown`; Node 24.16.0; Python 3.10; JDK 21 (Gradle 8.14.3 for
  the Java reference's driver build)
- **Units:** none.

What changed: a second-generation Pulse+'s PPG block (sensor ID 4 through the algorithm hub) is
read by the firmware that wrote it. From v2.02.000 it is a sample count, then that many samples of
the green, IR and red channels the configuration has on (blue ignored); before it, samples of all
three with no count. Its rate is 25 Hz, or from v2.02.000 200 Hz where PPG_SR is 2 or above, not the
MAX86916's rate over its averaging. `data_blocks.vectors` and `data_files.vectors` were regenerated
(`SHIMMER_UPDATE_TRACES=1`), and `tests/data/java_verisense_files.txt` by its exporter. The C ABI is
unchanged at 25.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release --no-fail-fast` | 108 suites, 1,784 passed, 0 failed |
| WebAssembly | `node conformance/run_traces.mjs` | 336 of 336 traces and 9 of 9 Verisense vector files replayed identically |
| TypeScript | `node --test test/*.test.ts examples/capture/hil-serial.test.mjs` | 471 passed, 0 failed, `data_blocks` and `data_files` among them |
| Python | `python -m pytest`, the library from `target/release` | 546 passed |
| Java | `gradlew cleanTest test` | 448 passed, 0 failed; `VerisenseVectorsTest` 9 of 9 |

## Not run here, and why

| What | Why |
|---|---|
| C# | it replays only the `utilities` vectors, which did not change, and the C ABI is unchanged |
| Dart, Swift, Android, React Native | not runnable on this machine |
| A unit | none in this sitting |
