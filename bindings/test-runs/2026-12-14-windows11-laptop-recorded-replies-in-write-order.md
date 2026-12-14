# The recorded sensor answers writes in the order they were made: cargo, WebAssembly and the Windows bindings

- **When:** 2026-12-14
- **Commit:** this change, on C ABI 40 (`main` at `430af68b`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (`x86_64-pc-windows-gnu`), with the `wasm32-unknown-unknown` target; Node 24.16.0;
  Python 3.10.11 with pytest; Temurin JDK 21.0.13 with the Gradle wrapper; .NET SDK 10.0.405; Dart 3.13.7
- **Hardware:** none. This is the recorded sensor alone.

What changed:

- **The defect (DEV-1741).** The recorded sensor times each reply from the write it answers, and every
  binding delivers its sends in due-time order. So a later write's reply could overtake an earlier one's.
  When GET_SHIMMER_VERSION (0x3F) went 2 s unanswered and was sent again, the first 0x25 came straight
  after the second write; GET_FW_VERSION's reply (18 ms) then came before the second 0x25 (31 ms), and that
  0x25 arrived while GET_DAUGHTER_CARD_ID waited: `expected response 0x65 to GET_DAUGHTER_CARD_ID, got 0x25`.
- **The rule.** A write's replies come no earlier than the replies still due for the writes before it.
- **Where it lives: the core, `src/recorded.rs`.** A write's answer (its replies and anything else it
  does) waits while a reply to an earlier write has not been reported sent, and is handed over by the
  `sent` call that delivers the last of them. Its replies keep their recorded times, counted from then: a
  device that takes one command at a time.
  - **Why the core, by event rather than by time:** the core knows each send's due time, but each binding
    schedules from its own clock when it carries the action out. A due-time rule would hold only if every
    binding scheduled at absolute times on the core's clock, a change to all six schedulers. Waiting for
    `sent` holds whatever the host's delays, and needs no binding to know the rule.
  - **What is kept:** the packets of a stream after its START's ACK are not waited for, so a command made
    while streaming is answered among the packets; a STOP (or a close, or a dropped link) cancels what is
    on its way and what waits with it, so the stream still ends after the packet in flight.
- **The C ABI is unchanged at 40.** No new call: `recorded_sent` can now queue actions, and the header
  already said to carry out every action after each call. C#, Java, Dart and Swift already did after
  `recorded_sent`; **Python and TypeScript** (and so React Native, which shares TypeScript's
  `traceSensor.ts`) did not, and now do.
- **No trace changed.** The traces are the recorded sensor's input, not its output.
- **Tests.**
  - `tests/recorded_sensor.rs`: the reproduction, the protocol and the recorded sensor on a simulated clock
    with a host that delivers each send in due-time order and stalls the first 0x25 until the second
    GET_SHIMMER_VERSION is written, in two variants (the stalled reply reported sent before the stall, or
    after it); and five unit tests of the rule, the chunked reply, the stream's exception, the STOP and a
    new link.
  - `tests/abi_recorded.rs`: the same through the C ABI, the held answer handed over by `recorded_sent`.
  - One test in each of C#, Java, Python, TypeScript and Dart: three writes made at once (0x3F, 0x3F, 0x2E)
    are answered `ff250a`, `ff250a`, `ff2f030001000110`, in that order.

## Before the fix

On `main` at `430af68b`, with only the tests added:

- **The reproduction failed in both variants** the way DEV-1741 describes,
  `Err("expected response 0x65 to GET_DAUGHTER_CARD_ID, got 0x25")`, on the same wire in both:

  | ms | |
  |---|---|
  | 300 | host writes `3f` |
  | 331 | the first `0x25` falls due, and stalls |
  | 2300 | host writes `3f` again; the device sends `ff250a` |
  | 2300 | host writes `2e` |
  | 2318 | device sends `ff2f030001000110` |
  | 2318 | host writes `660300` (GET_DAUGHTER_CARD_ID) |
  | 2331 | device sends `ff250a` |

- **Python and C#'s new tests failed** with the replies reversed: `ff2f030001000110ff250aff250a` for
  `ff250aff250aff2f030001000110`.

## Tests

| Run | Result |
|---|---|
| `cargo test --release` | 2,003 passed in 119 test binaries; the 6 new tests of `tests/recorded_sensor.rs` and the new one of `tests/abi_recorded.rs` among them |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| `cargo build --release`, and `--target wasm32-unknown-unknown` | built |
| WebAssembly, `node conformance/run_traces.mjs` | 401 of 401 traces and 9 of 9 Verisense vector files replayed identically (ABI 40) |
| Python 3.10.11, `python -m pytest -q` in `bindings/python` | 696 passed, none skipped; the Capture window tests among them |
| C#, `dotnet test -c Release` in `bindings/csharp` | library 517, Capture 55, Capture UI 7: all passed |
| TypeScript, `npm ci`, `npm run typecheck`, `npm test` | typecheck clean; 636 of 636 |
| React Native, `npm test` in `bindings/typescript/react-native` (the package has no lockfile for `npm ci`) | 71 of 71 |
| Java, `gradlew test checkJar captureTest` on JDK 21 | 541 passed; checkJar passed; Capture's tests 101 passed |
| Android Capture, JVM: `gradlew :capture:testDebugUnitTest -PnativeDir=../../../target/release -x :cargoNdk`, with `ANDROID_HOME` set | 137 of 137, the check against the recorded sensor on the JVM among them |
| Dart 3.13.7, `dart test` in `bindings/dart`, its build hook and `rust-toolchain.toml` pointed at the GNU toolchain for the run | 532 passed |

The laptop has no MSVC linker or Windows SDK, so the core is built with the GNU toolchain throughout. Dart's
build hook builds the core for `x86_64-pc-windows-msvc`, and its first run failed at the link before any test
ran; for the run above the hook and `rust-toolchain.toml` were switched to `x86_64-pc-windows-gnu`, and both were
restored after it.

## Not run

- **Swift:** the binding and its Capture app need a Mac. Its recorded sensor already carries out the
  actions `recorded_sent` returns, so it takes the change without an edit, unchecked.
- **Flutter:** not installed on this laptop. Capture's recorded sensor is the Dart binding's, run above.
- **The Android emulator and a phone:** the AAR's instrumented tests. The app's JVM tests ran. No AAR was
  built: no NDK on this laptop.
- **A unit:** nothing here touches a link.
