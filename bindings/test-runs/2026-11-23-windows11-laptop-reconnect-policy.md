# The reconnect policy (DEV-1484): the core's tests, no hardware

- **When:** 2026-11-23
- **Commit:** `6e5a2a9` (`DEV-1484_reconnect_policy`, PR #118), on `0c16577`
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 (MSVC), the `rust-toolchain.toml` channel, installed for this run
- **Units:** none. `src/reconnect.rs` does no I/O and nothing calls it yet, so there is no link to
  test on.

What changed: `src/reconnect.rs` and `tests/reconnect.rs`. The reconnect schedule
(`reconnect_delay_ms`, `next_reconnect_delay_ms`), the `Reconnector` state machine on the host's
clock (per-try timeout, abandoned tries, a late link closed), and `plan_stream_resume`. It is not in
the C ABI, so no binding, trace or vector can reach it, and none of them changed.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core | `cargo test --release` | 1,698 passed, 0 failed, 0 ignored, over 103 test targets, doc tests included; `tests/reconnect.rs`: 27 of 27 |

**Not run:**

| What | Why |
|---|---|
| WebAssembly, Java, Python, C#, TypeScript, Android and the other bindings | the C ABI is unchanged (the new module is not exported), so their traces and vectors cannot differ |
| Any unit over BLE or Bluetooth Classic | nothing calls the policy yet: no session reconnects. The firmware's lost-link behaviour that `plan_stream_resume` assumes (stream stopped, SD log left running) is read from `log-and-stream-common`'s source, not observed on a unit |
| `cargo clippy`, `cargo fmt --check` | not installed with the `minimal` toolchain profile |

## Again after merging main

Main gained the recorded Verisense and the Verisense session's queries (#123), CI's Avalonia step and Dependabot (#121), and a docs change (#120). With them merged, on 2026-11-23, with the MSVC toolchain and a clean target directory:

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release --no-fail-fast` | 104 suites, 1,715 passed, 0 failed |
| WebAssembly | `node conformance/run_traces.mjs` | 330 of 330 traces and 9 of 9 Verisense vector files replayed identically (ABI 23) |
