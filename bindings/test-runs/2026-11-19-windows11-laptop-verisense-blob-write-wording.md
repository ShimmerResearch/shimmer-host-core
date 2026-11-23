# The Verisense calibration write's refusal, reworded: the core's tests, no hardware

- **When:** 2026-11-19
- **Commit:** the branch that rewords why a Verisense calibration write is refused before firmware
  v2.00.006, on main at `99f964d`
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC), from `rust-toolchain.toml`
- **Units:** none.

What changed: the docs (the library's, the C header's, the README's and every binding's) and the
refusal's text now say only that firmware before v2.00.006 does not support writing the calibration
blob. The rule is unchanged: the write is still refused unsent before v2.00.006, and when the
firmware is not known.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release --no-fail-fast` | **Withdrawn.** It reported 102 suites, 1,673 passed, but its target directory had been copied from another checkout with newer timestamps than this branch's sources, so Cargo did not rebuild the library and the run tested the code before this change. The run below, after merging main, rebuilt it |

## Again after merging main

Main gained the recorded Verisense and the Verisense session's queries (#123), CI's Avalonia step and Dependabot (#121), and a docs change (#120). With them merged, on 2026-11-23:

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release --no-fail-fast` | 103 suites, 1,688 passed, 0 failed |

## Not run here, and why

| What | Why |
|---|---|
| The bindings, and the traces replayed by WebAssembly | only doc comments changed in the bindings; no trace or vector file holds the refusal's text, and the C ABI is unchanged at 23 |
| A unit | none in this sitting |
