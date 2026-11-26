# A base's commands sent up to 15 times (DEV-1548): the core and the bindings, no hardware

- **When:** 2026-11-25
- **Commit:** the `DEV-1548_smart_dock_retry` branch, at `093a262` with `TRIES` raised to 15 (the commit that records this run)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the GNU host (`x86_64-pc-windows-gnu`; this machine's Visual Studio has no C++ workload, so no MSVC linker) and WinLibs gcc
  - Node 24.16.0
  - .NET SDK 8
  - JDK 21 (Temurin)
  - Python 3.10
- **Units:** none.

What changed: `SmartDockProtocol`'s `TRIES` (`src/smart_dock.rs`) went from 8 to 15, the count the HIL harness's Base6 driver moved to after the bench Base6 refused one select 8 times in a row. The retry interval stays 2000 ms. A base that never takes a command now costs longer: refused on every try, 28 s (was 14 s); unanswered, 43 s (was 22 s); a slot change unanswered, 178 s (was 94 s). The C ABI is unchanged. What did change:
- **Traces.** Six smart dock traces were regenerated: `smart_dock_refused`, `smart_dock_unanswered`, `smart_dock_other_slot`, `smart_dock_connect_refused` and `smart_dock_connect_unanswered` drive 15 tries, and `smart_dock_sent_again` says "of 15".
- **Binding tests.** The Java and C# tests of a base's outcomes drive 15 tries.
- **Host waits.** `SmartDockSession.start()` (TypeScript) waits 90 s, not 50 s, and `hil/base_hil.py`'s step limits rose to match (connect 95 s, a query 50 s, a release 185 s, a select 190 s).

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release` | 108 suites, 1,775 passed, 0 failed. `smart_dock` 46 of 46, rerun after one line of `tests/smart_dock.rs` was rewrapped for rustfmt |
| WebAssembly | `node conformance/run_traces.mjs` | 336 of 336 traces and 9 of 9 Verisense vector files replayed identically (ABI 25) |
| TypeScript | `npm run typecheck`, `npm test` | typecheck clean, 471 of 471, with main's fix for its duplicate `boardValues` (#146) applied to the working tree, then taken out. Again once main (#146, #147) was merged into the branch, with no local change: typecheck clean, and 471 of 471 in 10 of 11 runs. The first of them failed one test, which was not captured; the 10 runs after it passed |
| Java | `gradlew test` | 448 of 448 |
| C# | `dotnet test tests/ShimmerResearch.LogAndStream.Tests --configuration Release` | 425 of 425 |
| Python | `python -m pytest -q` (in `bindings/python`) | 546 passed, on 3.10 |
| The offline HIL | `python -m pytest hil -q` | 67 passed, 8 skipped (they need a rig), 4 deselected. A silent base now takes 43 s to fail `base.connect` |

**Not run:**

| What | Why |
|---|---|
| The Capture apps | no change reaches them: they drive no base |
| Swift, Dart, Android | no Swift, Dart or Android toolchain on this machine; they replay the same traces, and none of their code names the count |
| Any base, Base6 or Base15 | not in this run. The bench Base6 was run at 15 tries later the same day ([run](2026-11-25-windows11-laptop-hil-base6-15-tries.md)): every item passed in 4 runs, and every command was taken on its first or second try, as at 8 on 24 Nov ([run](2026-11-24-windows11-laptop-hil-base6.md)). A Base15 was run that afternoon too ([run](2026-11-25-windows11-laptop-hil-base15-15-tries.md)) |
