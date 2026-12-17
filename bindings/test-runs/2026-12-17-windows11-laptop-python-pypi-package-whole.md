# The Python package for PyPI, all of it on one branch (DEV-1753)

- **When:** 2026-12-17
- **Commit:** `DEV-1753_pypi_packaging` at `c4ae49d4`, on `main` at `d90ba90a`, C ABI 44
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 with the GNU host (`x86_64-pc-windows-gnu`), the core built with
  `cargo build --release`; Python 3.10.11, pytest 9.1.1, pandas 2.3.3, pyserial 3.5, PySide6
- **Hardware:** none

DEV-1753's five pieces of work, rebased together onto `main`: the package made ready for PyPI and its
release workflow, the serial links and `DockSession`, the DataFrame helpers, the guide from pyshimmer,
and the SD-sync refusal naming Consensys PRO. Each piece was tested on its own on 2026-12-16; this run
is of the whole branch, after the merge conflicts in `bindings/TESTED.md`, `docs/RELEASING.md` and
`bindings/python/pyproject.toml` were resolved, and after `PYPI.md` was brought up to date with the
serial links, the dock and the DataFrames.

## What ran

| What | Result |
|---|---|
| `cargo test --release` | 2,308 passed, 0 failed, in 10 test binaries |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| Python: `pytest`, with pandas and PySide6 installed | 764 passed, none skipped. That includes `test_package.py`, `test_serial.py`, `test_dock_session.py`, `test_dataframe.py` with pandas, and `test_migrating.py`, every example in the guide run against the recorded sensor |
| `python tools/check_docs.py` | 52 files: 0 errors; 1 warning, in `docs/C_ABI_RENAMES.md`, which this branch does not touch |

**Not run here:** the five wheels. They were built and checked on 2026-12-16, `build_wheel.py` and
`setup.py` are unchanged since, and CI builds a wheel and loads it. Nor the other bindings' suites and
the WebAssembly trace replay, which CI runs on this branch. No hardware: the pieces that reach a
device were run on units on 2026-12-16, each in its own record.
