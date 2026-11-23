# C ABI 24 (the SR number: the board's identity written over Bluetooth and the dock, and the boards a host offers): every binding test this Windows laptop can run, no hardware

- **When:** 2026-11-17
- **Commit:** the DEV-1493 branch, from `e04c3e7` (the core) on, with the C ABI 24 commit on top
- **Where:** a Windows 11 laptop (Dell G16 7630, Intel Core i9-13900HX), Windows 11 Business 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 for `x86_64-pc-windows-gnu` (WinLibs MinGW-w64 GCC 16.2.0 as the linker), and its
    `wasm32-unknown-unknown` target. This laptop has no MSVC build tools, so the library the
    bindings loaded is the GNU build, not the MSVC one CI and the releases use.
  - Node 24.16.0
  - Python 3.10.11
  - Java 21 (Temurin 21.0.13), Gradle 8.14.3 (the wrapper), with
    `JAVA_TOOL_OPTIONS=-Djdk.net.unixdomain.tmpdir=C:\Windows\Temp`
  - .NET SDK 10.0.404, the tests targeting net8.0
- **Units:** none. Everything here ran against the conformance traces.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release` | 1,692 passed, 0 failed, 103 test binaries; four new traces, no existing trace changed. Again on 2026-11-18 with main's #106 merged in: 1,693 passed, 0 failed |
| WebAssembly | `cargo +1.99.0-x86_64-pc-windows-gnu build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 334 of 334 traces and 9 of 9 Verisense vector files replayed identically (ABI 24), and again with #106 merged in |
| Java | `./gradlew test -PnativeDir=<the release build>` | 437 passed, 0 failed: 334 traces, and the two new API tests |
| Python | `python -m pytest -q`, with `SHIMMER_LOGANDSTREAM_LIBRARY` set | 531 passed on 3.10.11 |
| C# | `dotnet test` of the binding's tests | 415 passed, 0 failed |
| TypeScript | `npm ci`, `npm run typecheck`, `npm run build`, `npm test` | typecheck and build clean; 461 passed, 0 failed |
| React Native, the package | `node scripts/generate-core.mjs`, then `--check`, then `npm test` | the native core regenerated from the header (434 functions, six new); 39 of 39 |

Each binding's new mapping was broken once on purpose and its replay failed, then restored:

| Binding | Broken | Caught by |
|---|---|---|
| Java | `writeExpansionBoard`'s revision and special revision swapped | `expansion_board_written` and `expansion_board_not_read_back`, the call on line 108 |
| Python | the same | the same two traces, line 108 |
| C# | `DockProtocol.WriteExpansionBoard`'s ID and revision swapped | `dock_expansion_board_written`, the call on line 25 |
| TypeScript | `DockProtocol.writeExpansionBoard`'s revision and special revision swapped | `dock_expansion_board_written`, line 25 |

## Again after merging main

Main gained the Capture apps' event markers and files (#117) before this branch was made; since then the recorded Verisense and the Verisense session's queries (#123), CI's Avalonia step and Dependabot (#121), and a docs change (#120). With them merged, on 2026-11-23, with the MSVC toolchain and a clean target directory:

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release --no-fail-fast` | 104 suites, 1,708 passed, 0 failed |
| WebAssembly | `node conformance/run_traces.mjs` | 334 of 334 traces and 9 of 9 Verisense vector files replayed identically (ABI 24) |
| TypeScript | typecheck, build, `npm test` | 467 passed |
| React Native, the package | `npm test` | 39 of 39 |

Not re-run after the merge: Java, Android, Python and C#, whose code main did not change.

## Not run here, and why

| What | Why |
|---|---|
| Swift | no Mac. Written on Windows and not compiled; each mapping read against `tests/abi.rs` instead of a mutation run |
| Dart | no Dart toolchain on this machine. Written on Windows, `native.dart` by hand as `tool/ffigen.dart` would write it (sorted, at 120 columns); not analyzed or run |
| Android, the AAR and LogAndStream Capture's JVM tests | not run in this sitting; the AAR compiles the Java binding's sources, which ran above |
| The Capture apps' tests (Java, C#, Python, Flutter, SwiftUI, the web page) | no app changed in this sitting: no app offers the SR number yet (`bindings/CAPTURE.md`) |
| The React Native native core on a device or simulator | not built in this sitting |
| Python 3.14 and 3.9 | not installed here |
| Anything over BLE, Bluetooth Classic or USB | no hardware in this sitting |
