# DEV-1753's branch merged with `main` at C ABI 49

- **When:** 2026-12-23
- **Commit:** `DEV-1753_pypi_packaging` at `69887a7d`, the merge of `main` at `713decfa`, C ABI 49
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 with the GNU host (`x86_64-pc-windows-gnu`), the core built with
  `cargo build --release --lib`; Python 3.10.5 with pytest 9.2.0 and pyserial 3.5, without pandas
  or PySide6
- **Hardware:** none

`main` gained a docked unit's calibrations given by the host (DEV-1801, C ABI 49). The merge
conflicted in `bindings/TESTED.md` alone, in the core's and the Python binding's cells, where each
side had added runs. Both sides' entries are kept.

## What ran

| Check | Result |
|---|---|
| The core, `cargo build --release --lib` | built, no warnings |
| Python `pytest`, the whole suite | 775 passed, 18 skipped |
| `tools/check_docs.py` | 53 files, 0 errors |

The 18 skips are the ones that need pandas (10) or PySide6 (8). The suite holds `main`'s new
`test_abi_49.py` beside this branch's `test_dock_session.py`, `test_serial.py`,
`test_package.py` and `test_migrating.py`.

## What did not run

- **`cargo test` and clippy.** The laptop's disk had under 1 GB free, too little for the test
  binaries. The branch's own change to the Rust source is the text of one refusal, which
  `tests/logandstream/sd_data_file.rs` asserts; CI runs the Rust suites on the merge.
- **The wheel's build.** Nothing the wheel's build reads changed in the merge.
- **`release-python.yml`.** GitHub cannot start it until it is on `main`.
