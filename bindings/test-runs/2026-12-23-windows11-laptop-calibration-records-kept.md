# The calibration dump written back keeps every record (DEV-1852)

- **When:** 2026-12-23
- **Commit:** this change, on `main` at `4a54e4dc`, C ABI 50
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0, GNU for the tests and the library Python loads, MSVC for clippy and
  `wasm32-unknown-unknown`; Node 24.16.0; Python 3.10.5
- **Hardware:** none

A calibration dump the library writes, over Bluetooth or for a docked unit's card, now keeps the
records the device has no calibration for, byte for byte. It left them out before. No call changed.

## What ran

| What | Result |
|---|---|
| The three new tests in `tests/logandstream/calibration_from_host.rs`, on the unchanged library | all three failed; the first: "10 of 18 records taken; lost from the dump to write back (sensor, range): [(32, 1), (32, 2), (32, 3), (32, 4), (32, 5), (32, 6), (33, 0), (34, 0)]" |
| `cargo test --release` | 2,397 passed in 10 binaries |
| `cargo test --profile test-release`, after moving the change onto `main` at `f63d2e56` | 2,397 passed in 10 binaries |
| `cargo clippy --all-targets -- -D warnings` | clean |
| The WebAssembly build: `node conformance/run_traces.mjs` | 413 of 413 traces, 16 of 16 staged traces and 9 of 9 Verisense vector files replayed identically |
| TypeScript: `npm test` | 778 passed |
| React Native: `node scripts/generate-core.mjs --check` | the generated core is what the header makes |
| Python: `pytest` | 793 passed, 8 skipped |

**The one trace that changed,** `dock_range_change_with_the_cards_calibration_file`, changed on one
line: the dump written back gained the LSM303 mag's ranges 1 to 6, each the card's file's record byte
for byte. No other record changed.

**Against the Java driver:** its reference dumps leave these records out, so the tests compare the
library's dump with them byte for byte once those records are set aside, and check that the ones set
aside are what the device sent.

## Findings

- **`cargo test` without `--release` fails in the test helpers:** `tests/common/trace.rs` line 64
  subtracts with overflow in two `library` tests, and `tests/ffi/abi.rs` line 64 makes a slice from
  a null pointer, which stops the `ffi` tests. This change touches neither file. The release build,
  which the repository and CI use, does not make those checks.

## Not run

- **On a unit:** that a Shimmer3 and a Shimmer3R hold the kept records after an undock, and after a
  write over Bluetooth.
- **Java, Android, C#, Dart, Swift and React Native's tests:** left to CI. Their code did not change,
  and they replay the changed trace.
