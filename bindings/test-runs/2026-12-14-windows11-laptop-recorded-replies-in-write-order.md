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

## After merging `main` (2026-12-15)

`main` was merged into this branch twice: at `23b1a965`, bringing in #245, #246 and #252 to #256, then at
`342958cf`, bringing in #258 and #260. Each time the only conflict was `bindings/TESTED.md`, where both sides had
added results to the same cells. Everything was run again on the merged tree, as above:

| Run | Result |
|---|---|
| `cargo test --release` | 2,006 passed in 119 test binaries |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| `cargo build --release`, and `--target wasm32-unknown-unknown` | built |
| WebAssembly, `node conformance/run_traces.mjs` | 404 of 404 traces and 9 of 9 Verisense vector files replayed identically (ABI 40) |
| Python 3.10.11, `python -m pytest -q` in `bindings/python` | 699 passed, none skipped |
| C#, `dotnet test -c Release` in `bindings/csharp` | library 520, Capture 55, Capture UI 7: all passed |
| TypeScript, `npm ci`, `npm run typecheck`, `npm test` | typecheck clean; 640 of 640 |
| React Native, `npm test` in `bindings/typescript/react-native` | 71 of 71 |
| Java, `gradlew test checkJar captureTest` on JDK 21 | 544 passed; checkJar passed; Capture's tests 101 passed |
| Android Capture, JVM, as above | 137 of 137 |
| Dart 3.13.7, `dart test` in `bindings/dart`, the GNU toolchain as above, restored after | 535 passed |

- **Most suites** were run on the merge with `main` at `8085a8dd`. What came after it changes no code those
  suites build or run: #256 adds test-run records and changes two cells of `TESTED.md`. #258 and #260 also change
  the TypeScript Capture example's Web Serial HIL runner and its test.
- **TypeScript** was run again, typecheck and tests, on the merge with `main` at `342958cf`, because `npm test`
  runs that test. Its 640 include #260's new one.
- **The load runs below** were on this branch before the first merge. Nothing `main` brought in touches
  `src/recorded.rs` or the C# tests.

## Under load: DEV-1740's runs again (2026-12-15)

DEV-1740 found this defect under load, in C#'s serial-link stream test (#250): the handshake failed with
DEV-1741's message in 4 of 146 test runs, and in 1 of 240 after that test's own fix. Its loads were run
again on the same laptop (32 logical cores), on this commit:

- **The C# tests** carried #250's fixed test, and, as scratch copies deleted afterwards, #250's copy of the
  test as on `main` (a fixed 1 s wait), its probe (the same test, timestamping each send and read), and its
  forced copies.
- **Two cores in turn:** each `dotnet test` process loaded either `main`'s core (`430af68b`) or this
  change's, alternately (`SHIMMER_HOST_CORE_LIBRARY`), so both met the same load. The C# order test failed
  on `main`'s core and passed on this change's, which shows each process loaded the core it was given.
- **The loads,** as in #250: every process, and the CPU-bound processes that load the machine, pinned to
  two logical cores.

### Forced

A scratch stream held the first `0x25` on the recorded sensor's thread until the host had sent
GET_SHIMMER_VERSION again, as a stall of over 2 s does:

| Core | Result |
|---|---|
| `main`'s | failed 3 of 3: `expected response 0x65 to GET_DAUGHTER_CARD_ID, got 0x25` |
| this change's | passed 3 of 3 |

### Loaded

| Load | `main`'s core | This change's core |
|---|---|---|
| Heavier: the fixed test, `main`'s copy and the probe; 16 processes at a time, 4 CPU-bound, logical cores 2 and 3 (mask `0xC`); 320 processes, 41 min | 480 test runs, 25 failed: **12 with DEV-1741's message** | 480 test runs, 18 failed: **none with DEV-1741's message** |
| The same load, `main`'s copy and the probe only, each core's probe writing to its own folder; 160 processes, 21 min | 160 test runs, 9 failed: **5 with DEV-1741's message** | 160 test runs, 5 failed: **none** |
| As in DEV-1739's run: the `SessionTests` class (42 tests, without the new order test); 8 at a time, 2 CPU-bound, logical cores 0 and 1 (mask `3`); 64 processes, 31 min | 1,344 test runs, 2 failed | 1,344 test runs, 5 failed |
| The same load, this change's core alone, the class's 43 tests; 32 processes, 14 min | | 1,376 test runs, 6 failed |

