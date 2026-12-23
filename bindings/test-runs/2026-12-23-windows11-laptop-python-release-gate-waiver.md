# The Python release gate and a waiver for a failed run, after review (DEV-1753)

- **When:** 2026-12-23
- **Commit:** `DEV-1753_pypi_packaging` at `f45f88d6`, C ABI 48
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 with the GNU host (`x86_64-pc-windows-gnu`), the core built with
  `cargo build --release --lib`; Python 3.10.5 with pytest 9.2.0, pyserial 3.5, twine 7.0.0 and
  setuptools 84.2.1 (the wheel's build), without pandas or PySide6
- **Hardware:** none

A review of the branch changed four files: `release-python.yml` now refuses a waiver while the
commit's latest `hostcore-hil (python)` status is a failure or an error, `docs/RELEASING.md` says
so and adds what a rehearsal needs, which copy of the workflow runs and that no source distribution
is built, `pyproject.toml` gains a Repository link, and `PYPI.md`'s example takes a made-up address.

## What ran

| What | Result |
|---|---|
| The gate's hardware-test step, taken from `release-python.yml` and run in bash with `gh` replaced by a function that answers with a chosen status and release notes | 16 cases, each as expected. Passed: a success; the newest status a success after a failure; a waiver with no status, with a pending one, and with only another context's failure; a published release whose notes say "waived under" with no status. Refused: no status and no waiver; a failure with no waiver; a waiver with a failure and with an error, by hand and from a published release's notes; a waiver that is not a Jira key. A dry run warned and went on, with a failure and with no status |
| `python build_wheel.py` (this machine) | `shimmer_host_core-0.1.0-py3-none-win_amd64.whl`: passed its checks, `twine check --strict` included. 41 files: the package, one library, the licence and the metadata, which has the Repository link |
| The wheel installed alone in a fresh venv, outside the checkout: `python -m shimmer_host_core` | loaded the wheel's own library: 0.1.0, ABI 48; a protocol connects. Run at `e564a51a`, before the four files changed; none of them is in the package |
| Python: `pytest` | 772 passed, 17 skipped (no pandas, no PySide6) |
| `python tools/check_docs.py` | 53 files: 0 errors; 6 warnings, none in a file this branch's review changed |
| The workflow file read as YAML | parses; five jobs |

The first `pytest` run of the day failed 5 of `test_migrating.py`'s examples with "No space left on
device": the laptop's disk was full. With space freed, the same tree gave the result above.

**Not run here:** `release-python.yml` itself, which GitHub cannot start until the file is on
`main`. So the Linux and macOS wheels, the draft and the uploads are untried on a runner; a dry run
(`gh workflow run "Release Python" --ref main`) is the first test of them. Nor `cargo test` and
clippy, as no Rust source changed, nor the other bindings' suites.

## Later the same day: the guide's examples name no bench unit

At `acf6f9d7`, `MIGRATING.md`'s dock address and SD session folder are made up, and
`test_migrating.py` makes the folder under the new name. With pandas 2.3.3 installed:
`pytest tests/test_migrating.py tests/test_dataframe.py tests/test_package.py` gave 26 passed,
none skipped, every example in the guide run against the recorded sensor; `tools/check_docs.py`
0 errors. The rest of the suite was not run again: nothing else changed.

## And the package's new docstrings

At `790e7f8c`, the five docstring lines this branch adds that named a bench unit's address or port
name give the made-up ones instead. Python `pytest`, without pandas or PySide6: 772 passed, 17
skipped.
