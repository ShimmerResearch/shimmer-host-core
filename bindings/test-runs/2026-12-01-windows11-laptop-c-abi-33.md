# C ABI 33: reconnecting after a lost link

- **When:** 2026-12-01
- **Commit:** the commit that records this run, on the C ABI 32 commit (`765cb5b`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the GNU host (`x86_64-pc-windows-gnu`) and
    WinLibs gcc; `wasm32-unknown-unknown` for the WebAssembly build
  - Node 24.16.0, TypeScript 5.9.3
  - .NET SDK 10.0.404, the tests on .NET 8
  - JDK 21, and Gradle 8.14.3
  - Python 3.10.11
- **Units:** none.

## What changed

The reconnect policy (`src/reconnect.rs`, DEV-1484) was Rust only. C ABI 33 puts it in the C ABI.

**A `ShimmerReconnector` handle:**
- **Made when the link is lost:** `reconnector_new` takes the default policy, and
  `reconnector_new_with_policy` the host's.
- **Driven like the protocol:**
  - `reconnector_tick` when `reconnector_next_deadline` is due;
  - `reconnector_attempt_succeeded` or `_attempt_failed` for each try it started;
  - `reconnector_cancel` to stop.
- **Its actions** are read in order (`reconnector_next_action`, `reconnector_action_values`): start a
  try, abandon one, a try failed with the wait to the next, close a late link, and finished.

**`plan_stream_resume`** says what to send once the link is back.

**Every binding** wraps them: TypeScript, Java and Android, Python, C#, Swift and Dart.
TypeScript also reconnects on its own, if a host asks for it (`ReconnectingSession`, as `bindings/HOST.md`'s
reconnect section describes).
- **On a loss:** the session ending without `close()`, it records what was running.
- **The tries:** it drives a reconnector on real timers, each try a new link from a factory (BLE tries
  wait out a module update) and a new session.
- **Once back:** it reads the status and sends what `plan_stream_resume` says.
- **Never on `close()`.**

`GattLink.close()` during an open now disconnects, so an abandoned BLE try ends its pending connect.

The other bindings' sessions do not reconnect on their own yet; DEV-1484 stays open for them.

**Traces:** a new trace kind, reconnect traces (`conformance/README.md`), with five traces from
`tests/reconnect.rs`:
- two failures then a connect;
- a try that overruns and connects late;
- a reconnect cancelled during a try;
- one that gives up after two tries;
- every row of the stream-resume table.

The C ABI test also drives the default policy's reconnector.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release --no-fail-fast` | 114 suites, 1,880 passed, 0 failed; `--test reconnect --test abi` again after a line-width tidy, 32 of 32 and 47 of 47 |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 369 of 369 traces and 9 of 9 Verisense vector files replayed identically (ABI 33) |
| TypeScript | `npm run typecheck`, `npm run build`, `npm test` (in `bindings/typescript`) | Typecheck and build clean, 534 of 534 (the 5 reconnect traces, 14 `ReconnectingSession` tests over the recorded sensor and fake links, and a BLE close during an open) |
| React Native, the package's tests | `node scripts/generate-core.mjs`, `--check`, then `npm test` (in `bindings/typescript/react-native`) | `cpp/NativeCoreFunctions.cpp` regenerated (500 functions, a new handle kind), 40 of 40 |
| Java | `gradlew test checkJar captureTest hilTest` | 502 of 502 (14 new unit tests, 5 traces), checkJar passed (ABI 33), Java Shimmer Capture's tests 61 of 61, the HIL runners' tests 28 of 28 |
| C# | `dotnet test --configuration Release` (in `bindings/csharp`) | LogAndStream.Tests 480 of 480, ShimmerCapture.Tests 29 of 29, UiTests 4 of 4 |
| Python | `python -m pytest -q` (in `bindings/python`) | 608 passed, on 3.10 (17 new unit tests, 5 traces) |

**Each binding's new mapping was broken once on purpose.** That covers Java, Python, C#,
TypeScript and the WebAssembly replay; the breaks were an abandon reason swapped, a "timed out"
inverted, or an unknown "after" sent as 0. The reconnect traces that carry that action failed in
each, at its line. Restored, every one passed.

## Not run here, and why

| What | Why |
|---|---|
| Dart, and Flutter Capture | No Dart or Flutter on this laptop. `lib/src/native.dart` was edited by hand, as `tool/ffigen.dart` would write it (a script checked its constants, order and opaque types against the header); not compiled or run |
| Swift, and SwiftUI Capture | No Mac. Written, not compiled or run |
| Android, instrumented | Not run this time. The AAR replays the traces through the Java binding's replay, which passed |
| Python's offline HIL | Not run this time |
| Any unit | Not in this run. A Shimmer3R streaming over BLE, switched off and on again, reconnected and its stream resumed: run 2026-12-02, below |

## On the bench: a Shimmer3R over BLE switched off and on, 2026-12-02

- **Commit:** main at `587a093` (C ABI 33), the library built at `1282147`, which differs from it in
  docs and run records only (MSVC host)
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Business 10.0.26200; Python
  3.10.5 with bleak 3.1.0
- **Unit:** a Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.029, over BLE, at 256 Hz
- **What ran:** a script that is the host's part of `bindings/HOST.md`'s reconnect: a
  `Session.ble` streaming; on the session's lost link, the library's `Reconnector` (the default
  policy, with `max_duration_ms` 180 s), a new `Session.ble` for each try it started, each try
  reported with `attempt_succeeded` or `attempt_failed`; once connected, the status read and the
  stream put back as `plan_stream_resume` said. The unit was switched off, and its USB-C cable
  unplugged, while it streamed, then switched on again.

| Time | What |
|---|---|
| 4.4 s | Connected; streaming, SD logging off per the handshake's status |
| 88.7 s | The link lost ("the BLE link was lost"), after 21,023 samples |
| 89.8 s | Try 1 started, 1 s after the loss |
| 102.8 s | Try 1 connected and through its handshake; the reconnector finished, `CONNECTED` |
| 102.9 s | The status after: not streaming, not logging; `plan_stream_resume`: `START_STREAMING` |
| 107.9 s | Streaming, 1,242 samples in 5 s |

A first run had no loss within its 180 s: switched off, the unit stayed on while its USB-C cable
powered it. The run above unplugged the cable too.

**Not run:** TypeScript's `ReconnectingSession` on a unit (its BLE link is Web Bluetooth, in a
browser); it drives the same calls, and its tests run it against the recorded sensor. A reconnect
with SD logging running, and one that gives up.
