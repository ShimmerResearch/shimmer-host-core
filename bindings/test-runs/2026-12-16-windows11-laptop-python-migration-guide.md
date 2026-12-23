# The Python guide from pyshimmer, its examples run on the recorded sensor (DEV-1753)

- **When:** 2026-12-16
- **Commit:** this change (`DEV-1753_migration_guide`), on `main` at `ac166da2`, tested merged with the three open
  Python PRs it relies on: `DEV-1753_serial_link` (`acf34c02`), `DEV-1753_pandas` (`0362d4be`) and
  `DEV-1753_pypi_packaging` (`334bddcd`). C ABI 44
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Python 3.10.11, pytest 9.2.0; pandas 2.3.3 with numpy 2.2.6 where named; the library built
  from `ac166da2` (Rust 1.99.0)
- **Hardware:** none

`bindings/python/MIGRATING.md` maps pyshimmer 1.0's calls to this package's. `tests/test_migrating.py` checks
three things:
- each of its Python examples runs against the recorded sensor, with `Session.serial` and `DockSession.usb`
  pointed at it and an SD file in place of the card's;
- each `s.`, `dock.` and `c.` call its tables name exists on a live session, dock session and configuration
  edit;
- it links only to absolute addresses.

| What | Result |
|---|---|
| `python -m pytest tests/test_migrating.py`, with pandas | passed, 10 of 10: the seven examples, the calls named, the links, and that the guide has examples |
| The same without pandas, as CI's Python job runs | passed, 9; 1 skipped (the SD file example, which needs pandas) |
| What the examples printed | as the guide says: the handshake's summary; 91 samples in 2 s through `on_sample`; a configuration write `complete` at 51.2 Hz; 4.17 V and 100 %; the status by name; the clock; the dock's MAC `E747AA7D2F31` and the name `Shimmer_2F31`; 38,954 samples from the 13-minute Shimmer3R file, `Timestamp_CAL` in ms and `Accel_LN_X_CAL` in m/s² |
| A refusal the guide first claimed | not so: only an unknown key raised `ValueError`, while a 40-character name and a rate of 0 Hz were taken. The guide now says what an edit does instead: it follows Consensys' rules, `set_sensor_enabled` raises for a sensor the board lacks, and `c.problems` lists what is left |
| `tests/test_migrating.py` on `main` alone | does not collect: `DockSession` is not on `main` until `DEV-1753_serial_link` merges |
| Each pyshimmer call the tables name, in pyshimmer's 1.0.0 release | present, read from its source at the `v1.0.0` tag; two newer methods, not in 1.0.0, were left out |
| `python tools/check_docs.py` on `MIGRATING.md` and `README.md` | 0 errors, 0 warnings |

**Not run:**

- **On a real sensor:** the examples use only calls that other runs have tested on hardware (`Session.serial` and
  `DockSession.usb` on 2026-12-16).
- **Against pyshimmer:** none of its code was run, copied or changed. Only its public calls are named.
