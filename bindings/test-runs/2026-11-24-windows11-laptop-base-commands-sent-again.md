# A base's commands sent again (DEV-1548): the core and the bindings, no hardware

- **When:** 2026-11-24
- **Commit:** the `DEV-1548_smart_dock_retry` branch, on `1bd574d`
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the GNU host (`x86_64-pc-windows-gnu`; this machine's Visual Studio has no C++ workload, so no MSVC linker) and WinLibs gcc
  - Node 24.16.0
  - .NET SDK 8
  - JDK 21 (Temurin)
  - Python 3.10
- **Units:** none. No base was driven; the bench Base6's refusals that this answers are described in `src/smart_dock.rs`'s module documentation.

What changed: `SmartDockProtocol` (`src/smart_dock.rs`) sends a command whose try fails (an `E`, no answer in time, or a slot change answered with another slot) again 2000 ms later, up to 8 tries. The C ABI is unchanged. What did change:
- **Traces.** Five smart dock traces were regenerated, and `smart_dock_sent_again` was added.
- **Binding tests.** The Java and C# tests of a base's outcomes now drive 8 tries.
- **Host waits.** `SmartDockSession.start()` (TypeScript) and `hil/base_hil.py` now give the retries time.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release` | 108 suites, 1,775 passed, 0 failed. Run before the final edits to `src/smart_dock.rs` and `tests/smart_dock.rs` (documentation and formatting); `smart_dock`, `abi` and `replay` were rerun after them: 46, 43 and 6 passed, the traces unchanged |
| WebAssembly | `node conformance/run_traces.mjs` | 336 of 336 traces and 9 of 9 Verisense vector files replayed identically (ABI 25) |
| TypeScript | `npm run typecheck`, `npm test` | typecheck clean, 471 of 471, **with a local fix not in this change** (below) |
| Java | `gradlew test` | 448 of 448; `SmartDockProtocolTest` 5 of 5, its new test of a refusal taken on the second try among them |
| C# | `dotnet test tests/ShimmerResearch.LogAndStream.Tests --configuration Release` | 425 of 425 |
| Python | `python -m pytest -q` (in `bindings/python`) | 546 passed, on 3.10 |
| The offline HIL | `python -m pytest hil -q` | 66 passed, 8 skipped (they need a rig), 4 deselected. `test_base_offline.py` now waits for real: a silent base takes 22 s to fail, and a base that refuses three commands once or twice takes 8 s more |

**TypeScript on main does not load.** `src/core.ts` declares `boardValues` twice, a merge of #119 and #124. So `tsc` fails, and `node --test` fails every test file with `SyntaxError: Identifier 'boardValues' has already been declared`. The figures above are with the second copy removed in the working tree, then restored. The fix is a change of its own.

**Not run:**

| What | Why |
|---|---|
| Java Shimmer Capture, the C# Capture apps, the Python Capture app | no change reaches them: they drive no base |
| Swift, Dart, Android | no Swift, Dart or Android toolchain on this machine; only their `tick` documentation changed, and they replay the same traces |
| Any base, Base6 or Base15 | not run in this sitting. The scripted base in `tests/smart_dock.rs` and `hil/test_base_offline.py` plays the bench Base6's refusals as observed. `hil/base_hil.py` ran on the bench Base6 later that day, with the base's lost bytes replayed ([run](2026-11-24-windows11-laptop-hil-base6.md)) |
