# Python: SD files, SD sessions and streams as pandas DataFrames (DEV-1753)

- **When:** 2026-12-16
- **Commit:** this change (`DEV-1753_pandas`), on `main` at `ac166da2`, C ABI 44
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 44), built by `cargo build --release` from `ac166da2` with Rust 1.99.0
  (GNU host); Python 3.10.11 with pytest 9.2.0, pandas 2.3.3 and numpy 2.2.6. A second environment has no
  pandas, as CI's Python job does
- **Hardware:** none

`shimmer_host_core.logandstream.dataframe` reads SD data into pandas DataFrames:

- `sd_file_dataframe(path)` reads one SD data file.
- `sd_session_dataframe(folder)` reads a logging session's files as one recording.
- `Session.stream_dataframe(seconds)` gives a stream's samples.
- `samples_dataframe(samples, channels)` gives any samples.

The columns are named as Shimmer Capture's recordings name them, and the units are in `attrs`. pandas is
an extra, `shimmer-host-core[pandas]`, and is imported only when a helper is called.

| What | Result |
|---|---|
| `python -m pytest`, in `bindings/python`, with pandas | passed, 718; 7 skipped (no PySide6). `tests/test_dataframe.py` 12 of 12 among them |
| `tests/test_dataframe.py` with no pandas | 3 passed (the column names, and the message saying to install the extra), 9 skipped |
| `sd_file_dataframe` on `shimmer3_imu_gsr_bmp280_15min.bin` (15 minutes at 102.4 Hz) | 93,994 rows by 42 columns in 1.6 s, every value equal to what `SdDataFile` gives |
| `python tools/check_docs.py` on the changed docs | 0 errors, 0 warnings |

**Not run:**

- **A stream from a device into a DataFrame:** `Session.stream_dataframe` ran against the recorded sensor only.
  The stream itself is `Session.stream`'s, unchanged.
- **CI with pandas:** CI's Python job installs pytest and pyserial, not pandas. There, the nine tests that need
  pandas skip.

## Findings

- **Columns can't collide:** in every SD test file, each channel's name and format make a column name
  that no other channel has.
