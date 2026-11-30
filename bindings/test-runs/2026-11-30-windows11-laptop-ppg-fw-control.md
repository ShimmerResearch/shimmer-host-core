# The firmware's own Pulse+ PPG (PPG_FW_CONTROL): the core and the bindings, no hardware

- **When:** 2026-11-30
- **Commit:** branch `DEV-1624_fw_ppg_control`, the commit that records this run (on main at `c4b0cbe`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the GNU host (`x86_64-pc-windows-gnu`; this machine's Visual Studio has no C++ workload, so no MSVC linker) and WinLibs gcc; the WebAssembly and clippy with the MSVC host, which need no linker
  - Node 24.16.0
  - JDK 21 (OpenJDK 21.0.13), Gradle 8.14.3
  - Python 3.10.11
- **Units:** none.

What changed, in the core:
- **The rule.** From firmware v2.02.000, on a Pulse+ from revision 9, GEN_CFG_3's bit 7 (`PPG_FW_CONTROL`) has the firmware run the PPG itself, the hub only a bridge, where one of green, IR and red is on and `ALGO_HUB_EN` is clear (`data_block::ppg_fw_control_active`).
- **The operational configuration.** A setting, `ppg_fw_control`, byte 4 bit 7 alone, offered there and only there; `OperationalConfig::ppg_fw_control_active`; and `algorithm_hub_issues` finds no `ppg_without_algorithm_hub` while it is active.
- **The rate.** The hub's PPG is timed at 25 Hz while it is active, whatever PPG_SR holds, in a stream (from the configuration) and in a file (from header bytes 17 and 29).
- **A payload's fields.** On a Pulse+ from revision 9 from v2.02.000, `ppg_fw_control`, and where it is 1 the LED drive of header bytes 23-27, `ppg_led_green_ma`, `ppg_led_ir_ma` and `ppg_led_red_ma`.
- **The C ABI** is unchanged at 29: only the header's doc comment changed, and the payload fields' doc comments in the Java, Python, Swift and TypeScript bindings.
- **Vectors.** `operational_config`, `data_blocks`, `data_files` and `calibration` were regenerated (`SHIMMER_UPDATE_TRACES=1`) and read line by line. New cases: the setting on an SR68-10 at v2.02.000 and v2.01.005; a stream at 25 Hz, and at 200 Hz with the hub on; the six header vectors V1-V6. Changed: the existing payloads of a Pulse+ from revision 9 at v2.02.000 (12 in `data_files`, 4 in `calibration`) gained `ppg_fw_control` 0, and the SR68-9 of no known version lists the new setting. No reference data changed.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release --no-fail-fast` | 112 test results, 1,861 passed, 0 failed; `verisense_algorithm_hub` 21, `verisense_data_file_cases` 22, `verisense_data_block_cases` 43, `verisense_vectors` 9 |
| Clippy | `cargo clippy --all-targets` | no new warning: the 10 it gives are all in files this change does not touch |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs <the .wasm>` | 356 of 356 traces and 9 of 9 Verisense vector files replayed identically (ABI 29) |
| TypeScript | `npm run typecheck`, `npm test`, against that module | typecheck clean, 504 of 504 |
| React Native | `node scripts/generate-core.mjs --check` | clean after the header's doc comment changed |
| Python | `python -m pytest -q tests` (in `bindings/python`), the library from the GNU build | 573 passed, on 3.10 |
| Java | `gradlew cleanTest test -PnativeDir=<the GNU build>` | 469 of 469, `VerisenseVectorsTest` 9 of 9 |

**Not run:**

| What | Why |
|---|---|
| C# | it replays only the `utilities` vectors and the traces, which did not change, and the C ABI is unchanged |
| Swift, Dart (and Flutter), Android, React Native's own tests | no Swift, Dart or Android toolchain on this machine; Swift's change is a doc comment, and Dart's `native.dart` holds none of the header's block comment |
| A unit | none in this sitting; the firmware's behaviour is from its own bench runs on an SR68-10 (verisense-firmware's sensor hub doc, §4.4) |

## Again with the rate from PPG_SR and SMP_AVE

- **Commit:** the same branch, the commit that records this section
- **Toolchains:** as above: Rust 1.99.0 with the GNU host for the tests and the library, the MSVC host for clippy and the WebAssembly; Node 24.16.0; JDK 21 (OpenJDK 21.0.13), Gradle 8.14.3; Python 3.10.11
- **Units:** none.

What changed: the firmware no longer runs its own PPG at a fixed 25 Hz (verisense-firmware's sensor hub doc and storage format doc, §4.4).
- **The rate** is PPG_SR's (operational configuration byte 60, payload header byte 21, bits 4-2: 50 to 3200 Hz) over SMP_AVE's samples (byte 59, header byte 22, bits 7-5: 1, 2, 4, 8, 16, then 32 for codes 5-7).
- **The ceiling.** The firmware steps PPG_SR down a code at a time, SMP_AVE kept, while the frame divider 32000 × SMP_AVE ÷ PPG_SR is 133 or less, so 200 Hz at most (`data_block::fw_ppg_sample_rate_code`, `fw_ppg_rate_hz`).
- **Streams and files.** A stream's rate, predicted from the configuration, takes the step. A file's is header bytes 21 and 22 divided, as byte 21 holds the PPG_SR the firmware ran.
- **Outside the mode** nothing changed.
- **The C ABI** is unchanged at 29. A block's `sampling_rate` carries the rate; the header's doc comment changed.
- **Vectors.** `data_blocks` and `data_files` were regenerated (`SHIMMER_UPDATE_TRACES=1`) and read line by line.
  - New: the shared vectors V7-V15 streamed, three samples a block, at 25, 50, 200, 200, 200, 125, 31.25, 1.5625 and 12.5 Hz; and the same as headers record them, V9 and V10 recording the same bytes.
  - Changed: the stream that was at 25 Hz with PPG_SR 200 Hz is now V7..V15; the hub-on stream now holds three samples. The six header vectors' files hold PPG_SR 200 Hz with SMP_AVE 1, so V1-V3's blocks moved from 25 to 200 Hz, their times and payload start times with them (12 lines).

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release --no-fail-fast` | 112 test results, 1,863 passed, 0 failed; `verisense_algorithm_hub` 23, `verisense_data_file_cases` 22, `verisense_data_block_cases` 43, `verisense_vectors` 9 |
| Clippy | `cargo clippy --all-targets` | no new warning: the 10 it gives are all in files this change does not touch |
| Rustfmt | `rustfmt --check` on the changed Rust files | the changed code clean; the four hunks left in `tests/verisense_vectors.rs` are in code this change does not touch |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs <the .wasm>` | 356 of 356 traces and 9 of 9 Verisense vector files replayed identically (ABI 29) |
| TypeScript | `npm run typecheck`, `npm test`, against that module | typecheck clean, 504 of 504 |
| React Native | `node scripts/generate-core.mjs --check` | clean |
| Python | `python -m pytest -q tests` (in `bindings/python`), the library from the GNU build | 573 passed, on 3.10 |
| Java | `gradlew cleanTest test -PnativeDir=<the GNU build>` | 469 of 469, `VerisenseVectorsTest` 9 of 9 |

**Not run:** as above, and for the same reasons: C# (it replays none of the changed vector files), Swift, Dart, Android and React Native's own tests, and a unit.
