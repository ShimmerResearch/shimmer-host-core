# C ABI 28: the checksum mode the handshake turns on

- **When:** 2026-11-29
- **Commit:** the commit that records this run, on the C ABI 27 commit (`2ddba0a`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the GNU host (`x86_64-pc-windows-gnu`) and WinLibs gcc; `wasm32-unknown-unknown` for the WebAssembly build
  - Node 24.16.0, TypeScript 5.9.3
  - .NET SDK 10.0.404, the tests on .NET 8
  - JDK 21 (Temurin), and Gradle 8.14.3
  - Python 3.10.11
- **Units:** none. No rig file and no `HIL_RIG`, so the offline HIL touched no hardware.

What changed: C ABI 28 adds `set_handshake_crc_mode` and `handshake_crc_mode`, the checksum mode the
handshake turns on (1 byte by default, 2, or 0 for no SET_CRC), in every binding, with two new
traces (`handshake_crc_two_bytes`, `handshake_crc_off`). The TypeScript, Python, C#, Dart and Java
sessions take it. The handshake's default is unchanged, so no existing trace changed; the two new
files were written with `SHIMMER_UPDATE_TRACES=1` for `tests/crc_mode.rs` alone, and the full suite
then passed without it.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release` | 109 suites, 1,807 passed, 0 failed; `--test abi` again after its last formatting change, 45 of 45 |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 347 of 347 traces and 9 of 9 Verisense vector files replayed identically (ABI 28) |
| TypeScript | `npm run typecheck`, `npm run build`, `npm test` (in `bindings/typescript`) | typecheck and build clean, 494 of 494 (the 2 new traces and 1 new session test among them) |
| React Native, the package's tests | `node scripts/generate-core.mjs`, `--check`, then `npm test` (in `bindings/typescript/react-native`) | `cpp/NativeCoreFunctions.cpp` regenerated (474 functions), 40 of 40 |
| Java | `gradlew test checkJar captureTest hilTest` | 460 of 460 (347 trace replays), checkJar passed, Java Shimmer Capture's tests 61 of 61, the HIL runners' tests 28 of 28 |
| C# | `dotnet test --configuration Release` (in `bindings/csharp`) | LogAndStream.Tests 437 of 437, ShimmerCapture.Tests 29 of 29, UiTests 4 of 4 |
| Python | `python -m pytest -q` (in `bindings/python`) | 564 passed, on 3.10 (the 2 new traces and 2 new session tests among them) |
| Python's offline HIL | `python -m pytest hil -q`, from the repository root | 67 passed, 8 skipped (they need a rig), 4 deselected |

Python's new mapping was broken once on purpose (`set_handshake_crc_mode` always passing 1), and
both new traces failed their replay; restored, both passed.

**Not run:**

| What | Why |
|---|---|
| Dart, and Flutter Capture | no Dart or Flutter on this laptop. `lib/src/native.dart` was edited by hand, as `tool/ffigen.dart` would write it (the two functions in name order, the ABI version 28), and the binding, its replay and its tests were not compiled or run |
| Swift, and SwiftUI Capture | no Mac. The binding's property and its replay changed; not compiled or run |
| Android, instrumented, and Android Capture's JVM tests | not run this time; the AAR replays the traces through the Java binding's replay, which passed |
| The Java and Python Capture checks against the recorded sensor | not run this time; neither app sets the new mode |
| The other bindings' mappings broken on purpose | only Python's was |
| Any unit | not in this run |
