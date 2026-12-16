# Two more binding tests that waited on time: made to wait on signals (DEV-1739)

- **When:** 2026-12-14
- **Commit:** this change, on C ABI 40 (`main` at `430af68b`)
- **Where:** a Windows 11 laptop with 32 logical cores, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (GNU), the core built with `cargo build --release` and for `wasm32-unknown-unknown`;
  Node 24.16.0; .NET SDK 10.0.405 (the tests on net8.0)
- **Hardware:** none

DEV-1738 ([run](2026-12-14-windows11-laptop-deterministic-binding-tests.md)) made three binding tests deterministic
and found two more that waited a fixed time for something that happens on another thread or timer. No library
behaviour changed here: two tests changed, with the TypeScript test's fake GATT server and the C# tests' serial
stream, which are test code.

## What each test depended on

### C#: `ASerialPortThatEndsIsALostLinkOnceAndCloseNeverReportsOne` (`SessionTests.cs`)

DEV-1738's run saw it fail once in 8 runs pinned to 2 busy cores: `["the serial port closed"]` expected, `[]` seen.
The test ended the stream, waited a fixed 100 ms, and then read what the lost-link callback had recorded.
`SerialLink` reads on a thread-pool task and reports the loss when a read returns the stream's end. On two busy
cores that task can wait longer than 100 ms to run.

**Fix:** the callback completes a `TaskCompletionSource`, and the test awaits it (15 s at most, the file's
`Within`). The read loop passes on every byte before the end before it reports the loss, so the bytes are checked
after the same wait.

The test's second half checks that a link closed by the host never reports a loss. It waited a fixed 100 ms too.
That wait cannot fail falsely, but under load the read loop might not have read the end within it, and then the
check proved nothing. The test stream now completes `EndReturned` once a read has returned the end. The test awaits
that, and then gives the loop 100 ms to report the loss it must not report. A report that must never come has no
event to await, so this one wait stays, after the event it follows.

### TypeScript: "a reconnect given up on keeps the device leased until it settles" (`moduleUpdate.test.ts`)

The test slept 6.5 s and then cancelled the update. It assumed that by then the update's 4 s first-write timeout
(`FIRST_WRITE_TIMEOUT_MS`) and its 2 s pause before reconnecting (`RECONNECT_DELAY_MS`) were over, so that the
reconnect was waiting at the fake's gate. If the update's steps ran late, the cancel came during the pause. The
update then ended without a reconnect, so the device was not leased, and the test's own `open()` made the fake's
first connect, which waited at the gate the test had not opened. So on `main` this case does not fail: it hangs.
`node --test` sets no timeout, so a CI job would wait out its 20 minutes.

After opening the gate the test also slept 50 ms and then expected the lease to be released.

**Fix:**

- The fake resolves `reconnecting` when its first connect begins, before it waits at its gate. The test awaits it
  and then cancels, so the cancel always finds the reconnect waiting.
- After opening the gate, the test awaits `whenModuleUpdateIdle` instead of 50 ms, and first checks that it has not
  resolved while the reconnect waits.
- The test has a 30 s timeout, so a signal that never comes fails the test instead of hanging the job.

## Tests

### Each failure, forced, before and after

Scratch copies of each test, as on `main` and as fixed, deleted afterwards, forced the failure. Each ran 3 times:

| Test | Forced by | `main`'s | Fixed |
|---|---|---|---|
| C# serial port | the stream's end reaches the read loop 300 ms late | failed 3 of 3: `Expected ["the serial port closed"]`, `Actual: List<string> []`, as in DEV-1738's run | passed 3 of 3 |
| TypeScript reconnect | the fake answers each command 400 ms late, so the reconnect begins after 6.5 s | 3 of 3 timed out at 30 s (`--test-timeout=30000` for the run; without it the test hangs). The update was cancelled before any connect, and the test's `open()` then waited at the fake's gate | passed 3 of 3 |

### Repeated runs under load

Each process and 2 CPU-bound processes were pinned to 2 cores (affinity mask 3), as in DEV-1738's run, where that
reproduced the C# failure and 32 free cores did not.