DEV-1741's message came 17 times on `main`'s core: 11 in `main`'s copy, 4 in the probe, 2 in the fixed test.
It did not come on this change's core in 3,360 test runs.

### The other failures

None of them is DEV-1741's: each is a time limit that a held-up thread runs out. Both cores had them:

| Failure | `main`'s core | This change's core |
|---|---|---|
| `main`'s 1 s copies: `N samples in 1 s`, the fixed wait #250 removes | 8 | 22 |
| `no ACK to … within 2000 ms`: the library's 2 s command timeout, as #250 found | 7 | 5 |
| `not done within 15000 ms`: the tests' own bound | 3 | 3 |
| `expected response 0x99 to GET_CALIB_DUMP@0, got 0xA6` (below) | 1 | 2 |
| A STOP's ACK not within the test's fixed 60 ms (below) | | 1 |
| A module update's cancel: `the link was dropped for the Bluetooth module's update` (below) | | 1 |

- **`main`'s 1 s copies** (#250's copy, and the forced copies, which are the same test when not forced)
  failed about as often on both cores in the runs where the cores took turns: 21 and 25 times in 336 runs.
  - **What differed is how they failed.** On `main`'s core, 11 of the 21 were DEV-1741's message, which ends
    the run in the handshake, before the count. On this change's core those runs get through the
    handshake.
  - **Why those runs then fail the count:** the stalls come in bursts (twice, two processes stalled in the
    same second), so a run that outlasted one in the handshake is likely to meet one in the stream's first
    second too.
  - **The probe** records its count in the second and then waits on. It counted 20 or fewer in 6 of 80 runs
    on this change's core, and 4 of 78 on `main`'s.
  - **Its 10 timelines with a low count show the same on both cores:**
    - In 8 of them the recorded sensor's own thread sent nothing for 0.6 to 2 s, then sent the overdue
      chunks together, in order.
    - In the other two, both on this change's core, the recorded sensor had sent every chunk in order. The
      link's read loop was held instead: for 0.3 s at the end of the second in one, and with the recorded
      sensor's thread in the other. The read loop runs none of the code this change touches.
    - Nothing was written during the stream in any of them.
- **`0xA6` while GET_CALIB_DUMP waits** is not a reply out of order.
  - The handshake gave up on GET_PRESSURE_CALIBRATION_COEFFICIENTS at its 2 s timeout and carried on, as it
    does for firmware that never answers it (DEV-1614).
  - The reply came later, while GET_CALIB_DUMP waited.
  - The protocol drops a late reply only to a command it sent again (GET_SHIMMER_VERSION), not to one it
    gave up on.
  - Not changed here: DEV-1747.
- **The STOP's ACK** (`TheRecordedSensorSendsAStreamInWholePacketsSoAStopAfterAllOfItIsAcknowledged`): its
  20 packets had all arrived, but the STOP's ACK had not, 60 ms after the write. A STOP's cancel clears what
  waits and hands its ACK over at once, as it did before this change, so this is the test's fixed wait.
- **The module update's cancel**
  (`WhileItRunsEveryOtherCommandIsRefusedAndACancelBeforeVerifyKeepsTheFirmware`): the module didn't take the
  update's ABORT within its 500 ms grace. So the update dropped the link, and the battery read after it
  failed. The update channel's actions don't pass through the order of replies.

## Not run

- **Swift:** the binding and its Capture app need a Mac. Its recorded sensor already carries out the
  actions `recorded_sent` returns, so it takes the change without an edit, unchecked.
- **Flutter:** not installed on this laptop. Capture's recorded sensor is the Dart binding's, run above.
- **The Android emulator and a phone:** the AAR's instrumented tests. The app's JVM tests ran. No AAR was
  built: no NDK on this laptop.
- **A unit:** nothing here touches a link.
