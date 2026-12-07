# The device's clock against the host's on C ABI 37: recorded traces, Node, cargo and every Windows binding, no hardware

- **When:** 2026-12-07
- **Commit:** this change, on C ABI 36 (`main` at `f4d84ac`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (`x86_64-pc-windows-gnu`) and the `wasm32-unknown-unknown` target; Node 24.16.0,
  TypeScript 7.0.2; Python 3.10.11; JDK 21.0.13 (Gradle 9.9.3); .NET SDK 10.0.404

What changed:

- `TimelineState.skew_ms`: the device's clock minus the host's, in milliseconds, from the clock read that anchors a
  stream. It is the clock as GET_RWC read it (`rwc_ticks / 32.768`) minus the host's clock at the read's midpoint,
  above 0 when the device is ahead.
  - Exact (Shimmer3R): from the read that placed the stream.
  - Estimated (Shimmer3): the same read's offset, kept while the stream settles and set when it is placed.
  - NaN on the host's clock, including when the status says the device's clock was never set.
- C ABI 37: `shimmer_host_core_timeline_values` gives six values, the skew sixth. No new function or Kind.
- Every binding's timeline type carries it: Java `Timeline.skewMs` (Android shares it), C# `Timeline.SkewMs`, Python
  `Timeline.skew_ms`, TypeScript `skewMs`, Swift `skewMs`, Dart `skewMs`. Each binding's version is 37.
- The `timeline` lines of three traces gain the sixth value: `timeline_shimmer3r_exact`,
  `timeline_shimmer3_estimated` and `timeline_host_with_a_missed_wrap`. No other trace changed, and there are still
  378.

## Tests

| Run | Result |
|---|---|
| `cargo test --release --no-fail-fast` | First run: 1,966 passed, 2 failed, both in `tests/abi.rs`, which still expected ABI 36 and five timeline values. With those two expectations moved to 37 and six, `tests/abi.rs` passed, 51 of 51 (every trace replays through the C ABI): 1,968 passed across 116 suites |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| `cargo build --release`, and `--target wasm32-unknown-unknown` | built |
| WebAssembly, `node conformance/run_traces.mjs` | 378 of 378 traces and 9 of 9 Verisense vector files replayed identically (ABI 37) |
| TypeScript, `npm ci`, `npm run typecheck`, `npm run build`, `npm test` | typecheck clean, built; 609 of 609 |
| React Native, `node scripts/generate-core.mjs --check` and `npm test` | the generated core is what the header makes (no new function); 70 of 70 |
| Python 3.10.11, `python -m pytest -q` | 663 passed, 7 skipped (the Capture window tests, which need PySide6) |
| Java, `gradlew --no-daemon test checkJar captureTest` (JDK 21 by `-Dorg.gradle.java.home`) | First run: 516 passed, 1 failed, `theEventChannelAndAudioEventsAreTheHeaderCodes`, which still expected ABI 36. With it moved to 37: 517 passed; checkJar passed; Capture's tests 101 passed |
| Android Capture, JVM: `gradlew :capture:testDebugUnitTest -x cargoNdk -PnativeDir=<the library's folder>` | 137 of 137 (19 classes) |
| C#, `dotnet test` | library 493, Capture 55, Capture UI 7: all passed |

## Not run

- Swift and Dart: no Swift toolchain or Dart SDK on this machine. Their changes (`Timeline.skewMs`, the trace replays'
  six values, the ABI constant, and Dart's `native.dart` constant, by hand as `tool/ffigen.dart` would write it) follow
  the other bindings and have not been compiled.
- The Android AAR and APK: the NDK is not installed here (`-x cargoNdk`). The JVM tests load the desktop library.
- Any unit: the value comes from a clock read the library already makes, and has not been read against a device.
