# Settings on the running device on C ABI 35, on top of the capture-parity library's C ABI 34: recorded sensor, Node and cargo only, no hardware

- **When:** 2026-12-01
- **Commit:** `DEV-1541_live_set_sensors`, on the capture-parity library branch (`DEV-1542_library_abi34`, C ABI 34)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC) and the `wasm32-unknown-unknown` target; Node 24.16.0, TypeScript 7.0; Python 3.11.9;
  JDK 21 (Gradle 9.9); .NET SDK 10.0.400

What changed:

- `write_running_settings` (the sampling rate, the three enabled-sensors bytes, the GSR range and the internal expansion power
  set on a running device by their own setting commands, then asked for again) is C ABI 35, in every binding, with its two
  traces and the recorded sensor's acknowledgements. It was first built as C ABI 30 on an older capture-parity branch; the
  hardware run of that build is `2026-11-27-windows11-laptop-running-settings-abi-30.md` and is not repeated here.
- A write of the configuration, or of configuration memory, now compares with what the device runs (`running_config`), not only
  with what was last stored: after a running setting changed the device, writing the stored bytes again changes it back
  (`writing_back_the_stored_bytes_undoes_a_running_setting`).

## Tests

| Run | Result |
|---|---|
| `cargo test --release` | 1,946 passed, 0 failed (every trace replays through the C ABI) |
| TypeScript, `node --test test/*.test.ts`, `tsc` of the source, tests and examples | 550 passed, 0 failed; typecheck clean |
| WebAssembly, `node conformance/run_traces.mjs` | 375 of 375 traces and 9 of 9 Verisense vector files replayed identically (ABI 35) |
| React Native, `generate-core.mjs --check` and `npm test` | the generated core is what the header makes; 40 of 40 passed |
| Python, `pytest` | 621 passed |
| Java, `gradlew test checkJar` | 513 passed, 0 failed |
| C#, `dotnet test` | library 489, Capture 29, Capture UI 4: all passed |
| Dart 3.14.1, `dart analyze` and `dart test` | no errors (3 documentation notes in a file this branch does not touch); 502 passed, 0 failed |

## Not run

- Swift and Android: not built here; their sources follow the pattern of the other C ABI 34 calls.
- Any hardware. Whether the settings survive a power cycle is still unverified (see the C ABI 30 record).

## Again, on main after C ABI 34 merged, 2026-12-02

- **Commit:** this change's three commits replayed onto main at `7e1d4d6` (C ABI 34 merged), the
  README at C ABI 35 with 376 traces. A fresh checkout with its own target directory.
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Business 10.0.26200
- **Toolchains:** Rust 1.99.0 with the MSVC host from the Visual Studio Build Tools environment;
  Node 24.16.0, TypeScript 7.0.2; Python 3.10.5 in a fresh virtual environment; JDK 21.0.4 with
  Gradle 9.9.3; .NET SDK 10.0.301, the tests on .NET 8

| Suite | Result |
|---|---|
| Core (Rust) and the C ABI | `cargo test --release --no-fail-fast`: 1,958 passed, 0 failed |
| WebAssembly | 376 of 376 traces, 9 of 9 Verisense vector files, at ABI 35 |
| TypeScript | typecheck clean, 551 of 551 |
| React Native (Node) | the generated core matches the header; 40 of 40 |
| Python | 622 passed, on 3.10 |
| Java | the binding's 514 and Java Shimmer Capture's 61; checkJar |
| C# | 490, Capture 29, UI 4 |

Not run here: Swift and Dart, Android, units.
