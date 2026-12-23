# A file logged with SD sync: the refusal names Consensys PRO (DEV-1753)

- **When:** 2026-12-16
- **Commit:** this change (`DEV-1753_sd_sync_consensys_pro`), on `main` at `ac166da2`, C ABI 44
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 with the GNU host (`x86_64-pc-windows-gnu`), the core built with
  `cargo build --release`; rustfmt 1.99.0 (MSVC host); Python 3.10.11, pytest 9.2.0
- **Hardware:** none

Files logged with SD sync are imported by Consensys PRO, so the core's refusal now ends "import it with
Consensys PRO", and each place that sends a reader to Consensys for those files names Consensys PRO: the core's
and the header's comments, `docs/SHIMMER3_SD_CARD.md`, and each binding's `SdDataFile` error docs. The trace that
records the refusal was re-recorded with `SHIMMER_UPDATE_TRACES=1`.

## What ran

| What | Result |
|---|---|
| `SHIMMER_UPDATE_TRACES=1 cargo test --release --test logandstream traces_of_files_this_library_does_not_read` | passed; of its three traces, only `sd_a_file_logged_with_sd_sync_is_refused` changed, by its one `event error` line. The other two were written back byte for byte |
| `cargo test --release` | 2,308 passed, 0 failed, in 10 test binaries |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| `rustfmt --check` on the two Rust files changed | `tests/logandstream/sd_data_file.rs` clean; `src/logandstream/model.rs` has the same 8 diffs as `main`'s copy, at the same lines, none from this change |
| Python: `pytest` | 706 passed, 7 skipped (the Capture window's tests: no PySide6 in this environment) |
| `python tools/check_docs.py` | 50 files: 0 errors; 1 warning, in `docs/C_ABI_RENAMES.md`, which this change does not touch |

**Not run here:** the other bindings' suites and the WebAssembly trace replay, which CI runs on this change. Each
binding's test of the refusal checks that the message contains "import it with Consensys", which it still does,
and each replays the re-recorded trace.
