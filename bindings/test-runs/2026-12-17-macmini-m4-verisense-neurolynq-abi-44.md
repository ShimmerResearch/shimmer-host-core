# Every binding's Verisense and NeuroLynQ tests at C ABI 44, on a Mac

- **When:** 2026-12-17
- **Commit:** `56a4e1d73579b53b14bfb130021e892983f158ec`
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** the library 0.1.0 (ABI 44); Rust 1.99.0; Node v26.13.0; Python 3.13.14; OpenJDK 17; .NET SDK 10.0.403 (net8.0); Swift 6.3.3 (Xcode 26.6); Dart 3.13.7
- **Units:** none

Each binding's whole suite was run, and its Verisense and NeuroLynQ tests counted from the test
names in its results. A count by name is the least the suite ran: a test whose name says neither
is left out, such as a trace replay that names only its trace.

| What | Result |
|---|---|
| The core: `cargo test --release --test verisense --test neurolynq` | passed: `verisense` 566, `neurolynq` 263 |
| WebAssembly: `node conformance/run_traces.mjs`, after `cargo build --release --target wasm32-unknown-unknown` | 412 of 412 traces (30 Verisense and 8 NeuroLynQ among them), 16 of 16 staged traces, 9 of 9 Verisense vector files |
| Python: `python -m pytest tests -v` in `bindings/python` | passed, 713: 62 name Verisense, 14 the Span or NeuroLynQ |
| Java: `./gradlew test` in `bindings/java` | passed, 558: 62 name Verisense, 14 the Span or NeuroLynQ |
| C#: `dotnet test tests/ShimmerResearch.HostCore.Tests` in `bindings/csharp` | passed, 536: 38 name Verisense, 16 the Span or NeuroLynQ |
| TypeScript: `npm test` in `bindings/typescript` | passed, 752: 50 name Verisense, 29 the Span or NeuroLynQ |
| Swift: `swift test` in `bindings/swift` | passed, 93 tests in 18 suites, among them `VerisenseTests`, `VerisenseSessionTests`, `VerisenseUtilitiesTests`, `VerisenseCalibrationTests`, `VerisenseFactoryTestReportTests`, `VerisenseDfuTests` and `SpanTests` |
| Dart: `dart test` in `bindings/dart` | passed, 551 |
| Dart: `dart test test/span_test.dart test/verisense_vectors_test.dart` | passed, 18 |

**Not run:** React Native's test mode on the iOS Simulator (its 547 of 547 at C ABI 44 on
2026-12-16 hold the Verisense files and traces, but that run did not count them apart:
[2026-12-16-macmini-m4-abi-44-no-hardware.md](2026-12-16-macmini-m4-abi-44-no-hardware.md));
Android, with no emulator on this Mac (the disk is short of space).

## Findings

Nothing failed.

## Notes

- **Why:** the restructure by product family (C ABI 44) moved the Verisense and NeuroLynQ code.
  Every suite passed on this Mac at C ABI 44 on 2026-12-16, but that run counted only totals, so
  the Verisense and NeuroLynQ tables kept their macOS cells at C ABI 21 to 29, several of them
  "written on Windows, not yet run".
- **Java needs `JAVA_HOME`** set to OpenJDK 17 on this Mac: with none, Gradle stops at "Unable to
  locate a Java Runtime".
- **Dart's whole-suite log** did not list `span_test.dart` or `verisense_vectors_test.dart` by
  name, though its count matches the 551 of 2026-12-16; the two files were run on their own to
  show them.
