# C ABI 51: a Verisense session's queries and links, after `main`'s C ABI 49 and 50 were merged in (DEV-1842)

- **When:** 2026-12-23
- **Commit:** this change: DEV-1842's branch with `main` at `b2a9edf9` (C ABI 50) merged in, C ABI 51
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 on the GNU host (`x86_64-pc-windows-gnu`), the core built with
  `cargo build --release` and for `wasm32-unknown-unknown`; clippy from the same release's MSVC host;
  Node 24.16.0; Python 3.10.11; Temurin JDK 21.0.13; .NET SDK 10.0.405 (the tests on net8.0); Dart
  3.13.7; the Android SDK, without the NDK build
- **Hardware:** none

`main` took C ABI 49 for a docked unit's calibrations (DEV-1801) and C ABI 50 for the clock-drift
monitor (DEV-1833). This branch was numbered 51 from the start, so its number did not change, and no
call or event did. The run before the merge, with the runs on units, is
[the 22 December record](2026-12-22-windows11-laptop-abi-51-verisense-link-and-queries.md).

## What changed with the merge

- The version checks that came with `main`'s C ABI 49 and 50 tests say 51.
- There are 418 traces: `main`'s 413 and this branch's five.
- React Native's generated core, generated again, has 729 functions: `main`'s 728 and this branch's one.
- Dart's `native.dart` holds both sets of declarations as git merged them. It was not generated again
  here, so CI's ffigen check is its first.

## What ran

| What | Result |
|---|---|
| `cargo test --profile test-release` | 2,400 passed in 10 binaries |
| `cargo clippy --all-targets --profile test-release -- -D warnings` | clean |
| The WebAssembly build: `node conformance/run_traces.mjs` | 418 of 418 traces, 16 of 16 staged traces and 9 of 9 Verisense vector files replayed identically, at ABI 51 |
| TypeScript: `npm run typecheck`, `npm run build`, `npm run example:build`, `npm test` | clean; 826 passed |
| The TypeScript Capture page in headless Chrome: `examples/capture/verify.mjs` | 50 of 50 checks |
| React Native: `node scripts/generate-core.mjs --check`, `npm test` | the generated core is what the header makes, 729 functions; 80 passed |
| Python: `pytest` | 813 passed, none skipped |
| C#: `dotnet test` | the binding's 579, Capture's 62 and its headless window's 7 passed |
| Java: `gradlew test checkJar captureTest` | `test` 598, `captureTest` 106, `checkJar` passed |
| Android: `gradlew :capture:testDebugUnitTest -PnativeDir=../../../target/release -x :cargoNdk` | 144 passed, none skipped. The AAR and the Capture APK were not built: no NDK here |
| Dart: `dart analyze --fatal-infos`, `dart test`, the build hook switched to the GNU toolchain in a copy of the tree | no issues; 593 passed |
| `python tools/check_docs.py` | no errors |

The first C# run failed on two version checks that still said 50. Both were corrected and the binding's
tests run again: the number above is the second run's.

## Not run

- **Swift:** no toolchain here. CI compiles and tests it.
- **The React Native example's** conformance run and typecheck: its packages are not installed here.
- **A unit.** The merge changed nothing in a Verisense's links or its session, and the 22 December
  record's runs on units were not repeated.
