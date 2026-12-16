# Java Shimmer Capture's slow-link test counts one close, however two closes fall (DEV-1750)

- **When:** 2026-12-16
- **Commit:** this change, on C ABI 43 (`main` at `a56e60ea`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC), the core built with `cargo build --release`; Corretto JDK 17.0.21 with the
  Gradle wrapper (9.9.3)
- **Hardware:** none

The scheduled CI run on `main` at `342958cf` (2026-12-15) failed in its macOS job: Java Shimmer Capture's
`SessionTest.aLinkThatOpensAfterItsSessionWasClosedIsClosed`, `expected:<1> but was:<2>`, 1 of `captureTest`'s
101. The night before passed. **One test's fake link changed; no library or app code did.**

## Why it failed

The test disconnects while the link is still opening, lets the link open, and expects the link that opened to be
closed once.

- `Session.close()` tells the protocol the link is lost. That ends the session (`end()`), which closes the link on
  a thread of its own, `Session-close`.
- `Session.open()` then finds the session closed and closes the link itself, on the connecting thread.
- So two threads close the link, and they can do it at the same moment. `Link.close()` says closing again does
  nothing, and the app's own links keep to that.
- The test's fake, `SlowLink`, did not. Its `close()` read `open`, counted, then cleared `open`, with no lock, so
  two closes that overlapped both found it open and both counted.

The fake's `close()` is now `synchronized`: the second close finds the link closed whenever it comes.

## Forced, before and after

A scratch copy of the test, deleted afterwards, with the fake as on `main` and as fixed. In both, the
`Session-close` thread's close waited until the link had opened, then 50 ms, and a close that found the link open
took 200 ms to count, so the two closes overlapped every time.

| Fake | Runs | Result |
|---|---|---|
| As on `main` | 6 | 0 of 6: `expected:<1> but was:<2>`, the two closers `connecting` and `Session-close`, both finding the link open |
| Fixed | 6 | 6 of 6 |

A first forcing without the 50 ms let the two counts land together. `main`'s fake then failed 1 of 3: its counter
is a plain `volatile int`, so two increments at once can count as one. That hid the fault twice. With the lock the
counter is only ever changed by one thread at a time.

## Tests

| Run | Result |
|---|---|
| `gradlew captureTest --tests *SessionTest* --rerun-tasks`, 20 times | 20 of 20 |
| `gradlew captureTest --rerun-tasks` | 101 of 101 |

Not run: the Java binding's own tests (`test`, `checkJar`), which this does not touch, and macOS and Linux, which
are left to CI. Unforced, the failure was not seen here before the fix either: the forced runs are what show it.
