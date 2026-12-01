# Both photodiodes of each Pulse+ PPG colour (PPG_BOTH_PDS): the core and the bindings, no hardware

- **When:** 2026-11-30
- **Commit:** branch `DEV-1629_hub_ppg_both_pds`, the commit that records this run (on `DEV-1624_fw_ppg_control` at `45ff133`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the GNU host (`x86_64-pc-windows-gnu`; this machine's Visual Studio has no C++ workload, so no MSVC linker) and WinLibs gcc; the WebAssembly and clippy with the MSVC host, which need no linker
  - Node 24.16.0
  - JDK 21 (OpenJDK 21.0.13), Gradle 8.14.3
  - Python 3.10.11
- **Units:** none here. The firmware's own bench run on an SR68-10 is on verisense-firmware#739.

What changed, in the core:
- **The rule.** From firmware v2.02.000, on a Pulse+ from revision 9, GEN_CFG_3's bit 6 (`PPG_BOTH_PDS`) has the PPG block hold both photodiodes of each of green, IR and red that is on, where one of them is on, whoever runs the PPG (`data_block::ppg_both_pds_active`, `has_ppg_both_pds`).
- **The block.** Each channel on is followed by its second photodiode's: `PPG_Green_PD3`, `PPG_IR_PD1`, `PPG_Red_PD1`, 6 bytes for each in place of 3, signed as the first. A stream's configuration says it (`Ppg::both_pds`, from `OperationalConfig::ppg_both_pds_active`); a file's header says it (bytes 17 and 29), and the file's walker sizes the block from it.
- **The operational configuration.** A setting, `ppg_both_pds`, byte 4 bit 6 alone, offered on a Pulse+ from revision 9 from v2.02.000.
- **A payload's fields.** On a Pulse+ from revision 9 from v2.02.000, `ppg_both_pds`.
- **The C ABI** is unchanged at 29: only the header's doc comment changed (React Native's generated core is unchanged by it), and the payload fields' doc comments in the Java, Python, Swift and TypeScript bindings.
- **Vectors.** `operational_config`, `data_blocks`, `data_files` and `calibration` were regenerated (`SHIMMER_UPDATE_TRACES=1`) and read: additions only, no line changed. New cases: the setting on an SR68-10 at v2.02.000 and v2.01.005; streams of the firmware change's vectors V1 (all three channels, with the hub at 25 and 200 Hz and with the firmware's own PPG) and V2 (IR and red, their second photodiodes at full scale), and V1's first nine bytes on v2.01.005; three files, with the hub, with the firmware's own PPG and on v2.01.005. The existing payloads of a Pulse+ from revision 9 at v2.02.000 gained `ppg_both_pds` 0. No reference data changed.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release --no-fail-fast` | 112 test results, 1,869 passed, 0 failed; `verisense_algorithm_hub` 25, `verisense_data_file_cases` 23, `verisense_data_block_cases` 46, `verisense_vectors` 9 |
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
| A unit | none in this sitting; the firmware's behaviour is from its own bench run on an SR68-10 (verisense-firmware#739) |

## Again, on main after DEV-1624's rate rule, 2026-12-01

This change rebuilt on main once DEV-1624 merged with its rate rule (the firmware's own PPG at
PPG_SR over SMP_AVE): the hub block's both-photodiode code was taken onto main as it was, and the
two tests that assumed the firmware's own PPG at 25 Hz now take the rate rule's 200 Hz for PPG_SR
code 2 and SMP_AVE 1.

- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200.
- **Toolchain:** Rust 1.99.0, the `rust-toolchain.toml` channel, with the MSVC host from the Visual
  Studio Build Tools environment, in a fresh target directory.
- **Vectors:** `SHIMMER_UPDATE_TRACES=1 cargo test --release --test verisense_vectors`, 9 passed.
  `data_blocks` and `data_files` regained this change's additions, 70 and 159 lines, and nothing
  else moved; the streamed blocks at 25 and 200 Hz with the hub, and 200 Hz with the firmware's own
  PPG.
- **Core (Rust):** `cargo test --release --no-fail-fast`, 1,871 passed, 0 failed.

Not run again: the bindings and the WebAssembly replay, which wait for the test pass after the open
pull requests are merged; and a unit.
