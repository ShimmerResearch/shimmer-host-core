# The capture-parity library calls alone on main, C ABI 34: recorded sensor, Node and cargo only, no hardware

- **When:** 2026-12-01
- **Commit:** `DEV-1542_library_abi34`, three commits on `main` at `ccecefb` (C ABI 33)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC) and the `wasm32-unknown-unknown` target; Node 24.16.0, TypeScript 7.0; Python 3.11.9;
  JDK 21 (Gradle 9.9); .NET SDK 10.0.400

This branch is the library half of the capture-parity work, without the Capture app, rebuilt on `main` so that it reviews on its
own. It adds C ABI 34 only: `read_configuration`, the ExG modes, the rate rows, the bytes the firmware rewrites, and why a sensor
or a setting is held.

## Tests

| Run | Result |
|---|---|
| `cargo test --release` | 1,939 passed, 0 failed (every trace replays through the C ABI) |
| TypeScript, `tsc` and `node --test test/*.test.ts` | typecheck clean; 548 passed, 0 failed |
| WebAssembly, `node conformance/run_traces.mjs` | 373 of 373 traces and 9 of 9 Verisense vector files replayed identically (ABI 34) |
| Python, `pytest` | 618 passed |
| Java, `gradlew test checkJar` | 510 passed, 0 failed |
| C#, `dotnet test` | library 487, Capture 29, Capture UI 4: all passed |
| Dart 3.14.1, `dart analyze` and `dart test` (the build hook builds the core) | no errors (3 documentation notes in a file this branch does not touch); 499 passed, 0 failed |

## Not run

- Swift and Android: not built here (no Mac, no NDK).
- Any hardware; the hardware runs of the earlier branch are in the other capture-parity records.

## The Dart event types

`dart test` had never been run on this binding. On `main` it failed 168 of 499 tests, for one reason: `EventType.fromCode` looked a code up by its place in the enum's declaration (`values[code - 1]`), and the factory test's report text (code 42, C ABI 27) is declared before the codes it follows, so every event from code 15 on was read as the one declared before it (a command result as the factory report's text). It now looks the code up in a map built from the members' own codes. This branch's trace `configuration_read_again` failed the same way before the fix, and everything passes after it.

## Again, with main merged and the review's fix, 2026-12-02

- **Commit:** this branch with main at `86336e2` merged (the estimate placed by the fastest packet,
  the bench records, Gradle 9.9.3), then the review's fix: a 0xFE before GET_INFOMEM's reply is a
  refusal only while `read_configuration` runs, and a stray byte before the handshake's, a write's
  read-back and a read by address. A fresh checkout with its own target directory.
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Business 10.0.26200
- **Toolchains:** Rust 1.99.0 with the MSVC host from the Visual Studio Build Tools environment;
  Node 24.16.0, TypeScript 7.0.2; Python 3.10.5 in a fresh virtual environment; JDK 21.0.4 with
  Gradle 9.9.3; .NET SDK 10.0.301, the tests on .NET 8
- **The fix's tests first:** `tests/session_calibration_writes.rs`,
  `a_stray_byte_before_a_configuration_memory_read_s_reply_is_no_refusal` and
  `a_stray_byte_before_a_write_s_configuration_read_back_is_no_refusal`: both failed on this branch
  before the fix (the read's reply dropped as 19 unexpected bytes; the write not complete) and both
  passed on main at `86336e2`, then passed with the fix.

| Suite | Result |
|---|---|
| Core (Rust) and the C ABI | `cargo test --release --no-fail-fast`: 1,951 passed, 0 failed |
| WebAssembly | 374 of 374 traces, 9 of 9 Verisense vector files, at ABI 34 |
| TypeScript | typecheck clean, 549 of 549 |
| React Native (Node) | the generated core matches the header; 40 of 40 |
| Python | 619 passed, on 3.10 |
| Java | the binding's 511 and Java Shimmer Capture's 61; checkJar |
| C# | 488, Capture 29, UI 4 |

Not run here: Swift and Dart (no Mac, no Dart SDK on this machine), Android, units.
