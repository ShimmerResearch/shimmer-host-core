# The NeuroLynQ Span in the Java, Python and C# bindings: the staged traces and the typed events, and every Windows binding again

- **When:** 2026-12-10
- **Commit:** this change, on the C ABI 40 Span (`184d73d`), which is on C ABI 39 (`main` at `f398e41`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (the GNU host) and the `wasm32-unknown-unknown` target; Node 24.16.0, TypeScript
  7.0.2; Python 3.10.11; JDK 21.0.13 (Gradle); .NET SDK 10.0.404; javac 21 against the Android SDK's API 35
  `android.jar`

What changed:

- **Java, Python and C# carry the Span** as `SpanProtocol`: the sixteen calls, the version, settings, state and
  deadline, and the seven events, typed. Each replays the eight traces in `conformance/staged-traces/`, and checks
  the typed events by name and the Span's codes against the header (`SpanProtocolTest`, `tests/test_span.py`,
  `SpanTests`).
- **Android's device test** (`AndroidTraceReplayTest`) reads `staged-traces/` from its assets as well as `traces/`,
  through the Java binding's replay.
- **The header** says three things more exactly (comments only): a request after `span_link_lost` produces nothing;
  `span_version` stays -1 until a Span, not another device, answers READ VER; `span_event_bytes` is NULL for a frame
  with no payload. The conformance README states two edge cases of the Span trace format.
- No trace changed: 394 traces and 8 staged traces. The staged traces stay staged, as Swift and Dart do not carry the
  Span yet.

## Tests

| Run | Result |
|---|---|
| `cargo build --release`, and `--target wasm32-unknown-unknown` | built |
| `cargo test --release --test neurolynq_span --test abi` | 32 and 53 passed |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| WebAssembly, `node conformance/run_traces.mjs` | 394 of 394 traces and 8 of 8 staged traces replayed identically (ABI 40) |
| Java, `gradlew --no-daemon cleanTest cleanCaptureTest test checkJar captureTest` (JDK 21 by `-Dorg.gradle.java.home`) | 547 passed (533 before: the 8 staged traces in `TraceReplayTest$Staged` and `SpanProtocolTest`'s 6 are new); checkJar passed (the jar's library loads, at ABI 40); Capture's tests 101 passed |
| Python 3.10.11, `python -m pytest -q` | 694 passed (679 before: the 8 staged traces, their count and `tests/test_span.py`'s 6 are new), 7 skipped (the Capture window tests, which need PySide6) |
| C#, `dotnet test` | library 526 (509 before: the 8 staged traces, their count and `SpanTests`' 8 are new), Capture 55, Capture UI 7: all passed |
| TypeScript, `npm run typecheck`, `npm run build`, `npm test` | typecheck clean, built; 640 of 640 |
| React Native, `node scripts/generate-core.mjs --check` and `npm test` | the generated core is what the header makes; 70 of 70 |
| Android, `AndroidTraceReplayTest.java` compiled alone with javac against API 35's `android.jar`, junit 4.13.2 and the Java binding's built classes, `InstrumentationRegistry` stubbed | compiled; not run |

The full `cargo test` was not rerun: the core's only change is comments, and #231's run
(`2026-12-10-windows11-laptop-c-abi-40-span.md`) covers its code. After the runs, two comments in the C# and
TypeScript bindings were reworded to match the header; nothing else changed.

## On a unit

None. The typed tests and the staged traces replay frames captured from a Span (SR9, firmware 2.1.0) and two
ShimmerGQ nodes (SR56) on 18 and 19 Sep 2026; no binding has driven a Span live.

## Not run

- Swift and Dart: they do not carry the Span yet, and there is no Swift toolchain or Dart SDK on this machine.
- The Android AAR on a device or emulator, with the staged traces: there is no NDK or `cargo-ndk` here, which the AAR's
  build needs. Only the changed test was compiled, as above.
- A Span or a node over a link, in any binding.
