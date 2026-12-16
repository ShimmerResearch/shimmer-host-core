# Three binding tests that failed on timing, not code: made deterministic (DEV-1738)

- **When:** 2026-12-14
- **Commit:** this change, on C ABI 40 (`main` at `430af68b`)
- **Where:** a Windows 11 laptop with 32 logical cores, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (GNU), the core built with `cargo build --release` and for `wasm32-unknown-unknown`;
  Node 24.16.0; .NET SDK 10.0.405 (the tests on net8.0)
- **Hardware:** none

CI run 49268832437 failed three jobs at a commit that changed only docs and test-run records, each on a different
test, while the same code passed on the commits before and after it. Each test leaned on timing. No library
behaviour changed here: two tests and one test fake changed, and the C# session gained an internal clock for its
module update that only a test sets.

## What each test depended on

### TypeScript: "a link that stalls on large writes" (`moduleUpdate.test.ts`)

CI got `[]` where the test expected `['the device disconnected']`. The test's fake GATT server read `connected`
from a module-level variable that every new fake overwrote. The suite's two stalled-link tests run side by side
(`concurrency: true`), so the first test's channel read the second test's fake. When the second test's 4 s stall
ran out first and its fake disconnected, the first test's channel saw "not connected", skipped the disconnect, and
its own fake's link was never lost: no `onEnded`. Which stall ran out first came down to a few milliseconds
between two timers. The 2026-12-02 failure under the full suite's load
([run](2026-12-02-windows11-laptop-host-core-names.md)) was this test, failing the same way.

**Fix:** each fake's server reads its own `connected`. The binding was right: on a real device each channel has a
GATT server of its own.

### C#: `ALinkThatDropsMidStreamEndsTheSessionAndWhatWasAwaitedFails` (failed on Ubuntu)

CI got `null` where the test expected "out of range". The session's `End` fails what is awaited and then raises
`Ended`, both on the recorded sensor's thread. The awaited failure's continuation runs on the thread pool, so it
can reach the test's assertion before that thread has raised `Ended`.

**Fix:** the test awaits `Ended` (a `TaskCompletionSource`) instead of reading a field at once.

### C#: `WhileItRunsEveryOtherCommandIsRefusedAndACancelBeforeVerifyKeepsTheFirmware` (failed on Windows)

CI got "the link was dropped for the Bluetooth module's update" from the battery read after the cancel. After a
cancel, the update gives the write under way, and then ABORT, 500 ms of the monotonic clock to settle
(`ABORT_GRACE_MS`). If it has not, the update takes the link to have stalled and drops it, which ends the
session. The recorded module takes a write in 5 ms. But if the process stalls for half a second after the cancel,
which a busy CI runner can do, the deadline and the write's completion fall due together, and the deadline can be
fed first. The test also cancelled after a fixed `Task.Delay(100)`. A test thread that ran late could let the
transfer reach VERIFY first, after which the update runs to its end and is not cancelled.

**Fix:**

- `ShimmerSession.UpdateClock` (internal, `Library.MonotonicMs` unless set) is the clock the update keeps its
  timeouts by. The test stops it, so that no timeout of the update's own falls due and the cancel ends as its
  events say.
- A test link (`HeldUpdateLink`) holds the image's first data write. The test cancels once that write is held, so
  the cancel always lands mid-image, before VERIFY.
- The test now also checks the commands written: PREPARE, DOWNLOAD, ABORT, and no VERIFY.

## Tests

### Each failure, forced, before and after

Scratch copies of the tests, deleted afterwards, forced each failure. Each ran 3 times against the original test
and 3 times against the fixed one:

| Test | Forced by | Original | Fixed |
|---|---|---|---|
| TypeScript stall | the first test's update started 50 ms after the second's | failed 3 of 3, `+ []` as in CI | passed 3 of 3 |
| C# link drop | a 300 ms `Ended` handler subscribed ahead of the test's | failed 3 of 3, `Actual: null` as in CI | passed 3 of 3 |
| C# cancel | update writes at 2 ms a byte, so a 512-byte write takes about 1 s | failed 3 of 3, "the link was dropped for the Bluetooth module's update" as in CI | passed 3 of 3 |
| C# cancel | the test thread 2 s late to cancel and 1 s more to release the write | – | passed 3 of 3 |

### Repeated runs under load

| Run | Result |
|---|---|
| TypeScript, the two stalled-link tests, 64 runs, 16 at a time, with 24 CPU-bound processes beside them | fixed: 64 of 64 passed. `main`'s test under the same load: **failed 4 of 64**, each with `+ []` |
| C#, the two session tests, 48 runs, 12 at a time, with 24 CPU-bound processes beside them | 48 of 48 passed for each. Unforced copies of the original tests ran in the same processes and passed 48 of 48: on this many cores the load did not reach CI's window |
| C#, `SessionTests` (37 tests), 8 runs at once, every process and 2 CPU-bound processes pinned to 2 cores | the two tests 8 of 8 each. One other test failed once: `ASerialPortThatEndsIsALostLinkOnceAndCloseNeverReportsOne` (below) |

### Full suites

| Run | Result |
|---|---|
| `cargo build --release`, and `--target wasm32-unknown-unknown` | built |
| TypeScript, `npm ci`, `npm run typecheck`, `npm run build`, `npm run example:build`, `npm test` | typecheck clean, built; 635 of 635 |
| C#, `dotnet test` | library 516, Capture 55, Capture UI 7: all passed; the library's net8.0 and netstandard2.0 builds clean |

## Found, not changed here

- **`ASerialPortThatEndsIsALostLinkOnceAndCloseNeverReportsOne`** (C#) failed once in the 8 pinned runs: it
  expected `["the serial port closed"]` and saw nothing yet. It is another test that reads a callback's effect
  without awaiting it.
- **The C# session raises `Ended` after failing what is awaited**, on the link's thread, so a caller awaiting a step
  can see the failure before `Ended`. In TypeScript, `onEnded` runs before any awaiting code does. bindings/HOST.md
  promises neither order, so neither binding is wrong.
- **The 500 ms grace after a cancel runs on the wall clock in every binding.** Under a process stall a cancel can
  end in a dropped link instead of ABORT. The update still ends cancelled and the module keeps its firmware, so
  this is the library's rule working as written, not a defect. Python's equivalent test
  (`test_while_it_runs_every_other_call_is_refused_and_a_cancel_stops_it`) already waits for DOWNLOAD before it
  cancels, so only that grace could reach it.
- **The second stalled-link TypeScript test** ("a reconnect given up on keeps the device leased") still sleeps
  6.5 s on the update's 4 s stall plus its 2 s pause. Under heavy load the reconnect may not have begun by then.
  It passed in every run here.

## Not run

- macOS and Linux: CI runs them.
- The other bindings: no other binding's code or tests changed.
- No HIL: no hardware path changed.
