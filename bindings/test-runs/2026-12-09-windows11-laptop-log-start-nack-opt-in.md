# The handshake's opt-in to the refused-log-start NACK: recorded traces, cargo, Node and every Windows binding

- **When:** 2026-12-09
- **Commit:** this change, on C ABI 39 (`main` at `221445c8`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Hardware:** none. No released firmware has the feature, so on a unit only the refusal below could be seen.

What changed:

- **The handshake asks for the log-start NACK.** Straight after SET_CRC it sends SET_FEATURE with
  FEATURE_LOG_START_NACK and 1 (`b70401`), to firmware with SET_FEATURE (a Shimmer3 from LogAndStream v1.00.017, a
  Shimmer3R from v1.00.052). Firmware with the feature then NACKs a START_LOGGING_ONLY or START_SDBT it cannot carry
  out, and starts nothing.
- **What the device answers:**
  - an ACK: the link is opted in, and a COMMAND_RESULT says so;
  - a NACK: firmware without the feature, as every release so far. A COMMAND_RESULT says "not supported by this
    firmware". It is complete, because it is the firmware's answer and not a failure, so an app shows it as
    information and not as a warning;
  - nothing: a DISCARDED after one command timeout, and the handshake goes on.
- **The C ABI is unchanged at 39.** No binding has a new call.
- **Every handshake trace has three more lines** (the write, the NACK received, the COMMAND_RESULT). 215 traces
  changed and five are new (`log_start_nack_*`): 392 traces.
- **Shimmer Capture (Flutter and Swift):** the recorded sensor's traces copied again from `conformance/traces`.
- **Four binding tests** counted the SET_FEATURE writes or the COMMAND_RESULTs of a session and now allow for the
  handshake's own: Python's `test_capture.py` and `test_session.py`, Java's `LogAndStreamSessionTest`, and C#
  Capture's `CaptureTests`. No binding or app code changed.

## Tests

| Run | Result |
|---|---|
| `cargo test --release` | 1,986 passed across 118 suites, the seven of `tests/log_start_nack.rs` among them |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| `cargo build --release`, and `--target wasm32-unknown-unknown` | built |
| WebAssembly, `node conformance/run_traces.mjs` | 392 of 392 traces and 9 of 9 Verisense vector files replayed identically (ABI 39) |
| TypeScript, `npm ci`, `npm run typecheck`, `npm run build`, `npm test` | typecheck clean, built; 623 of 623 |
| React Native, `npm test`; the example's `npm run conformance` and `npm run typecheck` | 70 of 70; the conformance replay passed; typecheck clean |
| Python 3.10.5, `python -m pytest -q` | 684 passed, the Capture window tests among them |
| Java, `gradlew test checkJar captureTest` | 531 passed; checkJar passed; Capture's tests 101 passed |
| C#, `dotnet test` | library 507, Capture 55, Capture UI 7: all passed |
| Android Capture, JVM: `gradlew :capture:testDebugUnitTest assembleRelease :capture:assembleDebug` | 137 of 137; the AAR and the app built |
| Dart 3.14.2, `dart test` in `bindings/dart` | 522 of 522 |
| Flutter 3.50.2, `flutter test` in `bindings/dart/capture` | 27 of 27 |

Before the four binding tests were brought up to the new handshake, each failed on the extra write or result and on
nothing else: two in Python, one in Java, one in C# Capture.

## After review

A link lost while the opt-in was queued or on its way reported "reboot on disconnect: not finished", for a
reboot the host never asked for. `tests/log_start_nack.rs` gained a test of both cases, which failed on that result
before the fix and passes after it; the opt-in now ends with nothing to report. Then, on the same laptop:

| Run | Result |
| --- | --- |
| `cargo test --release` | 1,987 passed in 118 test binaries; no trace changed |

The bindings were not run again: no trace or binding changed.

## Not run

- **A unit.** The opt-in's NACK from released firmware, over BLE and over Bluetooth Classic, and the ACK and a
  refused start on firmware with the feature.
- **Swift:** the binding, its trace replay and the Capture app, which need a Mac.
- `flutter analyze`, a build of the Flutter app, and the apps opened by hand.
