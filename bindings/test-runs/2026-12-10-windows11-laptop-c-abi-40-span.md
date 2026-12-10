# The NeuroLynQ Span on C ABI 40: cargo, the staged traces through the C ABI and WebAssembly, TypeScript, and every Windows binding's version

- **When:** 2026-12-10
- **Commit:** this change, on C ABI 39 (`main` at `f398e41`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (the GNU host) and the `wasm32-unknown-unknown` target; Node 24.16.0, TypeScript
  7.0.2; Python 3.10.11; JDK 21.0.13 (Gradle); .NET SDK 10.0.404

What changed:

- **The NeuroLynQ Span (C ABI 40).** `src/neurolynq/radio.rs` reads and builds the Span's `$` frames for component
  RADIO_802154, the node commands and the nodes' replies. `src/neurolynq/span.rs` is `SpanProtocol`, and
  `shimmer_host_core_span_*` (28 functions) carries it through the C ABI, with seven events (43 to 49).
- **Eight Span traces in `conformance/staged-traces/`,** a new folder for traces of calls the C ABI carries that not
  every binding has yet. `tests/abi.rs`, `conformance/run_traces.mjs` and the TypeScript binding replay them; the
  other bindings do not yet. No trace in `traces/` changed: 394 traces.
- **The TypeScript binding** has the Span (`LogAndStream.span()`), and React Native's generated core has `Kind::Span`
  and 28 more functions (560).
- Each binding's version is 40. Java, Python, C#, Swift and Dart do not carry the Span yet.

## Tests

| Run | Result |
|---|---|
| `cargo test --release --no-fail-fast` | 2,026 passed across 119 suites, among them the 32 of `tests/neurolynq_span.rs` (the eight staged traces checked against their files) and `tests/abi.rs`'s replay of the staged traces through the C ABI |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| `cargo build --release`, and `--target wasm32-unknown-unknown` | built |
| `cargo test --release --test neurolynq_span --test abi`, `--lib neurolynq` | 32, 53 and 3 passed (after the last change, below) |
| WebAssembly, `node conformance/run_traces.mjs` | 394 of 394 traces, 8 of 8 staged traces and 9 of 9 Verisense vector files replayed identically (ABI 40) |
| TypeScript, `npm run typecheck`, `npm run build`, `npm test` | typecheck clean, built; 640 of 640, the 8 staged traces and `test/span.test.ts`'s 6 among them |
| React Native, `node scripts/generate-core.mjs --check` and `npm test` | the generated core is what the header makes (28 new functions, 560); 70 of 70 |
| Python 3.10.11, `python -m pytest -q` | 679 passed, 7 skipped (the Capture window tests, which need PySide6) |
| Java, `gradlew --no-daemon test checkJar captureTest` (JDK 21 by `-Dorg.gradle.java.home`) | 533 passed; checkJar passed (the jar's library loads, at ABI 40); Capture's tests 101 passed |
| C#, `dotnet test` | library 509, Capture 55, Capture UI 7: all passed |

The full `cargo test` was run before the last change, one `if` in `span.rs` restructured with no change in
behaviour. After it, clippy, the two builds, the three Span test targets in the table and the WebAssembly replay were
run again, and every binding's run above was made against the library built from it.

In a debug build (`cargo test` without `--release`) three tests fail the same way on `main` without this change, as
the C ABI 39 run recorded (`2026-12-08-windows11-laptop-c-abi-39.md`); release builds pass them. Not rerun in debug
for this change.

## A later change: a refused call keeps the order

A call with an argument not taken, made while another call was under way, ended NOT_SENT at once,
before the result of the call under way: the results came out of the order made, which the header
promises. It now waits its turn and ends NOT_SENT then, sending nothing (and NOT_SENT, not
UNFINISHED, if the link goes first). `span_node_commands` gained the case. After it:
`cargo test --release --test neurolynq_span --test abi` 33 and 53 passed; `--lib neurolynq` 3;
clippy `-D warnings` clean; the release and `wasm32-unknown-unknown` builds built; WebAssembly 394 of
394 traces and 8 of 8 staged traces replayed identically.

## On a unit

None. The Span's tests replay frames captured from a Span (SR9, firmware 2.1.0) and two ShimmerGQ nodes (SR56) on
18 and 19 Sep 2026, byte for byte; the library has not driven a Span live.

## Not run

- Swift and Dart: no Swift toolchain or Dart SDK on this machine. Their only change is the ABI constant (Dart's
  `native.dart` by hand), which has not been compiled.
- The Android AAR and Android Capture: they carry no change but the Java binding's version, which the Java run covers.
- A Span or a node over a link, in any binding.
