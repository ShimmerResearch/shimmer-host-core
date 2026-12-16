# The Python package made ready for PyPI: its metadata, licence, page and wheels (DEV-1753)

- **When:** 2026-12-16
- **Commit:** this change (`DEV-1753_pypi_packaging`), on `main` at `ac166da2`, C ABI 44
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (GNU host); for Linux, cargo-zigbuild 0.25.0 with ziglang 0.17.1; Python 3.10.11
  with setuptools 77 or later (pip's build environment), twine 7.0.0 and pytest 9.2.0
- **Hardware:** none

The package's metadata in the PEP 639 form, its licence carried in the wheel, `PYPI.md` as its page, and
`build_wheel.py`, which builds a wheel with the platform tag PyPI takes and checks it.

| What | Result |
|---|---|
| `cargo build --release --lib` (GNU host) | built `shimmer_host_core.dll` in 66 s |
| `python -m pytest`, in `bindings/python` | passed, 708; 7 skipped (no PySide6 in the environment); `tests/test_package.py` 2 of 2 |
| `python build_wheel.py` (this machine) | `shimmer_host_core-0.1.0-py3-none-win_amd64.whl`, 1,417,167 bytes: passed its checks, `twine check --strict` included |
| The `win_amd64` wheel installed alone in a fresh venv, outside the checkout: `python -m shimmer_host_core` | loaded the wheel's own library: 0.1.0, ABI 44; a protocol connects |
| The wheel's metadata | `Metadata-Version: 2.4`, `License-Expression: LicenseRef-Shimmer-Hardware`, `License-File: LICENSE`, the licence at `shimmer_host_core-0.1.0.dist-info/licenses/LICENSE`, one library |
| `python build_wheel.py --target x86_64-unknown-linux-gnu` | `manylinux_2_17_x86_64`, 1,121,632 bytes: passed its checks. The library is x86-64 and needs glibc 2.14 at most |
| `python build_wheel.py --target aarch64-unknown-linux-gnu` | `manylinux_2_17_aarch64`, 1,060,398 bytes: passed its checks. The library is AArch64 and needs glibc 2.17 at most |
| The checks against a wrong claim: the aarch64 wheel checked as `manylinux_2_12_aarch64`, then with a Windows library's name | failed, as they should: the tag, glibc 2.17 newer than 2.12, and the library's name each reported |
| `python tools/check_docs.py` on `PYPI.md` and `README.md` | 0 errors, 0 warnings |

**Not run:**

- **Loading the two manylinux wheels:** this laptop has no Linux (no WSL, and Docker is not working).
- **The macOS wheels:** they need a Mac.
- **`win_arm64`:** it needs the MSVC ARM64 tools, which this laptop does not have.
- **An upload:** nothing went to PyPI or TestPyPI.

## Findings

- **A Linux library from cargo-zigbuild meets manylinux 2.17** with no other change to the build. Neither library
  needs a glibc symbol newer than 2.17.
- **The wheel had not carried the licence before this change.** The licence's condition 2 asks for it in a binary
  redistribution.
