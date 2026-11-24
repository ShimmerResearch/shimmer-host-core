# Input no device should send, taken without a panic and without growing for ever: the core's tests, no hardware

- **When:** 2026-11-19
- **Commit:** the branch that fixes the four panics and the three unbounded or quadratic costs a
  fuzzing pass found, on main at `99f964d`
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC), from `rust-toolchain.toml`; Node 24.16.0
- **Units:** none.

What changed, library only, the C ABI unchanged at 23:
- a board reply too short to name a board fails the handshake;
- a calibration dump whose first reply cannot hold its length is left unapplied;
- a GSR range setting of 5-7 decodes as auto range, as the firmware takes it;
- ExG registers are not written into a configuration the device never gave;
- a Verisense factory test report past 1 MiB with no `TEST END` is given up;
- the gyro's on-the-fly window for a rate that is no rate keeps nothing;
- the dock and an SD download drop junk in linear time.

## The tests

| Suite | Command | Result |
|---|---|---|
| The new cases, on main as it stood | `cargo test --release --test bad_input` | 7 of 7 failed: five panicked in the library (`protocol.rs` at the board reply, the calibration dump and the ExG write; `sensors.rs` at both GSR tables), and the report and the gyro window failed their assertions |
| The same, with the fixes | `cargo test --release --test bad_input` | 7 passed |
| Core (Rust) and the C ABI | `cargo test --release --no-fail-fast` | 103 suites, 1,680 passed, 0 failed (the 7 new among them); no trace or reference vector rewritten |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 330 of 330 traces and 9 of 9 Verisense vector files replayed identically (ABI 23) |

Outside the repository, a fuzzing harness over the library's public API:
- **Its reproductions** of each finding: none panics now. With a sampling divider of 0 the gyro
  window keeps nothing. A Verisense report fed 49 MB with no `TEST END` keeps 1 MiB.
- **Its touched targets** with a new seed: the protocol, SD and dock traces, the SD download, SD
  data files, the Verisense session and the calibration dump. 1.7 million inputs, no panic, no
  hang.
- **1 MiB of junk in one call:**

| | Before | After |
|---|---|---|
| The dock | 15.8 s | 1.1 ms |
| An SD download | 10.1 s | 0.7 ms |

## Again after merging main

Main gained the recorded Verisense and the Verisense session's queries (#123), CI's Avalonia step and Dependabot (#121), and a docs change (#120). With them merged, on 2026-11-23:

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release --no-fail-fast` | 104 suites, 1,695 passed, 0 failed |
| WebAssembly | `node conformance/run_traces.mjs` | 330 of 330 traces and 9 of 9 Verisense vector files replayed identically |

## Not run here, and why

| What | Why |
|---|---|
| The bindings | the C ABI is unchanged at 23, and each change reaches them through calls they already make; the trace replays above cover the library under them |
| A unit | none in this sitting; no Shimmer sends any of these inputs |
