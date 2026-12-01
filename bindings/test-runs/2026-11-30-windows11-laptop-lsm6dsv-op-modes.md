# The LSM6DSV's operating modes (DEV-1638): the core and two bindings' replays, no hardware

- **When:** 2026-11-30
- **Commit:** the `DEV-1638_lsm6dsv_op_modes` branch, the commit that records this run (on main at `c4b0cbe`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the GNU host (`x86_64-pc-windows-gnu`; this machine's Visual Studio has no C++ workload, so no MSVC linker) and WinLibs gcc; the WebAssembly built with the same toolchain
  - Node 24.16.0
  - Python 3.10.11
- **Units:** none.

What changed, in the core only:
- **Two settings** on a second-generation board, offered where the other LSM6DSV settings are: `lsm6dsv_accel_op_mode` (byte 18, bits 7-6: high-performance, or low-power mode 1, 2 or 3) and `lsm6dsv_gyro_op_mode` (byte 20, bit 2: high-performance or low-power). Both are read and written by key through the C ABI, as every setting is, so no call and no binding changed.
- **The rates' options** say which modes have them: the accel's 1.875 Hz "(low-power only)", its 7.5 Hz and 480 Hz and up "(high-performance only)", the gyro's 480 Hz and up "(high-performance only)". The gyro's code 1, which the datasheet reserves, is no longer an option and is refused.
- **In Rust only:** the firmware's rule for a rate a mode lacks (`lsm6dsv_accel_rate_for_mode`, `lsm6dsv_gyro_rate_for_mode`), `OperationalConfig::lsm6dsv_run` and `lsm6dsv_issues`, `LSM6DSV_OP_MODES_MIN_FIRMWARE` (None: no release carries the modes yet), and the modes in `data_block::Lsm6dsv`, from a payload header or a configuration.
- **Vectors.** `operational_config.vectors` was regenerated (`SHIMMER_UPDATE_TRACES=1`) and read line by line. On each of the 22 second-generation configurations: the two new settings with their options, the accel's options 1, 2 and 8-12 relabelled, and the gyro's option 1 gone and 8-12 relabelled. In the two runs that set every setting (an SR68-9 and an SR61-5), the two new settings set and read back, and every later `bytes` line differing only in byte 18's bits 7-6 (37 of them also in byte 20's bit 2), as those settings now leave them. No refusal changed. No other vector file or trace changed.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release --no-fail-fast` | 113 suites, 1,870 passed, 0 failed. The new `verisense_lsm6dsv_op_modes` 16 of 16 among them, and a new payload-header case in `verisense_data_file_cases`. Before the vectors were regenerated, the same run failed only `operational_configurations_and_their_edits_are_written_as_vectors` and the C ABI's replay of `operational_config.vectors`, as expected |
| WebAssembly | `cargo +1.99.0-x86_64-pc-windows-gnu build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs <the .wasm>` | 356 of 356 traces and 9 of 9 Verisense vector files replayed identically (ABI 29) |
| Python | `python -m pytest -q tests` (in `bindings/python`), the library from `target/release` | 573 passed, on 3.10 |
| Format and lint | `rustfmt --check` on the changed files; `cargo +1.99.0-x86_64-pc-windows-gnu clippy --all-targets` | the changed files formatted; clippy reports nothing in them (its warnings are in files this change does not touch) |

**Not run:**

| What | Why |
|---|---|
| Java, TypeScript, C# | the change reaches them only as data in `operational_config.vectors`, which their replays read setting by setting through the C ABI; WebAssembly and Python replayed the new file. C# replays only the `utilities` vectors |
| Swift, Dart (and Flutter), Android, React Native | no Swift, Dart or Android toolchain on this machine; no code of theirs changed |
| The Capture apps, the offline HIL | no change reaches them: none edits a Verisense's configuration |
| A unit | no firmware release carries the modes yet; the rule is the firmware's own (`lsm6dsv_op_mode.h`), with its tables written out in the tests |

## Again, with main merged after DEV-1624 and DEV-1629, 2026-12-01

Main gained the firmware's own Pulse+ PPG and both photodiodes, which add settings in byte 4 and
lines in the same vector file. The merge kept both sides of the README and of `OperationalConfig`.

- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200.
- **Toolchain:** Rust 1.99.0, the `rust-toolchain.toml` channel, with the MSVC host from the Visual
  Studio Build Tools environment, in a fresh target directory.
- **Vectors:** `SHIMMER_UPDATE_TRACES=1 cargo test --release --test verisense_vectors`, 9 passed.
  `operational_config` regenerated: the file git merged line by line was out of order where both
  sides had added, and came out with 80 lines added and 52 removed against it.
- **Core (Rust):** `cargo test --release --no-fail-fast`, 1,888 passed, 0 failed.

Not run again: the bindings and the WebAssembly replay, which wait for the test pass after the open
pull requests are merged; and a unit.
