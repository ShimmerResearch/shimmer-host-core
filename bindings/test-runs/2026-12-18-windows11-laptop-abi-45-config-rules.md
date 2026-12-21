# C ABI 45: what a configuration's device does with bytes 232 and 233, its default names, and blank bytes

- **When:** 2026-12-18
- **Commit:** this change, C ABI 45, from `main` at `81c20881`
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC), the core built with `cargo build --release` and for
  `wasm32-unknown-unknown`; Node 24.16.0; Python 3.14.5; Temurin JDK 21.0.4; .NET SDK 10.0.301 (the
  tests on net8.0)
- **Hardware:** none

Five rules the library already had came out through the C ABI, so that a host stops working them out
itself: `logandstream_config_board_support` (a Shimmer3R's SR48-6-0 board neither records presses
nor has the TTL input), `logandstream_config_button_log_mode_behaviour` (what byte 232 does as the
firmware reads it with byte 217 and the board), `logandstream_sound_level_supported_by_readback`
(byte 233 as written and as read back), `logandstream_config_default_text` (what an empty
`device_name` or `trial_name` becomes) and `logandstream_config_blank` (the first six bytes 0xFF).
Every binding carries them, and every binding's pin moved to 45.

| What | Result |
|---|---|
| `cargo test --release` | 2,310 passed in 10 binaries, among them `a_host_asks_what_a_configurations_device_does_with_it` (every value of byte 232 with byte 217's bit on and off, on two boards, against the library's own reading) and `the_header_gives_the_abi_45_codes_the_library_uses` |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| The WebAssembly build: `node conformance/run_traces.mjs` | 412 of 412 traces, 16 of 16 staged traces and 9 of 9 Verisense vector files replayed identically, at ABI 45 |
| TypeScript: `npm run typecheck`, `npm test` | clean; 754 passed, the new conformance test among them |
| React Native: `node scripts/generate-core.mjs`, then `--check` | regenerated, 679 functions; the check passes |
| Python: `pytest tests` | 707 passed, 7 skipped. The first run failed one test, `test_capture_reconnect.py`, because the scratch environment lacked `pyserial`; with it installed, that file passed (24, 3 skipped) |
| Java: `gradlew test` | 559 passed |
| C#: `dotnet test` | the binding's 538, Capture's 55 and its headless window's 7 passed |
| Swift | not run: no Swift toolchain here. Written to the header and checked against what the Python binding gives for the trace the Swift test uses; CI compiles it |
| Dart | not run: no Dart here. `lib/src/native.dart` was brought to the header by hand, in the form `tool/ffigen.dart` writes, with its constants regenerated from the header as that tool does; CI compares it with a fresh generation and runs the tests |

No hardware: nothing here reads a device. The calls read configuration bytes the traces and tests
give them.
