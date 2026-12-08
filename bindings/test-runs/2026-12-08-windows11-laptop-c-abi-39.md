# The streaming keep-alive on C ABI 39: recorded traces, Node, cargo and every Windows binding, and a Shimmer3 RN4678 over Bluetooth Classic to an Android phone

- **When:** 2026-12-08
- **Commit:** this change, on C ABI 38 (`main` at `3c459ef`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 and the `wasm32-unknown-unknown` target; Node 24.16.0, TypeScript 7.0.2; Python 3.10.5;
  JDK 21.0.4 (Gradle); .NET SDK 10.0.301; Android NDK 30.0.16248370

What changed:

- **The streaming keep-alive (C ABI 39), off by default.** `shimmer_host_core_set_stream_keep_alive` and
  `shimmer_host_core_stream_keep_alive`. With it on, the core writes to the device every 2 s while streaming:
  - DUMMY_COMMAND (0xB5) where the firmware takes it unanswered: Shimmer3 LogAndStream v1.00.013 and later, Shimmer3R
    v1.00.046 and later (log-and-stream-common d4d5428, `case DUMMY_COMMAND: setDmaWaitingForResponse(1U)`);
  - otherwise GET_STATUS, on firmware that answers it, whose reply is a STATUS event. It is skipped for a period while
    another reply is awaited, a command is in flight or a stream command is queued. Earlier firmware ACKs
    DUMMY_COMMAND, and an ACK while streaming would be taken for the answer to a command in flight.
- **Why:** Android's Bluetooth stack puts a Classic link into sniff mode once the phone has written nothing to it for
  5 s; data arriving from the device does not count. A radio that accepts sniff (the RN4678) then holds its data and
  drops samples. A Shimmer3 RN4678 streaming at 256 Hz to an Android phone lost 4-5 % in gaps about 5.9 s apart, through
  the Java driver and through this library alike, and none over BLE or to a PC. The RN42 refuses sniff. A PC's stack does
  not sniff a streaming link, and BLE has no sniff mode, so nothing turns it on but a host's Android Classic link.
- **The Java binding's session** takes the setting from its transport: `Transport.streamKeepAlive()`, false unless the
  transport says otherwise. Every other binding has the setter and getter on its protocol object.
- Seven new traces, `stream_keep_alive_*` (off by default; DUMMY_COMMAND on a Shimmer3 and a Shimmer3R; a status read on
  a Shimmer3 before v1.00.013 and a Shimmer3R before v1.00.046; a status read skipped while another is awaited; turned on
  and off mid-stream), and a `streamkeepalive` trace op in every replay. No existing trace changed. 387 traces.
- Each binding's version is 39. React Native's generated core has two more functions (532).

## Tests

| Run | Result |
|---|---|
| `cargo test --release` | 1,979 passed across 117 suites, including the seven of `tests/stream_keep_alive.rs` |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| `cargo build --release`, and `--target wasm32-unknown-unknown` | built |
| WebAssembly, `node conformance/run_traces.mjs` | 387 of 387 traces and 9 of 9 Verisense vector files replayed identically (ABI 39) |
| TypeScript, `npm ci`, `npm run typecheck`, `npm run build`, `npm test` | typecheck clean, built; 618 of 618 |
| React Native, `node scripts/generate-core.mjs --check` and `npm test` | the generated core is what the header makes (two new functions); 70 of 70 |
| Python 3.10.5, `python -m pytest -q` | 672 passed, 7 skipped (the Capture window tests, which need PySide6) |
| Java, `gradlew --no-daemon test checkJar captureTest` (JDK 21 by `-Dorg.gradle.java.home`) | 526 passed; checkJar passed; Capture's tests 101 passed |
| Android Capture, JVM: `gradlew :capture:testDebugUnitTest -x cargoNdk -PnativeDir=<the library's folder>` | 137 of 137 |
| Android AAR, `gradlew assembleRelease` | built, for arm64-v8a, armeabi-v7a and x86_64 |
| C#, `dotnet test` | library 502, Capture 55, Capture UI 7: all passed |

In a debug build (`cargo test` without `--release`) three tests fail the same way on `main` without this change, so
they are not this change's: `tests/abi.rs` `every_trace_replays` aborts in `slice::from_raw_parts` on a null pointer
with a count of 0, and two tests of `tests/bad_input.rs` underflow a time at `tests/common/trace.rs:57`. Release builds
pass them.

## On a unit

A Shimmer3 with an RN4678 radio (6E62, LogAndStream v1.1.14, so the keep-alive is DUMMY_COMMAND) streaming accel at
256 Hz for 30 s to a Xiaomi M2006C3LVG (Android 10). The AAR built here ran under the Shimmer Android API's HIL test app,
whose Bluetooth Classic connection goes through this library (the Java binding's `LogAndStreamSession`), with the
Android Classic transport's `streamKeepAlive()` returning true, then false, a few minutes apart:

| Link | Keep-alive | Samples | Lost | Gaps |
|---|---|---|---|---|
| Bluetooth Classic | on | 7,609 | 0 | none |
| Bluetooth Classic | off | 7,164 of 7,616 | 452 (5.9 %) | 5, of 50 to 123 samples, starting 5.8, 6.0, 5.7 and 5.9 s apart |
| BLE | not used on BLE | 7,655 | 0 | none |

With it off, the loss is the sniff pattern: one gap each time the phone has written nothing for about 5 s. The same
unit on the same phone lost 3.7 % and 5.0 % over Classic the day before through the Shimmer Android API's own parser,
in a release that did not yet write to a streaming device.

## Not run

- Swift and Dart: no Swift toolchain or Dart SDK on this machine. Their changes (`streamKeepAlive`, the trace replays'
  `streamkeepalive` op, the ABI constant, and Dart's `native.dart` externs and constant, by hand as `tool/ffigen.dart`
  would write them) follow the other bindings and have not been compiled.
- A Shimmer3R on Android over Classic, and a Shimmer3 or Shimmer3R on firmware before the DUMMY_COMMAND cut-off, where
  the keep-alive is a status read: only the traces cover those.
