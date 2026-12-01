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

## Not run

- Dart, Swift and Android: not built here (no Dart SDK, no Mac, no NDK).
- Any hardware; the hardware runs of the earlier branch are in the other capture-parity records.
