# Shimmer Capture's second parity pass: reviewed, three defects fixed, merged

**When:** 2026-12-03. **Commit:** `main` at `7880520` (C ABI 36, unchanged), each app's branch run
before its merge. **Machine:** a Windows 11 laptop. **Hardware:** none; the recorded sensor only.

## What changed

The React Native, Python, C#, Java and Android apps gained what the TypeScript app had: reconnecting
automatically after a dropped link, Read from device, and the configuration image saved to and
loaded from a file. Each has its own run record of 2026-12-02. Before the merge every changed line
was read, and three defects were found, each shown by a test that failed on the code as it was:

- **C#:** a try given up on did not end its pending BLE connect. The link goes on trying for longer
  than a try is allowed, so it ran on beside the next try. Each try now has a cancellation, which
  the link's open honours.
- **Python:** a Classic link closed while its port was still opening raised when closed again, and
  left the port open. And a try given up on while its link was opening went on connecting and held
  the app's one connect at a time, so the next tries queued behind it: giving up now cancels the
  connect, and the BLE link disconnects a connect cancelled before it settled.
- **Java:** a link that opened after its session was closed (Disconnect, or a try given up on, while
  the port opened) was left open until the app exited. The session now closes it and fails the
  connect.

Nothing was found to fix in the React Native app, nor in the Android app's own code.

## Toolchains

.NET 8; Python 3.10 with PySide6; JDK 11 for Java, JDK 21 for Android; Node 24. The core as built
from `main` at `0586887`, for Windows and for WebAssembly.

## Results

| Suite | Command | Result |
|---|---|---|
| C# | `dotnet test` on the binding's tests, Capture's and its UI's | 493; Capture 55 (1 new); UI 7 |
| Python | `pytest`; `python examples/capture --self-test` | 670 (3 new); the self-test passed |
| Java Shimmer Capture | `gradlew captureTest --rerun` | 101 (1 new) |
| Android Shimmer Capture | `gradlew :capture:testDebugUnitTest --rerun :capture:assembleDebug`, before the Java fix, which does not touch it | 137; the debug APK built |
| React Native | `npm test`; the example's `npm run conformance` and `npm run typecheck` | 70 of 70; both clean |

## Not run

- **Any of it on hardware.** No app but the TypeScript one has reconnected a real unit, read its
  configuration again, or written a loaded image to one. The React Native and Android screens have
  not been seen on a phone.
- **A BLE connect cancelled on a real radio.** The C# and Python fixes end a pending connect by
  cancelling it; the tests use a link that stands in for one.
- The core, the TypeScript package and the page: nothing of theirs changed.

## Known, not fixed

Recorded on each pull request:

- A second drop before the stream is started again leaves the stream and the recording off, in
  every app.
- A read-back verdict, or the marks of a Read from device, stay on show after a later write of
  something else (React Native, Java, Android).
- Android: the flag for a module update is never cleared, a failed Read from device discards the
  edit, and a try can replace the connected device after its reconnect ended.
- C# and Android send two commands to restart a stream with its SD log, their sessions having no
  single call for it.