| Run | Result |
|---|---|
| C#, `SessionTests` (35 tests) with unforced scratch copies of `main`'s test and the fixed one, 32 runs, 8 at a time, 2 CPU-bound processes | the fixed test 32 of 32, both copies 32 of 32. One other test failed once: `TheHandshakeAndAStreamOverASerialLinkAgainstTheRecordedShimmer3R`, "0 samples in 1 s" (below) |
| C#, the fixed test and both copies on their own, 128 runs, 16 at a time, 4 CPU-bound processes | 128 of 128 each |
| TypeScript, 72 runs, 12 at a time, 2 CPU-bound processes: the fixed test; an unforced scratch copy of `main`'s; and both stalled-link tests with DEV-1738's change merged, 24 runs each | 24 of 24 each, the merged file's two tests included |

`main`'s unforced copies passed every loaded run too. The C# load did not reach the window that DEV-1738's run hit
once in 8. The TypeScript test spends most of its time waiting on timers: loaded, it took at most 9.1 s against
8.7 s unloaded, which never delayed the update past `main`'s 6.5 s. The forced runs above show each failure.

### Merged with DEV-1738

This change's test diff applies cleanly on top of DEV-1738's branch. In that merged tree, `SessionTests` passed
35 of 35. The merged `moduleUpdate.test.ts` ran in the load run above.

### Full suites

| Run | Result |
|---|---|
| `cargo build --release`, and `--target wasm32-unknown-unknown` | built |
| TypeScript, `npm ci`, `npm run typecheck`, `npm run build`, `npm run example:build`, `npm test` | typecheck clean, built; 635 of 635 |
| C#, `dotnet test` | library 516, Capture 55, Capture UI 7: all passed; no warning from the changed file |

## Added after: a time limit on every TypeScript test

On `main` the TypeScript test above hangs rather than fails, and nothing in the TypeScript suite bounded a test's
time, so any test that awaits a gate it never opens would hang the job the same way. Both packages' `npm test`, the
binding's and the React Native package's Node tests, now pass `--test-timeout=120000 --test-force-exit`.

The timeout alone is not enough. A scratch test that awaited a promise nobody resolves, with a `setInterval` running
as a fake's timer does, timed out at a 1 s limit, but its file's process stayed alive and the run never ended; it was
stopped by hand. With `--test-force-exit` as well, the same test failed in 1 s and the run ended with exit code 1. At
the real limit it failed after 121 s: "test timed out after 120000ms". The timeout is per test, not per file: three
0.7 s tests in one file passed a 1 s limit.

| Run | Result |
|---|---|
| TypeScript, `npm test` | 635 of 635 in 91 s; the slowest test 12.1 s, the module update's stalled-write reconnect |
| React Native package, `npm test` | 71 of 71 in 57 s; the slowest test 38.2 s, the app's check on the recorded sensor |

Two minutes is three times the slowest test. 60 s would have covered the binding's tests five times over, but not
the React Native package's slowest with room for a slower machine. The scratch tests were in the scratch folder and
are not part of the change.

## Found, not changed here
- **C#, `TheHandshakeAndAStreamOverASerialLinkAgainstTheRecordedShimmer3R`** failed once in the 32 loaded
  `SessionTests` runs: "0 samples in 1 s". It streams for a fixed 1 s and expects more than 20 samples. Not
  investigated. It may be one more fixed wait, but no samples at all in a second is more than a slow scheduler
  would explain without a look.
- **Other fixed waits.** The C# tests still have 25 `Task.Delay` waits and the TypeScript tests 43 `sleep` waits.
  They were not audited here. Many of them stream for a while and then expect a minimum count, as the test above
  does. Load can fail that kind of check only when it delays the stream for the whole wait.
- **The first stalled-link TypeScript test** still reads another test's fake on `main`. DEV-1738 fixes it.

## Not run

- macOS and Linux: CI runs them.
- The other bindings: no other binding's code or tests changed.
- No HIL: no hardware path changed.
