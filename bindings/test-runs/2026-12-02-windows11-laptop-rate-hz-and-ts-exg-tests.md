# Rates as numbers, and the TypeScript ExG card's logic under unit tests

**When:** 2026-12-02. **Commit:** the `DEV-1542_rate_hz_exg_tests` branch on `main` at `06ffee6`
(C ABI 36, unchanged). **Machine:** a Windows 11 laptop. **Hardware:** none; the recorded sensor
only.

## What changed

- **Rates as numbers.** Each rate setting (the wide-range accel's six tables, the LSM6DSV's IMU
  rate, both mags', the high-g accel's and the alternate mag's) carries its rates in Hz
  (`Setting::rates_hz`), and `rate_rows` reads them there instead of parsing each option's label.
  A unit test (`settings::rate_tests`) holds every table to its Java labels, so a label and its
  number cannot drift apart unseen. No output changes: every trace replays as before.
- **The TypeScript Capture's ExG card, tested.** Its rules moved out of the page into the
  package's `/capture` (`exgChoices`, `exgHolds`, `exgHeldModes`, `exgSettings`, `exgBankHex`,
  `parseExgBank`, `editExgBank`), as the other apps' are in a module of their own, and
  `test/capture-exg.test.ts` tests them on the recorded Shimmer3R's configuration taken as an
  SR47-8-1 board's. A register bank now takes bytes separated by spaces, commas, semicolons or
  colons, with or without 0x, as React Native's does; before, any other character also separated.

## Toolchains

Rust as `rust-toolchain.toml` pins it, through the Visual Studio 18 Build Tools; Node 24; Chrome,
headless.

## Results

| Suite | Command | Result |
|---|---|---|
| Core and the C ABI | `cargo test --release` | 1,968 passed, 0 failed (2 new: the rate tables against their labels) |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 378 of 378 traces and 9 of 9 Verisense vector files replayed |
| TypeScript | `npm run typecheck`, `npm run build`, `npm test` | typecheck clean; 603 of 603 (5 new: the ExG card) |
| Shimmer Capture (Rust), the page | `node examples/capture/serve.mjs`, headless Chrome, `node examples/capture/verify.mjs 9333` | 49 of 49, the ExG card's check among them |

## Not run

- Python, Java, C#, React Native, Android, Swift and Dart: the rate change reaches them only through
  `rate_rows`, whose output the traces hold unchanged, and their apps did not change.
- Any unit.
