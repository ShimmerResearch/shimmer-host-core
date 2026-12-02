# TypeScript: the reconnect's timer driver in the package, under unit tests

**When:** 2026-12-02. **Commit:** the `DEV-1542_ts_start_auto_reconnect` branch on `main` at
`1ffd698` (C ABI 36, unchanged). **Machine:** a Windows 11 laptop. **Hardware:** none; the recorded
sensor only.

## What changed

Shimmer Capture's page ran the library's `Reconnector` over timers with a function of its own
(`driveReconnect`), which no test reached except through the page. It is now the package's
`startAutoReconnect(lib, options)` (`src/autoReconnect.ts`), with the same options and result, and
a clock a test can give it. The page calls it; its reconnect flow (each try the page's own connect,
what was running put back by `planStreamResume`) is unchanged.

`test/autoReconnect.test.ts`, on a test's clock: the default policy's waits (1 s, then 2, 4, 8 and
15 s apart) until a try connects; a try that overruns, abandoned and reported as timed out; one that
connects after it was given up on, handed back to be closed; cancel during a try and before the
first; and a policy with a limit giving up with the last error (a try that throws at once included).

## Toolchains

Node 24; Chrome, headless. The core's WebAssembly as built from `main` at `1ffd698`.

## Results

| Suite | Command | Result |
|---|---|---|
| TypeScript | `npm run typecheck`, `npm run build`, `npm test` | typecheck clean; 609 of 609 (6 new) |
| Shimmer Capture (Rust), the page | `node examples/capture/serve.mjs`, headless Chrome, `node examples/capture/verify.mjs 9333` | 49 of 49, its four reconnect checks among them |

## Not run

- The core and the other bindings: nothing of theirs changed.
- A real link dropped and reconnected. The page's flow is the one run on units before; only where
  its timer driver lives changed.
