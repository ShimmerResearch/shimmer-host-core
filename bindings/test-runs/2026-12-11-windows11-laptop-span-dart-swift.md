# The NeuroLynQ Span in the Dart and Swift bindings, and the Span's traces out of staging

- **When:** 2026-12-11
- **Commit:** this change, on `f53b709b` (the Dart and Swift Span), which is on `bfd5f5fb`; `main` at `f398e413`
  (C ABI 39)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200, with no Visual Studio, no Windows SDK and no Swift
  toolchain
- **Toolchains:** Rust 1.99.0 (the GNU host) and the `wasm32-unknown-unknown` target; Node 24.16.0, TypeScript
  7.0.2; Python 3.10.11; JDK 21.0.13 (Gradle); .NET SDK 10.0.404; Dart 3.13.7

What changed:

- **Dart and Swift carry the Span** as `SpanProtocol`, as Java, Python and C# do: the sixteen calls, the version,
  settings, state and deadline, and the seven events with typed getters (`spanSettings`, `spectrum`, `frame`,
  `nodeData`, `nodeStatus`, `span`). A value that does not fit its field throws, as a refused call does. Each has
  Span tests (`test/span_test.dart`, `Tests/ShimmerHostCoreTests/SpanTests.swift`) with the frames the other
  bindings' Span tests use: the typed events by name, a call the nodes do not take, the Span's codes against the
  header, and each of the header's `shimmer_host_core_span_*` functions called by the binding.
- **The eight Span traces moved from `conformance/staged-traces/` to `conformance/traces/`,** byte for byte, now
  that every binding carries the Span; `conformance/README.md` says staged traces move once every binding carries
  their calls. `tests/neurolynq_span.rs` writes them there. The C ABI's replay, the WebAssembly's and every
  binding's replay them with the other traces, through the replay that already took their header; the separate
  staged-trace tests and their counts are gone, and each binding's count of traces checks for eight `span_` ones.
  Android's device test reads `traces/` only. A NeuroLynQ node's sixteen traces stay staged, in
  `staged-traces/node/`: only TypeScript carries the node.
- No trace's content changed: 402 traces (394 and the Span's 8) and 16 staged traces (the node's).

## Tests

| Run | Result |
|---|---|
| `cargo test --release --test neurolynq_span --test abi --lib` (GNU host) | 33, 54 and 48 passed; the Span tests check their traces at the new path |
| `cargo test --release --no-fail-fast` | 2,260 passed in 128 binaries (2,261 before, less the C ABI's staged-trace test) |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| `rustfmt --edition 2021 --check` on the three Rust test files changed | clean |
| `cargo build --release`, and `--target wasm32-unknown-unknown` | built |
| WebAssembly, `node conformance/run_traces.mjs` | 402 of 402 traces, 16 of 16 staged traces, 9 of 9 Verisense vector files (ABI 41) |
| TypeScript, `npm run typecheck`, `npm run build`, `npm test` | typecheck clean, built; 717 of 717 (718 before: the staged-trace count test is gone). A first `npm test` failed one test, `moduleUpdate.test.ts`'s "a link that stalls on large writes ... the session is over", whose session-ended list was still empty when checked; it runs concurrently with its neighbours, and neither it nor the module update changed here. It passed on the next run |
| Python 3.10.11, `python -m pytest -q` | 693 passed (694 before, less the staged-trace count test), 7 skipped (the Capture window tests, which need PySide6) |
| Java, `gradlew --no-daemon cleanTest cleanCaptureTest test checkJar captureTest` (JDK 21 by `-Dorg.gradle.java.home`) | 547 passed, the 8 Span traces in `TraceReplayTest` (they were `TraceReplayTest$Staged`'s); checkJar passed (the jar's library loads, at ABI 41); Capture's tests 101 passed |
| C#, `dotnet test` | library 525 (526 before, less the staged-trace count test), Capture 55, Capture UI 7: all passed |
| Dart 3.13.7, `dart test` against a GNU build of the core (the build hook pointed at the GNU target for the run, then restored) | 540 of 540: 524 before the Span, 17 Span tests and traces with it (541), then the staged-trace count test gone |
| Dart, `dart analyze --fatal-infos` | no issues |
| Dart, `dart format --set-exit-if-changed lib test` | the files this change touches are formatted; 16 files it does not touch, unchanged from `main`, are not, by Dart 3.13.7's formatter, with LF line endings as with this checkout's CRLF. CI does not run `dart format` |

## Not run

- **Swift:** `Span.swift`, its events and its tests were written without a Swift toolchain, so they have not been
  compiled. They mirror `Dock.swift` and the Dart binding's Span, and the tests' expected bytes, messages and codes
  are the Dart test's, which passes. A Mac's `swift test` is owed.
- **Android:** `AndroidTraceReplayTest` now names one folder instead of two; not compiled again, nor run on a device
  (no NDK here for the AAR).
- **React Native:** nothing it generates changed, and its package tests read no Span trace. Its example app's test
  mode bundles every trace in `traces/` (`scripts/bundle-conformance.mjs`) and replays each through the TypeScript
  binding's shared replay, which takes the Span header, over the native module's generated core, which has the 28
  `span_*` functions; so on a device it now replays the Span's too. Not run: no simulator or device here.
- A Span or a node over a link: the core is unchanged since the runs on units recorded on 2026-12-10 and 2026-12-11.
