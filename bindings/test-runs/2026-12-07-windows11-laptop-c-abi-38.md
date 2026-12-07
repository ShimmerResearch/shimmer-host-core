# Calls in the wrong state refused, the ExG reference held at 2.42 V, and the keep-alive switch on C ABI 38: recorded traces, Node, cargo and every Windows binding, no hardware

- **When:** 2026-12-07
- **Commit:** this change, on C ABI 37 (`DEV-1688_timeline_skew` at `4bc0e9b`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (`x86_64-pc-windows-gnu`) and the `wasm32-unknown-unknown` target; Node 24.16.0,
  TypeScript 7.0.2; Python 3.10.11; JDK 21.0.13 (Gradle 9.9.3); .NET SDK 10.0.404

What changed:

- **A call in the wrong state is refused unsent.** A LogAndStream call made in a state that does not take it gives one
  DISCARDED event, "`<call>() not sent; called in state <State>`", no writes, and the state unchanged, so the session
  goes on. It failed the protocol before. A command left unanswered, and an argument a call does not take, still fail
  it. The dock, SmartDock and Verisense rules are unchanged.
  - Each binding's session rejects such a call at once with the library's reason: TypeScript's promise, C#'s task,
    Python's `SessionError` and Dart's future. Java's session passes the DISCARDED to its listener like any event.
  - Eight traces of a call out of place were regenerated (`audio_probe_out_of_place`,
    `audio_status_read_out_of_place`, `config_bytes_before_the_handshake`, `config_sampling_rate_before_the_handshake`,
    `data_rate_test_before_the_handshake`, `dock_configuration_chunk_refused`, `event_channel_call_out_of_place`,
    `starting_to_stream_before_the_handshake_is_refused`).
- **The ExG reference stays at 2.42 V.** The ADS1292R's 4.033 V reference needs a 5 V analog supply, which no Shimmer
  ExG board has, so CONFIG2 bit 4 (VREF_4V) is cleared in every configuration, ExG register write and configure call the
  library sends. `tests/data/java_config_exg.txt` was regenerated from the Java driver.
- **The keep-alive switch (C ABI 38).** `shimmer_host_core_set_keep_alive` and `shimmer_host_core_keep_alive`: the
  status read that keeps a quiet READY link awake, on by default. It is never sent while the device logs to its SD
  card. Each binding's BLE link turns it off, since BLE does not slow when left quiet: TypeScript `GattLink` (so
  `BleLink` and React Native's `BlePlxLink`), C# `BleLink`, Python `BleLink`, Dart `BleLink` and Android `GattLink`.
  `read_status` still reads whenever the host asks.
  - Two new traces, `keep_alive_off` and `keep_alive_paused_while_logging`, and a `keepalive` trace op in every
    replay.
  - 14 traces of a device that logs move a `deadline` line from the keep-alive (5 s after the last traffic) to the
    battery read (a minute): `audio_status_pushed_with_its_bits`, `auto_clock_off`, `config_refused_while_logging`,
    `connected_while_logging`, `factory_test_each_suite_refused_while_logging`,
    `factory_test_refused_on_a_status_that_says_sensing`, `logging_start_unanswered`, `logging_started`,
    `logging_stopped`, `names_write_refused_while_logging`, `reads_asked_while_stopping`,
    `sd_log_config_refused_while_logging`, `status_push_on_v1_00_049` and `streaming_and_logging_stopped_from_ready`.
    No other line changed. 380 traces.
- Each binding's version is 38.

## Tests

| Run | Result |
|---|---|
| `cargo test --release --no-fail-fast` | With `SHIMMER_UPDATE_TRACES=1`: `tests/abi.rs` failed once, its replay reading `audio_status_pushed_with_its_bits` before that trace was rewritten. Run again without the flag: 1,970 passed across 116 suites |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| `cargo build --release`, and `--target wasm32-unknown-unknown` | built |
| WebAssembly, `node conformance/run_traces.mjs` | 380 of 380 traces and 9 of 9 Verisense vector files replayed identically (ABI 38) |
| TypeScript, `npm ci`, `npm run typecheck`, `npm run build`, `npm test` | typecheck clean, built; 611 of 611 |
| React Native, `node scripts/generate-core.mjs --check` and `npm test` | the generated core is what the header makes (two new functions); 70 of 70 |
| Python 3.10.11, `python -m pytest -q` | 665 passed, 7 skipped (the Capture window tests, which need PySide6) |
| Java, `gradlew --no-daemon test checkJar captureTest` (JDK 21 by `-Dorg.gradle.java.home`) | 519 passed; checkJar passed; Capture's tests 101 passed |
| Android Capture, JVM: `gradlew :capture:testDebugUnitTest -x cargoNdk -PnativeDir=<the library's folder>` | 137 of 137 (19 classes) |
| C#, `dotnet test` | library 495, Capture 55, Capture UI 7: all passed |

A broken mapping is caught: with TypeScript's `keepalive` op making no call, `node --test test/traces.test.ts` failed
`keep_alive_off` on its deadline (8487 where the trace has 63487), 381 of 382. Restored, 382 of 382.

Before the keep-alive, on C ABI 36 with the refusal and the ExG change alone, every suite above passed too.

## Not run

- Swift and Dart: no Swift toolchain or Dart SDK on this machine. Their changes (the refusal in the tests and Dart's
  session, `keepAlive`, Dart's `KeepAliveLink`, the trace replays' `keepalive` op, the ABI constant, and Dart's
  `native.dart` externs and constant, by hand as `tool/ffigen.dart` would write them) follow the other bindings and
  have not been compiled.
- The Android AAR and APK: the NDK is not installed here (`-x cargoNdk`). The JVM tests load the desktop library.
- Any unit: no Bluetooth Classic or BLE link was opened, so the keep-alive's absence on BLE and its pause while a unit
  logs have not been seen against a device.
